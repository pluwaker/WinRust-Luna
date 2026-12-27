//! Desktop profile (Luna M3) controls on Personalization.

use super::*;
use winrust_common::luna as ln;

#[path = "luna_media.rs"]
mod luna_media;
pub(crate) use luna_media::{cycle_lyrics_source, cycle_media_source, cycle_top_gap, toggle_trace};

const PRESET_LUNA05: &str = "luna05";
const PRESET_AURORA: &str = "aurora";

fn heading() -> &'static str {
    t!("Профили рабочего стола", "Desktop profiles", ar: "ملفات تعريف سطح المكتب", ja: "デスクトップ プロファイル", pt: "Perfis da área de trabalho", zh: "桌面配置文件", es: "Perfiles de escritorio", de: "Desktop-Profile", fr: "Profils de bureau", tr: "Masaüstü profilleri", tw: "桌面設定檔", ko: "바탕 화면 프로필", uk: "Профілі робочого стола", pl: "Profile pulpitu")
}

fn luna_on() -> Option<bool> {
    Some(ln::enabled())
}

fn desktop_host_active() -> bool {
    unsafe { !FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()).is_null() }
}

fn native_desktop_enabled() -> bool {
    sys::dword(HKEY_CURRENT_USER, r"Software\rs-shell", "NativeDesktop") == Some(1)
}

/// Display label for a built-in Luna preset id.
pub(crate) fn preset_label(id: &str) -> &'static str {
    match id.trim() {
        PRESET_AURORA => t!("Сияние", "Aurora", ar: "أورورا", ja: "オーロラ", pt: "Aurora", zh: "极光", es: "Aurora", de: "Aurora", fr: "Aurore", tr: "Aurora", tw: "極光", ko: "오로라", uk: "Сяйво", pl: "Zorza"),
        _ => t!("Луна 05", "Luna 05", ar: "لونا 05", ja: "Luna 05", pt: "Luna 05", zh: "Luna 05", es: "Luna 05", de: "Luna 05", fr: "Luna 05", tr: "Luna 05", tw: "Luna 05", ko: "Luna 05", uk: "Луна 05", pl: "Luna 05"),
    }
}

/// Alternates between the two built-in presets (`luna05` and `aurora`).
pub(crate) fn next_preset_id(current: &str) -> &'static str {
    if current.trim() == PRESET_AURORA { PRESET_LUNA05 } else { PRESET_AURORA }
}

fn preset_value() -> String {
    preset_label(&ln::load().profile_id).into()
}

fn preset_hint() -> &'static str {
    t!("Нажмите, чтобы переключить «Луна 05» (11 виджетов) и «Сияние» (5 виджетов)", "Click to switch between Luna 05 (11 widgets) and Aurora (5 widgets)", ar: "انقر للتبديل بين Luna 05 (11 أداة) وAurora (5 أدوات)", ja: "クリックして Luna 05（11個）とオーロラ（5個）を切り替え", pt: "Clique para alternar entre Luna 05 (11 widgets) e Aurora (5 widgets)", zh: "点击在 Luna 05（11 个小组件）与极光（5 个小组件）间切换", es: "Haz clic para cambiar entre Luna 05 (11 widgets) y Aurora (5 widgets)", de: "Klicken, um zwischen Luna 05 (11 Widgets) und Aurora (5 Widgets) zu wechseln", fr: "Cliquez pour basculer entre Luna 05 (11 widgets) et Aurore (5 widgets)", tr: "Luna 05 (11 araç) ve Aurora (5 araç) arasında geçiş yapmak için tıklayın", tw: "按一下可在 Luna 05（11 個小工具）與極光（5 個小工具）間切換", ko: "클릭하여 Luna 05(위젯 11개)와 오로라(위젯 5개) 전환", uk: "Натисніть, щоб перемкнути «Луна 05» (11 віджетів) та «Сяйво» (5 віджетів)", pl: "Kliknij, aby przełączyć między Luna 05 (11 widżetów) a Zorza (5 widżetów)")
}

