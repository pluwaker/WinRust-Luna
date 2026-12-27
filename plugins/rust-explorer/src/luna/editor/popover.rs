//! Contextual widget edit popover (`RxLunaPopover`): sizes, photo/crop, weather city, hide, delete.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use winrust_common::{luna::{StackSelect, WidgetInstance, WidgetKind, stacks, tokens}, t, tf};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Gdi::ScreenToClient, GdiPlus::{StringAlignmentCenter, StringAlignmentNear}},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::{ReleaseCapture, SetCapture}, WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IDYES, IsWindow, MB_ICONWARNING, MB_YESNO,
        MessageBoxW, SWP_SHOWWINDOW, SetWindowPos, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY,
        WM_SETCURSOR, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    }},
};

use super::{dialogs, session, ui_util};

const CLASS_NAME: &str = "RxLunaPopover";
const POP_W_DIP: i32 = 224;
const ROW_H_DIP: i32 = 34;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Size(u8, u8), Move, PickPhoto, CropPhoto, WeatherCity, Hide, Delete,
    StackStep(String, isize), StackReorder(String, isize), StackExtract,
}
struct HitItem { rect: RECT, label: String, active: bool, danger: bool, action: Action }
struct PopState {
    hwnd: HWND, owner: HWND, widget_id: String, dpi: u32, w: i32, h: i32,
    hover: Option<usize>, pressed: Option<usize>, items: Vec<HitItem>,
}

thread_local! { static POP: RefCell<Option<PopState>> = const { RefCell::new(None) }; }
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn build_items(w: &WidgetInstance, width: i32, dpi: u32) -> (Vec<HitItem>, i32) {
    let (sc, pad, gap) = (|d| ui_util::sc(d, dpi), ui_util::sc(10, dpi), ui_util::sc(6, dpi));
    let (mut y, mut items) = (pad, Vec::new());
    let sizes = w.kind.allowed_sizes();
    if !sizes.is_empty() {
        let cell_w = ((width - pad * 2 - gap * (sizes.len() as i32 - 1)) / sizes.len() as i32).max(sc(40));
        let sh = sc(30);
        for (i, &(sw, sh_u)) in sizes.iter().enumerate() {
            let x = pad + i as i32 * (cell_w + gap);
            items.push(HitItem { rect: RECT { left: x, top: y, right: x + cell_w, bottom: y + sh }, label: format!("{sw}×{sh_u}"), active: w.w == sw && w.h == sh_u, danger: false, action: Action::Size(sw, sh_u) });
        }
        y += sh + gap + sc(2);
    }
    let mut push_row = |label: &str, danger: bool, action: Action| {
        let rh = sc(ROW_H_DIP);
        items.push(HitItem { rect: RECT { left: pad, top: y, right: width - pad, bottom: y + rh }, label: label.to_string(), active: false, danger, action });
        y += rh + sc(2);
    };
    if w.kind == WidgetKind::Photo {
        push_row(t!("Выбрать фото…", "Choose photo…", tw: "選擇照片…"), false, Action::PickPhoto);
        if !w.asset_id.is_empty() { push_row(t!("Кадрировать…", "Crop photo…", tw: "裁切照片…"), false, Action::CropPhoto); }
    }
    if w.kind == WidgetKind::Forecast { push_row(t!("Город погоды…", "Weather city…", tw: "天氣城市…"), false, Action::WeatherCity); }
    if let Some(grp) = session::draft_profile().and_then(|p| stacks::stack_of(&p.stacks, &w.id).cloned()) {
        let pos = grp.ordered_ids.iter().position(|m| m == &grp.active_id).unwrap_or(0) + 1;
        let len = grp.ordered_ids.len();
        push_row(&tf!("Следующий в стеке ({}/{})", "Next in stack ({}/{})", tw: "堆疊下一個 ({}/{})", pos, len), false, Action::StackStep(grp.id.clone(), 1));
        push_row(t!("Предыдущий в стеке", "Previous in stack", tw: "堆疊上一個"), false, Action::StackStep(grp.id.clone(), -1));
        push_row(t!("Выше в стеке", "Move up in stack", tw: "在堆疊中上移"), false, Action::StackReorder(grp.id.clone(), -1));
        push_row(t!("Ниже в стеке", "Move down in stack", tw: "在堆疊中下移"), false, Action::StackReorder(grp.id.clone(), 1));
        push_row(t!("Извлечь из стека", "Extract from stack", tw: "從堆疊取出"), false, Action::StackExtract);
    }
    push_row(t!("Переместить", "Move", tw: "移動"), false, Action::Move);
    push_row(t!("Скрыть", "Hide", tw: "隱藏"), false, Action::Hide);
    push_row(t!("Удалить", "Delete", tw: "刪除"), true, Action::Delete);
    (items, y + pad)
}

