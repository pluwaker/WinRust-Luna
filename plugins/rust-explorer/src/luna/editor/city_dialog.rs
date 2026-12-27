//! Native Weather City dialog (`RxLunaCity`): async Open-Meteo geocoding search & config save (B10).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}}};
use winrust_common::{luna::{store::{self, WeatherConfig}, tokens}, t};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{CreateSolidBrush, DeleteObject, HFONT, HGDIOBJ},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::ui_util;

const CLASS_NAME: &str = "RxLunaCity";
const WM_CITY_RESULTS: u32 = WM_APP + 77;
const ID_QUERY: usize = 3001;
const ID_SEARCH: usize = 3002;
const ID_LIST: usize = 3003;
const ID_SAVE: usize = 3004;
const ID_CANCEL: usize = 3005;
const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_GETCURSEL: u32 = 0x0188;

struct CityState {
    query: HWND,
    list: HWND,
    font: HFONT,
    results: Vec<WeatherConfig>,
    busy: bool,
}

thread_local! { static CITY: RefCell<Option<CityState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<Result<Vec<WeatherConfig>, String>>> = Mutex::new(None);

fn format_city_row(c: &WeatherConfig) -> String {
    [c.city.as_str(), c.region.as_str(), c.country.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}

fn start_search(hwnd: HWND, query: String) {
    let q = query.trim().to_string();
    if q.is_empty() { return; }
    let skip = CITY.with_borrow_mut(|slot| {
        let Some(st) = slot.as_mut() else { return true; };
        if st.busy { return true; }
        st.busy = true;
        unsafe {
            SendMessageW(st.list, LB_RESETCONTENT, 0, 0);
            let loading = crate::w(t!("Поиск…", "Searching…", tw: "搜尋中…"));
            SendMessageW(st.list, LB_ADDSTRING, 0, loading.as_ptr() as LPARAM);
        }
        false
    });
    if skip { return; }
    let target = hwnd as isize;
    crate::luna::data::weather::search_cities_async(q, move |res| {
        if let Ok(mut guard) = PENDING.lock() { *guard = Some(res); }
        unsafe { PostMessageW(target as HWND, WM_CITY_RESULTS, 0, 0); }
    });
}

unsafe extern "system" fn city_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_CITY_RESULTS => {
            let res = PENDING.lock().ok().and_then(|mut g| g.take());
            CITY.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return; };
                st.busy = false;
                SendMessageW(st.list, LB_RESETCONTENT, 0, 0);
                st.results.clear();
                match res {
                    Some(Ok(items)) if !items.is_empty() => {
                        for c in &items { let row = crate::w(&format_city_row(c)); SendMessageW(st.list, LB_ADDSTRING, 0, row.as_ptr() as LPARAM); }
                        st.results = items;
                    }
                    Some(Ok(_)) => { let e = crate::w(t!("Города не найдены.", "No cities found.", tw: "找不到城市。")); SendMessageW(st.list, LB_ADDSTRING, 0, e.as_ptr() as LPARAM); }
                    Some(Err(err)) => { let e = crate::w(&err); SendMessageW(st.list, LB_ADDSTRING, 0, e.as_ptr() as LPARAM); }
                    None => {}
                }
            });
            0
        }
        WM_COMMAND => {
            match wp & 0xFFFF {
                ID_SEARCH => {
                    let q = CITY.with_borrow(|slot| {
                        let st = slot.as_ref()?;
                        let mut buf = [0u16; 128];
                        let n = GetWindowTextW(st.query, buf.as_mut_ptr(), buf.len() as i32);
                        Some(if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() })
                    }).unwrap_or_default();
                    start_search(h, q);
                }
                ID_SAVE => {
                    let picked = CITY.with_borrow(|slot| {
                        let st = slot.as_ref()?;
                        let idx = SendMessageW(st.list, LB_GETCURSEL, 0, 0);
                        (idx >= 0).then(|| st.results.get(idx as usize).cloned()).flatten()
                    });
                    if let Some(cfg) = picked {
                        match store::save_weather_config(&cfg) {
                            Ok(()) => {
                                crate::luna::widgets::reload_weather();
                                winrust_common::luna::broadcast();
                                DestroyWindow(h);
                            }
                            Err(e) => crate::warn(h, &e.to_string()),
                        }
                    }
                }
                ID_CANCEL => { DestroyWindow(h); }
                _ => {}
            }
            0
        }
        WM_CLOSE => { DestroyWindow(h); 0 }
        WM_NCDESTROY => {
            CITY.with_borrow_mut(|slot| { if let Some(st) = slot.take() { if !st.font.is_null() { DeleteObject(st.font as HGDIOBJ); } } });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn open(owner: HWND) {
    let (mon, dpi) = ui_util::primary_monitor();
    let sc = |d| ui_util::sc(d, dpi);
    let (w, h_px) = (sc(420), sc(360));
    let (x, y) = (mon[0] + (mon[2] - mon[0] - w) / 2, mon[1] + (mon[3] - mon[1] - h_px) / 2);
    unsafe {
        if !REGISTERED.swap(true, Relaxed) {
            ui_util::register_class(CLASS_NAME, Some(city_proc), CreateSolidBrush(tokens::colorref(tokens::OPAQUE_BG)));
        }
        let title = crate::w(t!("Город погоды", "Weather city", tw: "天氣城市"));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST, crate::w(CLASS_NAME).as_ptr(), title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, x, y, w, h_px,
            owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null(),
        );
        if hwnd.is_null() { return; }
        ui_util::apply_dark_frame(hwnd);
        let mut cr = RECT::default();
        GetClientRect(hwnd, &mut cr);
        let font = ui_util::make_font(&ui_util::ui_face(), sc(13), 400);
        let inst = GetModuleHandleW(ptr::null());
        let mk_btn = |id: usize, bx: i32, by: i32, bw: i32, txt: &str| {
            let b = CreateWindowExW(0, crate::w("BUTTON").as_ptr(), crate::w(txt).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP, bx, by, bw, sc(28), hwnd, id as HMENU, inst, ptr::null());
            SendMessageW(b, WM_SETFONT, font as usize, 1);
        };
        let query = CreateWindowExW(0, crate::w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0080, sc(16), sc(16), cr.right - sc(124), sc(28), hwnd, ID_QUERY as HMENU, inst, ptr::null());
        SendMessageW(query, WM_SETFONT, font as usize, 1);
        let cue = crate::w(t!("Введите город…", "Enter city…", tw: "輸入城市…"));
        SendMessageW(query, 0x1501, 1, cue.as_ptr() as LPARAM);
        mk_btn(ID_SEARCH, cr.right - sc(100), sc(16), sc(84), t!("Найти", "Search", tw: "搜尋"));
        let list = CreateWindowExW(0, crate::w("LISTBOX").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_BORDER | 0x0001, sc(16), sc(56), cr.right - sc(32), cr.bottom - sc(112), hwnd, ID_LIST as HMENU, inst, ptr::null());
        SendMessageW(list, WM_SETFONT, font as usize, 1);
        mk_btn(ID_CANCEL, cr.right - sc(200), cr.bottom - sc(44), sc(86), t!("Отмена", "Cancel", tw: "取消"));
        mk_btn(ID_SAVE, cr.right - sc(106), cr.bottom - sc(44), sc(90), t!("Сохранить", "Save", tw: "儲存"));
        CITY.with_borrow_mut(|slot| { *slot = Some(CityState { query, list, font, results: Vec::new(), busy: false }); });
    }
}