/// Summary of visible and hidden widgets in the active profile.
pub(crate) fn widgets_summary(widgets: &[ln::WidgetInstance]) -> String {
    let visible = widgets.iter().filter(|w| w.visible).count();
    let hidden = widgets.len().saturating_sub(visible);
    tf!("{} видимых, {} скрыто", "{} visible, {} hidden", ar: "{} مرئية، {} مخفية", ja: "表示 {}、非表示 {}", pt: "{} visíveis, {} ocultos", zh: "{} 个显示，{} 个隐藏", es: "{} visibles, {} ocultos", de: "{} sichtbar, {} ausgeblendet", fr: "{} visibles, {} masqués", tr: "{} görünür, {} gizli", tw: "{} 個顯示，{} 個隱藏", ko: "표시 {}, 숨김 {}", uk: "{} видимих, {} приховано", pl: "{} widocznych, {} ukrytych", visible, hidden)
}

fn side_label(side: &str) -> &'static str {
    match side.trim().to_ascii_lowercase().as_str() {
        "top" => t!("сверху", "top", ar: "أعلى", ja: "上", pt: "superior", zh: "顶部", es: "arriba", de: "oben", fr: "haut", tr: "üst", tw: "頂部", ko: "위쪽", uk: "згори", pl: "góra"),
        "left" => t!("слева", "left", ar: "يسار", ja: "左", pt: "esquerda", zh: "左侧", es: "izquierda", de: "links", fr: "gauche", tr: "sol", tw: "左側", ko: "왼쪽", uk: "ліворуч", pl: "lewa"),
        "right" => t!("справа", "right", ar: "يمين", ja: "右", pt: "direita", zh: "右侧", es: "derecha", de: "rechts", fr: "droite", tr: "sağ", tw: "右側", ko: "오른쪽", uk: "праворуч", pl: "prawa"),
        "" => t!("по умолчанию", "default", ar: "افتراضي", ja: "既定", pt: "padrão", zh: "默认", es: "predeterminado", de: "Standard", fr: "défaut", tr: "varsayılan", tw: "預設", ko: "기본", uk: "за замовчуванням", pl: "domyślnie"),
        _ => t!("снизу", "bottom", ar: "أسفل", ja: "下", pt: "inferior", zh: "底部", es: "abajo", de: "unten", fr: "bas", tr: "alt", tw: "底部", ko: "아래쪽", uk: "знизу", pl: "dół"),
    }
}

/// Pure A02 rollback summary describing the saved pre-Luna snapshot restored on toggle off.
pub(crate) fn rollback_summary(prev: Option<&ln::PrevSnapshot>) -> Option<String> {
    let p = prev?;
    let style = if p.style.trim().is_empty() { "normal" } else { p.style.trim() };
    let opacity = p.bar_opacity.min(100);
    let side = side_label(&p.side);
    let layout = if p.floating {
        t!("плавающая", "floating", ar: "عائم", ja: "フローティング", pt: "flutuante", zh: "悬浮", es: "flotante", de: "schwebend", fr: "flottante", tr: "yüzen", tw: "浮動", ko: "플로팅", uk: "плаваюча", pl: "pływający")
    } else {
        t!("у края", "docked", ar: "مثبّت", ja: "固定", pt: "encaixada", zh: "停靠", es: "acoplada", de: "angedockt", fr: "ancrée", tr: "sabit", tw: "停靠", ko: "고정", uk: "біля краю", pl: "zadokowany")
    };
    Some(tf!("{}, {}%, {}, {}", "{}, {}%, {}, {}", ar: "{}، {}%، {}، {}", ja: "{}、{}%、{}、{}", pt: "{}, {}%, {}, {}", zh: "{}，{}%，{}，{}", es: "{}, {}%, {}, {}", de: "{}, {} %, {}, {}", fr: "{}, {} %, {}, {}", tr: "{}, %{}, {}, {}", tw: "{}，{}%，{}，{}", ko: "{}, {}%, {}, {}", uk: "{}, {}%, {}, {}", pl: "{}, {}%, {}, {}", style, opacity, layout, side))
}

