//! Luna desktop context submenu (`Luna`): profiles shortcut, profile toggle, and clock card switch.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::{menu, t};
use winrust_common::{install, launch, luna, settings, style};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{CreatePopupMenu, HMENU},
};

const PROFILE_ID: &str = "luna05";

// Disjoint from desktop/menu.rs (1..=69), layouts (90..=91, 1000..), app_menu (100..),
// viewmode (200..), ownstyle (250..), smart (601..=607), start_dir (900..), and newfile (4998..).
pub(crate) const PROFILES: usize = 820;
pub(crate) const TOGGLE: usize = 821;
pub(crate) const CLOCK: usize = 822;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MenuFlags {
    pub luna_checked: bool,
    pub clock_checked: bool,
    pub clock_enabled: bool,
}

/// Pure check/enabled state for the Luna submenu toggles.
pub(crate) fn menu_flags(luna_on: bool, clock_on: bool) -> MenuFlags {
    MenuFlags {
        luna_checked: luna_on,
        clock_checked: luna_on && clock_on,
        clock_enabled: luna_on,
    }
}

fn open_profiles() {
    let exe = install::settings_exe();
    if exe.is_file() {
        let _ = launch::executable_args(&exe, &["personalization"]);
    } else {
        settings::open("ms-settings:personalization");
    }
}

/// Appends the `Luna` submenu to the empty desktop background menu (`desk() == true`).
pub(crate) unsafe fn append(popup: HMENU) {
    let profile = luna::load();
    let flags = menu_flags(profile.enabled, profile.clock_widget);
    let sub = CreatePopupMenu();
    let profiles_lbl = t!("Профили рабочего стола…", "Desktop profiles…", ar: "ملفات تعريف سطح المكتب…", ja: "デスクトップ プロファイル…", pt: "Perfis da área de trabalho…", zh: "桌面配置文件…", es: "Perfiles de escritorio…", de: "Desktop-Profile…", fr: "Profils de bureau…", tr: "Masaüstü profilleri…", tw: "桌面設定檔…", ko: "바탕 화면 프로필…", uk: "Профілі робочого стола…", pl: "Profile pulpitu…");
    let toggle_lbl = t!("Профиль Luna", "Luna profile", ar: "ملف Luna", ja: "Luna プロファイル", pt: "Perfil Luna", zh: "Luna 配置文件", es: "Perfil Luna", de: "Luna-Profil", fr: "Profil Luna", tr: "Luna profili", tw: "Luna 設定檔", ko: "Luna 프로필", uk: "Профіль Luna", pl: "Profil Luna");
    let clock_lbl = t!("Карточка часов", "Clock card", ar: "بطاقة الساعة", ja: "時計カード", pt: "Cartão de relógio", zh: "时钟卡片", es: "Tarjeta de reloj", de: "Uhrkarte", fr: "Carte horloge", tr: "Saat kartı", tw: "時鐘卡片", ko: "시계 카드", uk: "Картка годинника", pl: "Karta zegara");
    menu::item(sub, PROFILES, "\u{E771}", profiles_lbl, false);
    menu::sep(sub);
    menu::item(sub, TOGGLE, "\u{E708}", toggle_lbl, flags.luna_checked);
    if flags.clock_enabled {
        menu::item(sub, CLOCK, "\u{E823}", clock_lbl, flags.clock_checked);
    } else {
        menu::item_off(sub, CLOCK, "\u{E823}", clock_lbl);
    }
    menu::submenu(popup, "\u{E708}", "Luna", sub);
}

/// Handles a picked Luna submenu command ID; returns `true` if `id` belongs to Luna.
pub(crate) fn handle(h: HWND, id: usize) -> bool {
    match id {
        PROFILES => {
            open_profiles();
            true
        }
        TOGGLE => {
            let res = if luna::enabled() {
                luna::disable_and_restore()
            } else {
                luna::enable_with_snapshot(PROFILE_ID)
            };
            match res {
                Ok(_) => {
                    style::broadcast();
                    luna::broadcast();
                    super::sync(h);
                }
                Err(e) => crate::warn(h, &e.to_string()),
            }
            true
        }
        CLOCK => {
            if !luna::enabled() { return true; }
            let next = !luna::load().clock_widget;
            match luna::set_clock_widget(next) {
                Ok(_) => {
                    luna::broadcast();
                    super::sync(h);
                }
                Err(e) => crate::warn(h, &e.to_string()),
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_flags_disable_and_uncheck_clock_when_luna_is_off() {
        assert_eq!(
            menu_flags(false, false),
            MenuFlags { luna_checked: false, clock_checked: false, clock_enabled: false }
        );
        assert_eq!(
            menu_flags(false, true),
            MenuFlags { luna_checked: false, clock_checked: false, clock_enabled: false }
        );
        assert_eq!(
            menu_flags(true, false),
            MenuFlags { luna_checked: true, clock_checked: false, clock_enabled: true }
        );
        assert_eq!(
            menu_flags(true, true),
            MenuFlags { luna_checked: true, clock_checked: true, clock_enabled: true }
        );
    }

    #[test]
    fn luna_menu_ids_are_disjoint_from_other_desktop_ranges() {
        for id in [PROFILES, TOGGLE, CLOCK] {
            assert!(id > 69 && id != 90 && id != 91);
            assert!(!(crate::viewmode::FIRST..=crate::viewmode::CHECKS).contains(&id));
            assert!(!(crate::ownstyle::FIRST..=crate::ownstyle::LAST).contains(&id));
            assert!(!(601..=607).contains(&id));
            assert!(!(crate::start_dir::FIRST..=crate::start_dir::LAST).contains(&id));
            assert!(id < 1000);
        }
    }
}
