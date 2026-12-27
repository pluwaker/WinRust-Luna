//! Native Custom Widget Builder dialog (`RxLunaBuilder`): edit/validate up to 32 layers, undo/redo, save template, insert copy (`B13`).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{
    luna::{
        builder::{self, CustomTemplate, LayerAction, LayerBinding, LayerKind, MAX_TEMPLATE_LAYERS, TemplateLayer},
        tokens,
    },
    t, tf,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{CreateSolidBrush, DeleteObject, HFONT, HGDIOBJ},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::{session, ui_util};

const CLASS_NAME: &str = "RxLunaBuilder";
const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_GETCURSEL: u32 = 0x0188;
const LB_SETCURSEL: u32 = 0x0186;
const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const LBN_SELCHANGE: usize = 1;

const ID_TPL_ID: usize = 4001; const ID_TPL_NAME: usize = 4002; const ID_LIST: usize = 4003;
const ID_LNAME: usize = 4004; const ID_LKIND: usize = 4005; const ID_LBIND: usize = 4006;
const ID_LACT: usize = 4007; const ID_LBOUNDS: usize = 4008; const ID_LTEXT: usize = 4009;
const ID_APPLY_LAYER: usize = 4010; const ID_DEL_LAYER: usize = 4011;
const ID_ADD_CLOCK: usize = 4012; const ID_ADD_TEXT: usize = 4013;
const ID_ADD_PROG: usize = 4014; const ID_ADD_ACT: usize = 4015;
const ID_UNDO: usize = 4016; const ID_REDO: usize = 4017; const ID_STATUS: usize = 4018;
const ID_SAVE: usize = 4019; const ID_INSERT: usize = 4020; const ID_CLOSE: usize = 4021;

const KINDS: [LayerKind; 5] = [LayerKind::Text, LayerKind::DotClock, LayerKind::Shape, LayerKind::Progress, LayerKind::Action];
const BINDINGS: [LayerBinding; 9] = [
    LayerBinding::StaticText, LayerBinding::TimeHm, LayerBinding::DateShort,
    LayerBinding::TrackTitle, LayerBinding::TrackArtist, LayerBinding::CpuPct,
    LayerBinding::MemPct, LayerBinding::TimerRemain, LayerBinding::WeatherTemp,
];
const ACTIONS: [LayerAction; 6] = [
    LayerAction::None, LayerAction::MediaPlayPause, LayerAction::MediaNext,
    LayerAction::MediaPrev, LayerAction::OpenCalendar, LayerAction::TimerToggle,
];

struct BuilderState {
    tpl: CustomTemplate, undo: Vec<CustomTemplate>, redo: Vec<CustomTemplate>,
    sel: Option<usize>, font: HFONT,
    tpl_id: HWND, tpl_name: HWND, list: HWND,
    lname: HWND, lkind: HWND, lbind: HWND, lact: HWND, lbounds: HWND, ltext: HWND, status: HWND,
}