/// Pure A03 status text describing whether desktop widget cards can appear on the active host.
pub(crate) fn status_text(host_active: bool, native_desktop: bool) -> &'static str {
    if native_desktop {
        t!("NativeDesktop: карточки недоступны, док и капсулы работают", "NativeDesktop: cards unavailable; dock & capsules work", ar: "‏NativeDesktop: البطاقات غير متاحة؛ الشريط والكبسولات تعمل", ja: "NativeDesktop: カード不可、ドックとカプセルは動作", pt: "NativeDesktop: cartões indisponíveis; dock e cápsulas funcionam", zh: "NativeDesktop：卡片不可用；程序坞和胶囊可用", es: "NativeDesktop: tarjetas no disponibles; dock y cápsulas funcionan", de: "NativeDesktop: Karten aus; Dock und Kapseln aktiv", fr: "NativeDesktop : cartes indisponibles ; dock et capsules actifs", tr: "NativeDesktop: kartlar kapalı; dock ve kapsüller çalışır", tw: "NativeDesktop：卡片不可用；Dock 與膠囊仍可運作", ko: "NativeDesktop: 카드 불가, 도크와 캡슐 작동", uk: "NativeDesktop: картки недоступні, док і капсули працюють", pl: "NativeDesktop: karty niedostępne; dok i kapsuły działają")
    } else if !host_active {
        t!("rs-desktop не активен: карточки недоступны, док и капсулы работают", "rs-desktop inactive: cards unavailable; dock & capsules work", ar: "‏rs-desktop غير نشط: البطاقات غير متاحة؛ الشريط والكبسولات تعمل", ja: "rs-desktop 非稼働: カード不可、ドックとカプセルは動作", pt: "rs-desktop inativo: cartões indisponíveis; dock e cápsulas funcionam", zh: "rs-desktop 未运行：卡片不可用；程序坞和胶囊可用", es: "rs-desktop inactivo: tarjetas no disponibles; dock y cápsulas funcionan", de: "rs-desktop inaktiv: Karten aus; Dock und Kapseln aktiv", fr: "rs-desktop inactif : cartes indisponibles ; dock et capsules actifs", tr: "rs-desktop etkin değil: kartlar kapalı; dock ve kapsüller çalışır", tw: "rs-desktop 未執行：卡片不可用；Dock 與膠囊仍可運作", ko: "rs-desktop 비활성: 카드 불가, 도크와 캡슐 작동", uk: "rs-desktop не активний: картки недоступні, док і капсули працюють", pl: "rs-desktop nieaktywny: karty niedostępne; dok i kapsuły działają")
    } else {
        t!("rs-desktop активен: карточки, док и капсулы доступны", "rs-desktop active: cards, dock & capsules available", ar: "‏rs-desktop نشط: البطاقات والشريط والكبسولات متاحة", ja: "rs-desktop 稼働中: カード・ドック・カプセル利用可", pt: "rs-desktop ativo: cartões, dock e cápsulas disponíveis", zh: "rs-desktop 运行中：卡片、程序坞和胶囊可用", es: "rs-desktop activo: tarjetas, dock y cápsulas disponibles", de: "rs-desktop aktiv: Karten, Dock und Kapseln verfügbar", fr: "rs-desktop actif : cartes, dock et capsules disponibles", tr: "rs-desktop etkin: kartlar, dock ve kapsüller kullanılabilir", tw: "rs-desktop 執行中：卡片、Dock 與膠囊皆可使用", ko: "rs-desktop 활성: 카드, 도크, 캡슐 사용 가능", uk: "rs-desktop активний: картки, док і капсули доступні", pl: "rs-desktop aktywny: karty, dok i kapsuły dostępne")
    }
}

