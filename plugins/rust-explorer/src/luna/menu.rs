//! Luna desktop context submenu (`Luna`): edit mode, gallery, profiles, presets, and profile toggle.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::{menu, t};
use winrust_common::{install, launch, luna, settings, style};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{CreatePopupMenu, HMENU},
};

const LUNA05_ID: &str = "luna05";
const AURORA_ID: &str = "aurora";

// Disjoint from desktop/menu.rs (1..=69), layouts (90..=91, 1000..), app_menu (100..),
// viewmode (200..), ownstyle (250..), smart (601..=607), start_dir (900..), and newfile (4998..).
pub(crate) const EDIT: usize = 820;
pub(crate) const GALLERY: usize = 821;
pub(crate) const PROFILES: usize = 822;
pub(crate) const PRESET_LUNA05: usize = 823;
pub(crate) const PRESET_AURORA: usize = 824;
pub(crate) const TOGGLE: usize = 825;
pub(crate) const RESET_PRESET: usize = 826;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MenuFlags {
    pub luna_checked: bool,
    pub actions_enabled: bool,
    pub luna05_checked: bool,
    pub aurora_checked: bool,
}

/// Pure check/enabled state for the Luna submenu items.
pub(crate) fn menu_flags(luna_on: bool, profile_id: &str) -> MenuFlags {
    let id = profile_id.trim();
    MenuFlags {
        luna_checked: luna_on,
        actions_enabled: luna_on,
        luna05_checked: luna_on && id != AURORA_ID,
        aurora_checked: luna_on && id == AURORA_ID,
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

unsafe fn add_toggle_item(sub: HMENU, id: usize, glyph: &'static str, label: &str, enabled: bool, checked: bool) {
    if enabled {
        menu::item(sub, id, glyph, label, checked);
    } else {
        menu::item_off(sub, id, glyph, label);
    }
}

/// Appends the `Luna` submenu to the empty desktop background menu (`desk() == true`).
pub(crate) unsafe fn append(popup: HMENU) {
    let profile = luna::load();
    let flags = menu_flags(profile.enabled, &profile.profile_id);
    let sub = CreatePopupMenu();

    let edit_lbl = t!("Изменить виджеты", "Edit widgets", ar: "تحرير الأدوات", ja: "ウィジェットを編集", pt: "Editar widgets", zh: "编辑小组件", es: "Editar widgets", de: "Widgets bearbeiten", fr: "Modifier les widgets", tr: "Araçları düzenle", tw: "編輯微件", ko: "위젯 편집", uk: "Змінити віджети", pl: "Edytuj widżety");
    let gallery_lbl = t!("Добавить виджет…", "Add widget…", ar: "إضافة أداة…", ja: "ウィジェットを追加…", pt: "Adicionar widget…", zh: "添加小组件…", es: "Agregar widget…", de: "Widget hinzufügen…", fr: "Ajouter un widget…", tr: "Araç ekle…", tw: "新增微件…", ko: "위젯 추가…", uk: "Додати віджет…", pl: "Dodaj widżet…");
    let profiles_lbl = t!("Профили…", "Profiles…", ar: "ملفات التعريف…", ja: "プロファイル…", pt: "Perfis…", zh: "配置文件…", es: "Perfiles…", de: "Profile…", fr: "Profils…", tr: "Profiller…", tw: "設定檔…", ko: "프로필…", uk: "Профілі…", pl: "Profile…");
    let luna05_lbl = t!("Луна 05", "Luna 05", ar: "Luna 05", ja: "Luna 05", pt: "Luna 05", zh: "Luna 05", es: "Luna 05", de: "Luna 05", fr: "Luna 05", tr: "Luna 05", tw: "Luna 05", ko: "Luna 05", uk: "Місяць 05", pl: "Luna 05");
    let aurora_lbl = t!("Сияние", "Aurora", ar: "Aurora", ja: "Aurora", pt: "Aurora", zh: "Aurora", es: "Aurora", de: "Aurora", fr: "Aurora", tr: "Aurora", tw: "極光", ko: "Aurora", uk: "Сяйво", pl: "Aurora");
    let toggle_lbl = t!("Профиль Luna", "Luna profile", ar: "ملف Luna", ja: "Luna プロファイル", pt: "Perfil Luna", zh: "Luna 配置文件", es: "Perfil Luna", de: "Luna-Profil", fr: "Profil Luna", tr: "Luna profili", tw: "Luna 設定檔", ko: "Luna 프로필", uk: "Профіль Luna", pl: "Profil Luna");
    let reset_lbl = t!("Восстановить эталон", "Restore preset layout", ar: "استعادة التخطيط الافتراضي", ja: "標準レイアウトを復元", pt: "Restaurar layout padrão", zh: "恢复预设布局", es: "Restaurar diseño preestablecido", de: "Standardlayout wiederherstellen", fr: "Restaurer la disposition", tr: "Varsayılan düzeni geri yükle", tw: "還原預設版面", ko: "기본 레이아웃 복원", uk: "Відновити еталон", pl: "Przywróć układ domyślny");

    add_toggle_item(sub, EDIT, "\u{E70F}", edit_lbl, flags.actions_enabled, false);
    add_toggle_item(sub, GALLERY, "\u{E710}", gallery_lbl, flags.actions_enabled, false);
    add_toggle_item(sub, RESET_PRESET, "\u{E72C}", reset_lbl, flags.actions_enabled, false);
    menu::item(sub, PROFILES, "\u{E771}", profiles_lbl, false);
    menu::sep(sub);
    add_toggle_item(sub, PRESET_LUNA05, "\u{E708}", luna05_lbl, flags.actions_enabled, flags.luna05_checked);
    add_toggle_item(sub, PRESET_AURORA, "\u{E790}", aurora_lbl, flags.actions_enabled, flags.aurora_checked);
    menu::sep(sub);
    menu::item(sub, TOGGLE, "\u{E708}", toggle_lbl, flags.luna_checked);
    menu::submenu(popup, "\u{E708}", "Luna", sub);
}

fn switch_to(h: HWND, profile_id: &str) {
    if !luna::enabled() { return; }
    match luna::switch_profile(profile_id) {
        Ok(_) => {
            luna::broadcast();
            super::sync(h);
        }
        Err(e) => crate::warn(h, &e.to_string()),
    }
}

/// Handles a picked Luna submenu command ID; returns `true` if `id` belongs to Luna.
pub(crate) fn handle(h: HWND, id: usize) -> bool {
    match id {
        EDIT => {
            if luna::enabled() { super::editor::enter_edit(h); }
            true
        }
        GALLERY => {
            if luna::enabled() { super::editor::open_gallery(h); }
            true
        }
        RESET_PRESET => {
            if luna::enabled() { super::editor::reset_to_preset_layout(h); }
            true
        }
        PROFILES => {
            open_profiles();
            true
        }
        PRESET_LUNA05 => {
            switch_to(h, LUNA05_ID);
            true
        }
        PRESET_AURORA => {
            switch_to(h, AURORA_ID);
            true
        }
        TOGGLE => {
            let res = if luna::enabled() {
                luna::disable_and_restore()
            } else {
                luna::enable_with_snapshot(LUNA05_ID)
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
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_flags_disable_actions_and_presets_when_luna_is_off() {
        assert_eq!(
            menu_flags(false, LUNA05_ID),
            MenuFlags { luna_checked: false, actions_enabled: false, luna05_checked: false, aurora_checked: false }
        );
        assert_eq!(
            menu_flags(true, LUNA05_ID),
            MenuFlags { luna_checked: true, actions_enabled: true, luna05_checked: true, aurora_checked: false }
        );
        assert_eq!(
            menu_flags(true, AURORA_ID),
            MenuFlags { luna_checked: true, actions_enabled: true, luna05_checked: false, aurora_checked: true }
        );
    }

    #[test]
    fn luna_menu_ids_are_disjoint_from_other_desktop_ranges() {
        for id in [EDIT, GALLERY, PROFILES, PRESET_LUNA05, PRESET_AURORA, TOGGLE, RESET_PRESET] {
            assert!((820..=826).contains(&id), "id={id}");
            assert!(id > 69 && id != 90 && id != 91);
            assert!(!(crate::viewmode::FIRST..=crate::viewmode::CHECKS).contains(&id));
            assert!(!(crate::ownstyle::FIRST..=crate::ownstyle::LAST).contains(&id));
            assert!(!(601..=607).contains(&id));
            assert!(!(crate::start_dir::FIRST..=crate::start_dir::LAST).contains(&id));
            assert!(id < 1000);
        }
    }
}