thread_local! { static BLD: RefCell<Option<BuilderState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

unsafe fn get_text(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { String::new() }
}

unsafe fn set_text(h: HWND, s: &str) {
    let w = crate::w(s);
    SetWindowTextW(h, w.as_ptr());
}

fn parse_bounds(s: &str) -> Result<[u16; 4], String> {
    let nums: Vec<u16> = s.split(',').map(|p| p.trim().parse::<u16>()).collect::<Result<_, _>>()
        .map_err(|_| t!("Границы: введите 4 числа x,y,w,h (0..1000).", "Bounds: enter 4 numbers x,y,w,h (0..1000).", tw: "邊界：請輸入 4 個數值 x,y,w,h (0..1000)。").to_string())?;
    if nums.len() != 4 {
        return Err(t!("Границы: нужно ровно 4 числа x,y,w,h.", "Bounds: need exactly 4 numbers x,y,w,h.", tw: "邊界：需要剛好 4 個數值 x,y,w,h。").into());
    }
    Ok([nums[0], nums[1], nums[2], nums[3]])
}

unsafe fn sync_status(st: &BuilderState, override_msg: Option<&str>) {
    if let Some(m) = override_msg { set_text(st.status, m); return; }
    let msg = match builder::validate_template(&st.tpl) {
        Ok(()) => format!("OK · {}/{}", st.tpl.layers.len(), MAX_TEMPLATE_LAYERS),
        Err(e) => e,
    };
    set_text(st.status, &msg);
}

unsafe fn sync_list(st: &BuilderState) {
    SendMessageW(st.list, LB_RESETCONTENT, 0, 0);
    for (i, l) in st.tpl.layers.iter().enumerate() {
        let [x, y, w, h] = l.bounds;
        let row = crate::w(&format!("{}. {} [{}] {x},{y},{w},{h}", i + 1, l.name, l.kind.as_str()));
        SendMessageW(st.list, LB_ADDSTRING, 0, row.as_ptr() as LPARAM);
    }
    if let Some(idx) = st.sel.filter(|&i| i < st.tpl.layers.len()) {
        SendMessageW(st.list, LB_SETCURSEL, idx, 0);
    }
}

unsafe fn load_layer_fields(st: &BuilderState) {
    let Some(l) = st.sel.and_then(|i| st.tpl.layers.get(i)) else { return; };
    set_text(st.lname, &l.name);
    let ki = KINDS.iter().position(|&k| k == l.kind).unwrap_or(0);
    let bi = BINDINGS.iter().position(|&b| b == l.binding).unwrap_or(0);
    let ai = ACTIONS.iter().position(|&a| a == l.action).unwrap_or(0);
    SendMessageW(st.lkind, CB_SETCURSEL, ki, 0);
    SendMessageW(st.lbind, CB_SETCURSEL, bi, 0);
    SendMessageW(st.lact, CB_SETCURSEL, ai, 0);
    let [x, y, w, h] = l.bounds;
    set_text(st.lbounds, &format!("{x},{y},{w},{h}"));
    set_text(st.ltext, &l.text);
}

fn push_undo(st: &mut BuilderState) {
    st.undo.push(st.tpl.clone());
    st.redo.clear();
}

unsafe fn sync_header_to_tpl(st: &mut BuilderState) {
    st.tpl.id = get_text(st.tpl_id).trim().to_string();
    st.tpl.name = get_text(st.tpl_name).trim().to_string();
}

unsafe fn add_layer(st: &mut BuilderState, kind: LayerKind) {
    if st.tpl.layers.len() >= MAX_TEMPLATE_LAYERS {
        sync_status(st, Some(t!("Достигнут лимит 32 слоёв.", "Limit of 32 layers reached.", tw: "已達 32 圖層上限。")));
        return;
    }
    push_undo(st);
    let n = st.tpl.layers.len() + 1;
    let (name, binding, action, bounds, text) = match kind {
        LayerKind::DotClock => (format!("clock-{n}"), LayerBinding::TimeHm, LayerAction::OpenCalendar, [80, 120, 840, 480], String::new()),
        LayerKind::Progress => (format!("prog-{n}"), LayerBinding::CpuPct, LayerAction::None, [80, 640, 840, 120], String::new()),
        LayerKind::Action => (format!("act-{n}"), LayerBinding::StaticText, LayerAction::MediaPlayPause, [200, 740, 600, 180], t!("Пуск/Пауза", "Play/Pause", tw: "播放/暫停").to_string()),
        _ => (format!("text-{n}"), LayerBinding::TrackTitle, LayerAction::None, [80, 60, 840, 180], String::new()),
    };
    st.tpl.layers.push(TemplateLayer { name, kind, binding, action, bounds, text });
    st.sel = Some(st.tpl.layers.len() - 1);
    sync_list(st);
    load_layer_fields(st);
    sync_status(st, None);
}

unsafe fn apply_layer_edits(st: &mut BuilderState) {
    let Some(idx) = st.sel.filter(|&i| i < st.tpl.layers.len()) else { return; };
    let bounds = match parse_bounds(&get_text(st.lbounds)) {
        Ok(b) => b,
        Err(e) => { sync_status(st, Some(&e)); return; }
    };
    push_undo(st);
    let ki = SendMessageW(st.lkind, CB_GETCURSEL, 0, 0).max(0) as usize;
    let bi = SendMessageW(st.lbind, CB_GETCURSEL, 0, 0).max(0) as usize;
    let ai = SendMessageW(st.lact, CB_GETCURSEL, 0, 0).max(0) as usize;
    st.tpl.layers[idx] = TemplateLayer {
        name: get_text(st.lname).trim().to_string(),
        kind: KINDS.get(ki).copied().unwrap_or(LayerKind::Text),
        binding: BINDINGS.get(bi).copied().unwrap_or(LayerBinding::StaticText),
        action: ACTIONS.get(ai).copied().unwrap_or(LayerAction::None),
        bounds,
        text: get_text(st.ltext),
    };
    sync_list(st);
    sync_status(st, None);
}

unsafe fn load_tpl_state(st: &mut BuilderState, tpl: CustomTemplate) {
    st.tpl = tpl;
    st.sel = (!st.tpl.layers.is_empty()).then_some(0);
    set_text(st.tpl_id, &st.tpl.id); set_text(st.tpl_name, &st.tpl.name);
    sync_list(st); load_layer_fields(st); sync_status(st, None);
}

unsafe extern "system" fn bld_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_COMMAND {
        let (id, code) = (wp & 0xFFFF, (wp >> 16) & 0xFFFF);
        BLD.with_borrow_mut(|slot| {
            let Some(st) = slot.as_mut() else { return; };
            match id {
                ID_LIST if code == LBN_SELCHANGE => {
                    let i = SendMessageW(st.list, LB_GETCURSEL, 0, 0);
                    st.sel = (i >= 0).then_some(i as usize);
                    load_layer_fields(st);
                }
                ID_APPLY_LAYER => apply_layer_edits(st),
                ID_DEL_LAYER => if let Some(i) = st.sel.filter(|&i| i < st.tpl.layers.len()) {
                    push_undo(st); st.tpl.layers.remove(i);
                    st.sel = (!st.tpl.layers.is_empty()).then_some(i.min(st.tpl.layers.len() - 1));
                    sync_list(st); load_layer_fields(st); sync_status(st, None);
                },
                ID_ADD_CLOCK => add_layer(st, LayerKind::DotClock),
                ID_ADD_TEXT => add_layer(st, LayerKind::Text),
                ID_ADD_PROG => add_layer(st, LayerKind::Progress),
                ID_ADD_ACT => add_layer(st, LayerKind::Action),
                ID_UNDO => if let Some(prev) = st.undo.pop() { st.redo.push(st.tpl.clone()); load_tpl_state(st, prev); },
                ID_REDO => if let Some(next) = st.redo.pop() { st.undo.push(st.tpl.clone()); load_tpl_state(st, next); },
                ID_SAVE | ID_INSERT => {
                    sync_header_to_tpl(st);
                    if let Err(e) = builder::save_template(&st.tpl) {
                        sync_status(st, Some(&e.to_string()));
                        return;
                    }
                    if id == ID_SAVE {
                        let msg = tf!("Шаблон «{}» сохранён.", "Template \"{}\" saved.", tw: "範本「{}」已儲存。", st.tpl.id);
                        sync_status(st, Some(&msg));
                    } else {
                        let (sw, sh) = st.tpl.sizes.first().copied().unwrap_or((2, 1));
                        match session::add_custom_widget(&st.tpl.id, &st.tpl.name, sw, sh) {
                            Ok(wid) => {
                                let msg = tf!("Добавлена копия: {}", "Inserted copy: {}", tw: "已插入副本：{}", wid);
                                sync_status(st, Some(&msg));
                            }
                            Err(e) => sync_status(st, Some(&e)),
                        }
                    }
                }
                ID_CLOSE => { let _ = DestroyWindow(h); }
                _ => {}
            }
        });
        return 0;
    }
    match m {
        WM_CLOSE => { let _ = DestroyWindow(h); 0 }
        WM_NCDESTROY => {
            BLD.with_borrow_mut(|slot| if let Some(st) = slot.take() {
                if !st.font.is_null() { DeleteObject(st.font as HGDIOBJ); }
            });
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn open(owner: HWND) {
    let (mon, dpi) = ui_util::primary_monitor();
    let sc = |d| ui_util::sc(d, dpi);
    let (win_w, win_h) = (sc(650), sc(465));
    let (x, y) = (mon[0] + (mon[2] - mon[0] - win_w) / 2, mon[1] + (mon[3] - mon[1] - win_h) / 2);
    unsafe {
        if !REGISTERED.swap(true, Relaxed) {
            ui_util::register_class(CLASS_NAME, Some(bld_proc), CreateSolidBrush(tokens::colorref(tokens::OPAQUE_BG)));
        }
        let title = crate::w(t!("Конструктор виджетов", "Widget Builder", tw: "微件建構器"));
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, crate::w(CLASS_NAME).as_ptr(), title.as_ptr(), WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, x, y, win_w, win_h, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
        if h.is_null() { return; }
        ui_util::apply_dark_frame(h);
        let inst = GetModuleHandleW(ptr::null());
        let font = ui_util::make_font(&ui_util::ui_face(), sc(12), 400);
        let mk = |cls: &str, style: u32, id: usize, cx: i32, cy: i32, cw: i32, ch: i32, txt: &str| {
            let w = CreateWindowExW(0, crate::w(cls).as_ptr(), crate::w(txt).as_ptr(), WS_CHILD | WS_VISIBLE | style, sc(cx), sc(cy), sc(cw), sc(ch), h, id as HMENU, inst, ptr::null());
            SendMessageW(w, WM_SETFONT, font as usize, 1);
            w
        };
        let tpl = builder::load_template("dot-clock").unwrap_or_else(|_| builder::default_dot_clock_template());
        let tpl_id = mk("EDIT", WS_TABSTOP | 0x0080 | WS_BORDER, ID_TPL_ID, 14, 14, 190, 26, &tpl.id);
        let tpl_name = mk("EDIT", WS_TABSTOP | 0x0080 | WS_BORDER, ID_TPL_NAME, 214, 14, 410, 26, &tpl.name);
        let list = mk("LISTBOX", WS_VSCROLL | WS_BORDER | 0x0001, ID_LIST, 14, 50, 290, 296, "");
        let lname = mk("EDIT", WS_TABSTOP | 0x0080 | WS_BORDER, ID_LNAME, 316, 50, 308, 24, "");
        let lkind = mk("COMBOBOX", WS_TABSTOP | 0x0003, ID_LKIND, 316, 80, 308, 160, "");
        let lbind = mk("COMBOBOX", WS_TABSTOP | 0x0003, ID_LBIND, 316, 110, 308, 200, "");
        let lact = mk("COMBOBOX", WS_TABSTOP | 0x0003, ID_LACT, 316, 140, 308, 180, "");
        for k in KINDS { let s = crate::w(k.as_str()); SendMessageW(lkind, CB_ADDSTRING, 0, s.as_ptr() as LPARAM); }
        for b in BINDINGS { let s = crate::w(b.as_str()); SendMessageW(lbind, CB_ADDSTRING, 0, s.as_ptr() as LPARAM); }
        for a in ACTIONS { let s = crate::w(a.as_str()); SendMessageW(lact, CB_ADDSTRING, 0, s.as_ptr() as LPARAM); }
        let lbounds = mk("EDIT", WS_TABSTOP | 0x0080 | WS_BORDER, ID_LBOUNDS, 316, 174, 308, 24, "");
        let ltext = mk("EDIT", WS_TABSTOP | 0x0080 | WS_BORDER, ID_LTEXT, 316, 204, 308, 24, "");
        mk("BUTTON", WS_TABSTOP, ID_APPLY_LAYER, 316, 238, 150, 28, t!("Применить слой", "Apply layer", tw: "套用圖層"));
        mk("BUTTON", WS_TABSTOP, ID_DEL_LAYER, 474, 238, 150, 28, t!("Удалить слой", "Remove layer", tw: "移除圖層"));
        mk("BUTTON", WS_TABSTOP, ID_ADD_CLOCK, 316, 274, 72, 28, "+ Clock");
        mk("BUTTON", WS_TABSTOP, ID_ADD_TEXT, 394, 274, 72, 28, "+ Text");
        mk("BUTTON", WS_TABSTOP, ID_ADD_PROG, 472, 274, 74, 28, "+ Prog");
        mk("BUTTON", WS_TABSTOP, ID_ADD_ACT, 552, 274, 72, 28, "+ Act");
        mk("BUTTON", WS_TABSTOP, ID_UNDO, 316, 310, 150, 28, t!("Отменить", "Undo", tw: "復原"));
        mk("BUTTON", WS_TABSTOP, ID_REDO, 474, 310, 150, 28, t!("Повторить", "Redo", tw: "重做"));
        let status = mk("STATIC", 0, ID_STATUS, 14, 358, 610, 22, "");
        mk("BUTTON", WS_TABSTOP, ID_SAVE, 14, 388, 196, 30, t!("Сохранить шаблон", "Save template", tw: "儲存範本"));
        mk("BUTTON", WS_TABSTOP, ID_INSERT, 220, 388, 204, 30, t!("Вставить копию", "Insert copy", tw: "插入副本"));
        mk("BUTTON", WS_TABSTOP, ID_CLOSE, 504, 388, 120, 30, t!("Закрыть", "Close", tw: "關閉"));
        let mut cr = RECT::default(); GetClientRect(h, &mut cr);
        let st = BuilderState { sel: (!tpl.layers.is_empty()).then_some(0), tpl, undo: Vec::new(), redo: Vec::new(), font, tpl_id, tpl_name, list, lname, lkind, lbind, lact, lbounds, ltext, status };
        sync_list(&st); load_layer_fields(&st); sync_status(&st, None);
        BLD.with_borrow_mut(|slot| *slot = Some(st));
    }
}