fn build_rows(profile: &ln::Profile, status: &'static str, has_backup: bool) -> Vec<Row> {
    let mut out = vec![
        Row::Header(heading().into()),
        Row::Switch(
            t!("Профиль Luna", "Luna profile", ar: "ملف Luna", ja: "Luna プロファイル", pt: "Perfil Luna", zh: "Luna 配置文件", es: "Perfil Luna", de: "Luna-Profil", fr: "Profil Luna", tr: "Luna profili", tw: "Luna 設定檔", ko: "Luna 프로필", uk: "Профіль Luna", pl: "Profil Luna").into(),
            luna_on,
            Op::LunaToggle,
        ),
    ];
    if profile.enabled {
        out.extend([
            Row::Hint(
                Box::new(Row::Cycle(
                    t!("Пресет Luna", "Luna preset", ar: "إعداد Luna المسبق", ja: "Luna プリセット", pt: "Predefinição Luna", zh: "Luna 预设", es: "Preajuste de Luna", de: "Luna-Voreinstellung", fr: "Préréglage Luna", tr: "Luna ön ayarı", tw: "Luna 預設集", ko: "Luna 프리셋", uk: "Пресет Luna", pl: "Preset Luna").into(),
                    preset_value,
                    Op::LunaPreset,
                )),
                preset_hint().into(),
            ),
            Row::Cycle(
                t!("Изменить виджеты на рабочем столе", "Edit widgets on desktop", ar: "تعديل الأدوات على سطح المكتب", ja: "デスクトップ上のウィジェットを編集", pt: "Editar widgets na área de trabalho", zh: "编辑桌面小组件", es: "Editar widgets en el escritorio", de: "Widgets auf dem Desktop bearbeiten", fr: "Modifier les widgets sur le bureau", tr: "Masaüstündeki araçları düzenle", tw: "編輯桌面上的小工具", ko: "바탕 화면 위젯 편집", uk: "Змінити віджети на робочому столі", pl: "Edytuj widżety na pulpicie").into(),
                String::new,
                Op::LunaEdit,
            ),
            Row::Cycle(
                t!("Галерея виджетов", "Widget gallery", ar: "معرض الأدوات", ja: "ウィジェット ギャラリー", pt: "Galeria de widgets", zh: "小组件库", es: "Galería de widgets", de: "Widget-Galerie", fr: "Galerie de widgets", tr: "Araç galerisi", tw: "小工具圖庫", ko: "위젯 갤러리", uk: "Галерея віджетів", pl: "Galeria widżetów").into(),
                String::new,
                Op::LunaGallery,
            ),
            Row::Info(
                t!("Виджеты", "Widgets", ar: "الأدوات", ja: "ウィジェット", pt: "Widgets", zh: "小组件", es: "Widgets", de: "Widgets", fr: "Widgets", tr: "Araçlar", tw: "小工具", ko: "위젯", uk: "Віджети", pl: "Widżety").into(),
                widgets_summary(&profile.widgets),
            ),
        ]);
        out.extend(luna_media::rows(profile));
        out.push(Row::Cycle(
            t!("Восстановить эталон Luna 05", "Restore Luna 05 factory", ar: "استعادة تخطيط Luna 05 الأصلي", ja: "Luna 05 初期配置を復元", pt: "Restaurar padrão Luna 05", zh: "恢复 Luna 05 默认布局", es: "Restaurar Luna 05 de fábrica", de: "Luna 05 Standard wiederherstellen", fr: "Restaurer Luna 05 d’origine", tr: "Luna 05 varsayılanını geri yükle", tw: "還原 Luna 05 預設版面", ko: "Luna 05 기본 배치 복원", uk: "Відновити еталон Luna 05", pl: "Przywróć wzorzec Luna 05").into(),
            String::new,
            Op::LunaRestoreFactory,
        ));
        if has_backup {
            out.push(Row::Cycle(
                t!("Вернуть личную копию", "Restore personal backup", ar: "استعادة النسخة الشخصية", ja: "個人バックアップを復元", pt: "Restaurar cópia pessoal", zh: "恢复个人备份", es: "Restaurar copia personal", de: "Persönliche Sicherung wiederherstellen", fr: "Restaurer la sauvegarde personnelle", tr: "Kişisel yedeği geri yükle", tw: "還原個人備份", ko: "개인 백업 복원", uk: "Повернути особисту копію", pl: "Przywróć kopię osobistą").into(),
                String::new,
                Op::LunaRestoreBackup,
            ));
        }
    }
    out.push(Row::Info(
        t!("Состояние рабочего стола", "Desktop status", ar: "حالة سطح المكتب", ja: "デスクトップの状態", pt: "Status da área de trabalho", zh: "桌面状态", es: "Estado del escritorio", de: "Desktop-Status", fr: "État du bureau", tr: "Masaüstü durumu", tw: "桌面狀態", ko: "바탕 화면 상태", uk: "Стан робочого стола", pl: "Stan pulpitu").into(),
        status.into(),
    ));
    if profile.enabled {
        out.push(Row::Info(
            t!("Раскладка панелей", "Bar layout", ar: "تخطيط الأشرطة", ja: "バーの配置", pt: "Layout das barras", zh: "栏布局", es: "Diseño de barras", de: "Leistenlayout", fr: "Disposition des barres", tr: "Çubuk düzeni", tw: "工具列版面", ko: "표시줄 레이아웃", uk: "Розташування панелей", pl: "Układ pasków").into(),
            t!("Док и капсула сверху; доп. мониторы со своими индикаторами", "Dock + top-right capsule; secondary monitors keep theirs", ar: "الشريط والكبسولة بالأعلى؛ الشاشات الثانوية تحتفظ بمؤشراتها", ja: "ドック＋右上カプセル（副モニターは個別表示）", pt: "Dock + cápsula superior; monitores extras mantêm os seus", zh: "程序坞＋右上胶囊；副屏保留各自指示器", es: "Dock + cápsula superior; monitores extras conservan los suyos", de: "Dock + Kapsel oben rechts; Nebenmonitore behalten eigene", fr: "Dock + capsule en haut ; écrans secondaires inchangés", tr: "Dock + sağ üst kapsül; ikincil ekranlar kendininkini korur", tw: "Dock＋右上膠囊；副螢幕保留各自指示器", ko: "도크 + 우상단 캡슐, 보조 모니터는 개별 유지", uk: "Док і капсула зверху; дод. монітори мають власні", pl: "Dok + kapsuła u góry; dodatkowe monitory mają własne").into(),
        ));
        if let Some(summary) = rollback_summary(profile.prev.as_ref()) {
            out.push(Row::Info(
                t!("Откат к стилю", "Rollback target", ar: "هدف التراجع", ja: "復元対象", pt: "Alvo de reversão", zh: "回滚目标", es: "Destino al revertir", de: "Rücksetzziel", fr: "Cible de retour", tr: "Geri alma hedefi", tw: "還原目標", ko: "복원 대상", uk: "Відкат до стилю", pl: "Cel przywracania").into(),
                summary,
            ));
        }
    }
    out
}