pub(crate) fn has_user_content(w: &WidgetInstance) -> bool {
    !w.asset_id.is_empty() || (matches!(w.kind, WidgetKind::Notes | WidgetKind::Timer) && !w.content_id.is_empty())
}

unsafe fn paint(st: &PopState) {
    let (face, dpi, w, h) = (ui_util::ui_face(), st.dpi, st.w, st.h);
    ui_util::with_layered_surface(st.hwnd, w, h, |g, _| {
        let stroke = ui_util::sc(1, dpi).max(1) as f32;
        ui_util::fill_round_rect(g, stroke * 0.5, stroke * 0.5, w as f32 - stroke, h as f32 - stroke, ui_util::sc(16, dpi) as f32, ui_util::panel_bg(246), ui_util::rim_col(52), stroke);
        for (i, item) in st.items.iter().enumerate() {
            let (hovered, down, is_size) = (st.hover == Some(i), st.pressed == Some(i), matches!(item.action, Action::Size(_, _)));
            let bg = if item.active { tokens::argb(tokens::ACCENT, if down { 195 } else { 255 }) }
                else if down { tokens::argb(0xFFFFFF, 54) } else if hovered { tokens::argb(0xFFFFFF, 34) }
                else if is_size { tokens::argb(0xFFFFFF, 16) } else { 0 };
            let fg = if item.active { tokens::argb(tokens::ON_ACCENT, 255) }
                else if item.danger { tokens::argb(tokens::TODAY, 255) } else { tokens::argb(tokens::FG, 245) };
            let r = item.rect;
            ui_util::fill_round_rect(g, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, ui_util::sc(9, dpi) as f32, bg, 0, 0.0);
            let tr = if is_size { r } else { RECT { left: r.left + ui_util::sc(10, dpi), right: r.right - ui_util::sc(8, dpi), ..r } };
            ui_util::draw_text_gp(g, &item.label, tr, &face, ui_util::sc(13, dpi) as f32, item.active, fg, if is_size { StringAlignmentCenter } else { StringAlignmentNear });
        }
    });
}

fn execute_action(owner: HWND, widget_id: &str, action: Action) {
    close();
    match action {
        Action::Size(sw, sh) => if let Some(Err(e)) = session::mutate_draft(|d| d.resize(widget_id, sw, sh)) {
            session::set_error(Some(session::place_error_text(e).into()));
        },
        Action::Move => session::start_place_mode(widget_id),
        Action::PickPhoto => if let Some(asset_id) = dialogs::pick_and_import_photo(owner) {
            if let Some(Err(e)) = session::mutate_draft(|d| d.set_photo(widget_id, &asset_id, 50, 50, 100)) {
                session::set_error(Some(session::place_error_text(e).into()));
            }
        },
        Action::CropPhoto => dialogs::open_crop_dialog(owner, widget_id),
        Action::WeatherCity => dialogs::open_city_dialog(owner),
        Action::StackStep(sid, delta) => {
            if let Some(Err(e)) = session::mutate_draft(|d| d.stack_select(&sid, StackSelect::Step(delta))) {
                session::set_error(Some(session::place_error_text(e).into()));
            }
        }
        Action::StackReorder(sid, delta) => {
            if let Some(Err(e)) = session::mutate_draft(|d| d.stack_reorder(&sid, widget_id, delta)) {
                session::set_error(Some(session::place_error_text(e).into()));
            }
        }
        Action::StackExtract => {
            if let Some(Err(e)) = session::mutate_draft(|d| d.stack_extract(widget_id, None)) {
                session::set_error(Some(session::place_error_text(e).into()));
            }
        }
        Action::Hide => { let _ = session::mutate_draft(|d| d.set_visible(widget_id, false)); }
        Action::Delete => {
            if session::find_widget(widget_id).is_some_and(|w| has_user_content(&w)) {
                let title = crate::w(t!("Удалить виджет?", "Delete widget?", tw: "刪除微件？"));
                let body = crate::w(t!("Виджет содержит ваши данные. Убрать его с рабочего стола? Файл фото останется в библиотеке.", "This widget holds your content. Remove it from the desktop? Photo files stay in the library.", tw: "此微件包含您的內容。要將它從桌面移除嗎？照片檔案仍會保留在圖庫中。"));
                if unsafe { MessageBoxW(owner, body.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONWARNING) } != IDYES { return; }
            }
            let _ = session::mutate_draft(|d| d.remove_widget(widget_id));
        }
    }
}