pub(crate) fn rows() -> Vec<Row> {
    let profile = ln::load();
    build_rows(&profile, status_text(desktop_host_active(), native_desktop_enabled()), ln::backup::has_user_backup())
}

pub(crate) fn toggle() {
    let res = if ln::enabled() {
        ln::disable_and_restore()
    } else {
        ln::enable_with_snapshot(PRESET_LUNA05)
    };
    match res {
        Ok(_) => {
            ln::broadcast();
            winrust_common::style::broadcast();
        }
        Err(e) => note(tf!("Не удалось переключить профиль Luna: {}", "Could not toggle Luna profile: {}", ar: "تعذّر تبديل ملف Luna: {}", ja: "Luna プロファイルを切り替えられませんでした: {}", pt: "Não foi possível alternar o perfil Luna: {}", zh: "无法切换 Luna 配置文件：{}", es: "No se pudo cambiar el perfil Luna: {}", de: "Luna-Profil konnte nicht umgeschaltet werden: {}", fr: "Impossible de basculer le profil Luna : {}", tr: "Luna profili değiştirilemedi: {}", tw: "無法切換 Luna 設定檔：{}", ko: "Luna 프로필을 전환할 수 없습니다: {}", uk: "Не вдалося перемкнути профіль Luna: {}", pl: "Nie udało się przełączyć profilu Luna: {}", e)),
    }
}

pub(crate) fn switch_preset() {
    if !ln::enabled() { return; }
    let next = next_preset_id(&ln::load().profile_id);
    match ln::switch_profile(next) {
        Ok(_) => ln::broadcast(),
        Err(e) => note(tf!("Не удалось переключить пресет Luna: {}", "Could not switch Luna preset: {}", ar: "تعذّر تبديل إعداد Luna المسبق: {}", ja: "Luna プリセットを切り替えられませんでした: {}", pt: "Não foi possível alternar a predefinição Luna: {}", zh: "无法切换 Luna 预设：{}", es: "No se pudo cambiar el preajuste de Luna: {}", de: "Luna-Voreinstellung konnte nicht gewechselt werden: {}", fr: "Impossible de changer le préréglage Luna : {}", tr: "Luna ön ayarı değiştirilemedi: {}", tw: "無法切換 Luna 預設集：{}", ko: "Luna 프리셋을 전환할 수 없습니다: {}", uk: "Не вдалося перемкнути пресет Luna: {}", pl: "Nie udało się przełączyć presetu Luna: {}", e)),
    }
}

pub(crate) fn open_edit() {
    if ln::enabled() { ln::broadcast_cmd(ln::CMD_EDIT_ENTER); }
}

pub(crate) fn open_gallery() {
    if ln::enabled() { ln::broadcast_cmd(ln::CMD_GALLERY_OPEN); }
}

pub(crate) fn restore_factory() {
    if !ln::enabled() { return; }
    match ln::backup::restore_luna05_factory() {
        Ok(_) => ln::broadcast(),
        Err(e) => note(tf!("Не удалось восстановить эталон Luna 05: {}", "Could not restore Luna 05 factory: {}", ar: "تعذّرت استعادة تخطيط Luna 05 الأصلي: {}", ja: "Luna 05 初期配置を復元できませんでした: {}", pt: "Não foi possível restaurar o padrão Luna 05: {}", zh: "无法恢复 Luna 05 默认布局：{}", es: "No se pudo restaurar Luna 05 de fábrica: {}", de: "Luna 05 Standard konnte nicht wiederhergestellt werden: {}", fr: "Impossible de restaurer Luna 05 d’origine : {}", tr: "Luna 05 varsayılanı geri yüklenemedi: {}", tw: "無法還原 Luna 05 預設版面：{}", ko: "Luna 05 기본 배치를 복원할 수 없습니다: {}", uk: "Не вдалося відновити еталон Luna 05: {}", pl: "Nie udało się przywrócić wzorca Luna 05: {}", e)),
    }
}

pub(crate) fn restore_backup() {
    if !ln::enabled() { return; }
    match ln::backup::restore_user_backup() {
        Ok(_) => ln::broadcast(),
        Err(e) => note(tf!("Не удалось вернуть личную копию: {}", "Could not restore personal backup: {}", ar: "تعذّرت استعادة النسخة الشخصية: {}", ja: "個人バックアップを復元できませんでした: {}", pt: "Não foi possível restaurar a cópia pessoal: {}", zh: "无法恢复个人备份：{}", es: "No se pudo restaurar la copia personal: {}", de: "Persönliche Sicherung konnte nicht wiederhergestellt werden: {}", fr: "Impossible de restaurer la sauvegarde personnelle : {}", tr: "Kişisel yedek geri yüklenemedi: {}", tw: "無法還原個人備份：{}", ko: "개인 백업을 복원할 수 없습니다: {}", uk: "Не вдалося повернути особисту копію: {}", pl: "Nie udało się przywrócić kopii osobistej: {}", e)),
    }
}

fn update_section(rows: &mut Vec<Row>, fresh: Vec<Row>) -> bool {
    let Some(i) = rows.iter().position(|r| matches!(r, Row::Header(s) if s == heading())) else { return false };
    let end = rows[i + 1..].iter().position(|r| matches!(r, Row::Header(_))).map_or(rows.len(), |off| i + 1 + off);
    rows.splice(i..end, fresh);
    true
}