unsafe extern "system" fn pop_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_SETCURSOR => {
            let mut pt = POINT::default(); GetCursorPos(&mut pt); ScreenToClient(h, &mut pt);
            let hand = POP.with_borrow(|slot| slot.as_ref().is_some_and(|st| st.items.iter().any(|it| ui_util::pt_in(it.rect, pt.x, pt.y))));
            ui_util::set_cursor_hand(hand); 1
        }
        WM_MOUSEMOVE => {
            ui_util::track_leave(h);
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            POP.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let next = st.items.iter().position(|it| ui_util::pt_in(it.rect, x, y));
                if next != st.hover { st.hover = next; unsafe { paint(st); } }
                Some(())
            }); 0
        }
        ui_util::WM_MOUSELEAVE => {
            POP.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                if st.hover.is_some() || st.pressed.is_some() { st.hover = None; st.pressed = None; unsafe { paint(st); } }
                Some(())
            }); 0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let hit = POP.with_borrow_mut(|slot| {
                let st = slot.as_mut()?;
                let idx = st.items.iter().position(|it| ui_util::pt_in(it.rect, x, y));
                st.pressed = idx; st.hover = idx;
                if idx.is_some() { unsafe { paint(st); } }
                idx
            });
            if hit.is_some() { SetCapture(h); } 0
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let (had_press, hit) = POP.with_borrow_mut(|slot| {
                let Some(st) = slot.as_mut() else { return (false, None); };
                let p = st.pressed.take();
                let now = st.items.iter().position(|it| ui_util::pt_in(it.rect, x, y));
                st.hover = now;
                let act = p.filter(|&i| Some(i) == now).and_then(|i| st.items.get(i)).map(|it| (st.owner, st.widget_id.clone(), it.action.clone()));
                if act.is_none() { unsafe { paint(st); } }
                (p.is_some(), act)
            });
            if had_press { ReleaseCapture(); }
            if let Some((owner, id, act)) = hit { execute_action(owner, &id, act); } 0
        }
        WM_NCDESTROY => {
            POP.with_borrow_mut(|slot| if slot.as_ref().is_some_and(|st| st.hwnd == h) { *slot = None; }); 0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub(crate) fn show(owner: HWND, widget_id: &str, pt: POINT) {
    close();
    let Some(w) = session::find_widget(widget_id) else { return; };
    let (mon, dpi) = ui_util::primary_monitor();
    let width = ui_util::sc(POP_W_DIP, dpi);
    let (items, height) = build_items(&w, width, dpi);
    let (x, y) = ui_util::clamp_window_pos(pt.x, pt.y, width, height, mon);
    unsafe {
        if !REGISTERED.swap(true, Relaxed) { ui_util::register_class(CLASS_NAME, Some(pop_proc), ptr::null_mut()); }
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, crate::w(CLASS_NAME).as_ptr(), ptr::null(), WS_POPUP, x, y, width, height, owner, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
        if hwnd.is_null() { return; }
        let st = PopState { hwnd, owner, widget_id: widget_id.to_string(), dpi, w: width, h: height, hover: None, pressed: None, items };
        paint(&st);
        let _ = SetWindowPos(hwnd, ptr::null_mut(), x, y, width, height, SWP_SHOWWINDOW);
        POP.with_borrow_mut(|slot| *slot = Some(st));
    }
}

pub(crate) fn is_open() -> bool {
    POP.with_borrow(|slot| slot.as_ref().is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 }))
}

pub(crate) fn close() {
    if let Some(st) = POP.with_borrow_mut(|slot| slot.take()) {
        if !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 } { unsafe { let _ = DestroyWindow(st.hwnd); } }
    }
}