/// Refreshes the Luna section inside Personalization in place (keeping gallery expansion intact).
pub(crate) fn sync() -> bool {
    let fresh = rows();
    APP.with_borrow_mut(|a| {
        let head = heading();
        let Some(i) = a.pages.iter().position(|p| p.rows.iter().any(|r| matches!(r, Row::Header(s) if s == head))) else { return false };
        let old_len = a.pages[i].rows.len();
        if !update_section(&mut a.pages[i].rows, fresh) {
            return false;
        }
        let len_changed = a.pages[i].rows.len() != old_len;
        if len_changed {
            a.nav_hover = None;
        }
        if a.home || i != a.page {
            return false;
        }
        stale();
        if len_changed {
            (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_op(rows: &[Row], pred: fn(&Op) -> bool) -> bool {
        rows.iter().any(|r| match r {
            Row::Hint(inner, _) => match inner.as_ref() {
                Row::Cycle(_, _, op) | Row::Switch(_, _, op) => pred(op),
                _ => false,
            },
            Row::Cycle(_, _, op) | Row::Switch(_, _, op) => pred(op),
            _ => false,
        })
    }

    #[test]
    fn status_text_reports_desktop_host_honestly() {
        let active = status_text(true, false);
        let no_host = status_text(false, false);
        let native = status_text(true, true);
        let native_no_host = status_text(false, true);

        assert_ne!(active, no_host);
        assert_ne!(active, native);
        assert_eq!(native, native_no_host, "NativeDesktop overrides an active rs-desktop host");
        assert!(no_host.contains("rs-desktop"));
        assert!(native.contains("NativeDesktop"));
    }

    #[test]
    fn preset_labels_and_selection_alternate() {
        assert_ne!(preset_label(PRESET_LUNA05), preset_label(PRESET_AURORA));
        assert_eq!(preset_label("unknown"), preset_label(PRESET_LUNA05));
        assert_eq!(next_preset_id(PRESET_LUNA05), PRESET_AURORA);
        assert_eq!(next_preset_id(PRESET_AURORA), PRESET_LUNA05);
        assert_eq!(next_preset_id("unknown"), PRESET_AURORA);
        assert_eq!(ln::presets::preset_widgets(PRESET_LUNA05).len(), 11);
        assert_eq!(ln::presets::preset_widgets(PRESET_AURORA).len(), 5);
    }

    #[test]
    fn widgets_summary_counts_visible_and_hidden() {
        let all = ln::presets::preset_widgets(PRESET_LUNA05);
        let s_all = widgets_summary(&all);
        assert!(s_all.contains("11") && s_all.contains('0'), "got: {s_all}");

        let mut mixed = ln::presets::preset_widgets(PRESET_AURORA);
        mixed[0].visible = false;
        mixed[2].visible = false;
        let s_mixed = widgets_summary(&mixed);
        assert!(s_mixed.contains('3') && s_mixed.contains('2'), "got: {s_mixed}");

        let s_empty = widgets_summary(&[]);
        assert!(s_empty.contains('0'), "got: {s_empty}");
    }

    #[test]
    fn build_rows_shows_m3_controls_only_when_enabled() {
        let off = ln::Profile::default();
        let rows_off = build_rows(&off, status_text(true, false), true);
        assert!(has_op(&rows_off, |o| matches!(o, Op::LunaToggle)));
        assert!(!has_op(&rows_off, |o| matches!(o, Op::LunaPreset | Op::LunaEdit | Op::LunaGallery | Op::LunaMediaSource | Op::LunaLyricsSource | Op::LunaTopGap | Op::LunaTrace | Op::LunaRestoreFactory | Op::LunaRestoreBackup)));

        let on = ln::Profile {
            enabled: true,
            profile_id: PRESET_LUNA05.into(),
            widgets: ln::presets::preset_widgets(PRESET_LUNA05),
            prev: Some(ln::PrevSnapshot {
                style: "normal".into(), floating: false, side: "bottom".into(), bar_opacity: 85, corners: "round".into(),
            }),
            ..ln::Profile::default()
        };
        let rows_no_bak = build_rows(&on, status_text(true, false), false);
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaToggle)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaPreset)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaEdit)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaGallery)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaMediaSource)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaLyricsSource)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaTopGap)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaTrace)));
        assert!(has_op(&rows_no_bak, |o| matches!(o, Op::LunaRestoreFactory)));
        assert!(!has_op(&rows_no_bak, |o| matches!(o, Op::LunaRestoreBackup)));
        assert!(rows_no_bak.iter().any(|r| matches!(r, Row::Info(_, v) if v.contains("11") && v.contains('0'))));

        let rows_bak = build_rows(&on, status_text(true, false), true);
        assert!(has_op(&rows_bak, |o| matches!(o, Op::LunaRestoreFactory)));
        assert!(has_op(&rows_bak, |o| matches!(o, Op::LunaRestoreBackup)));
    }

    #[test]
    fn rollback_summary_handles_some_and_none() {
        assert_eq!(rollback_summary(None), None);

        let docked = ln::PrevSnapshot {
            style: "normal".into(),
            floating: false,
            side: "bottom".into(),
            bar_opacity: 85,
            corners: "round".into(),
        };
        let s = rollback_summary(Some(&docked)).unwrap();
        assert!(s.contains("normal"));
        assert!(s.contains("85%"));

        let floating = ln::PrevSnapshot {
            style: "oxid".into(),
            floating: true,
            side: "top".into(),
            bar_opacity: 120,
            corners: "square".into(),
        };
        let f = rollback_summary(Some(&floating)).unwrap();
        assert!(f.contains("oxid"));
        assert!(f.contains("100%"), "opacity should clamp to 100%");
        assert_ne!(s, f);
    }

    #[test]
    fn update_section_handles_variable_row_counts() {
        let mut page = vec![
            Row::Header(heading().into()),
            Row::Info("a".into(), "1".into()),
            Row::Info("b".into(), "2".into()),
            Row::Header("Next".into()),
            Row::Info("keep".into(), "ok".into()),
        ];
        let expanded = vec![
            Row::Header(heading().into()),
            Row::Info("x".into(), "1".into()),
            Row::Info("y".into(), "2".into()),
            Row::Info("z".into(), "3".into()),
            Row::Info("w".into(), "4".into()),
        ];
        assert!(update_section(&mut page, expanded));
        assert_eq!(page.len(), 7);
        assert!(matches!(&page[5], Row::Header(s) if s == "Next"));
        assert!(matches!(&page[6], Row::Info(l, _) if l == "keep"));
    }
}
