//! Desktop profile (Luna M2) controls on Personalization.

use super::*;
use winrust_common::luna as ln;

const PROFILE_ID: &str = "luna05";

fn heading() -> &'static str {
    t!("Профили рабочего стола", "Desktop profiles", ar: "ملفات تعريف سطح المكتب", ja: "デスクトップ プロファイル", pt: "Perfis da área de trabalho", zh: "桌面配置文件", es: "Perfiles de escritorio", de: "Desktop-Profile", fr: "Profils de bureau", tr: "Masaüstü profilleri", tw: "桌面設定檔", ko: "바탕 화면 프로필", uk: "Профілі робочого стола", pl: "Profile pulpitu")
}

fn luna_on() -> Option<bool> {
    Some(ln::enabled())
}

fn clock_on() -> Option<bool> {
    ln::enabled().then(|| ln::load().clock_widget)
}

fn desktop_host_active() -> bool {
    unsafe { !FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()).is_null() }
}

fn native_desktop_enabled() -> bool {
    sys::dword(HKEY_CURRENT_USER, r"Software\rs-shell", "NativeDesktop") == Some(1)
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
    Some(tf!(
        "{}, {}%, {}, {}",
        "{}, {}%, {}, {}",
        ar: "{}، {}%، {}، {}",
        ja: "{}、{}%、{}、{}",
        pt: "{}, {}%, {}, {}",
        zh: "{}，{}%，{}，{}",
        es: "{}, {}%, {}, {}",
        de: "{}, {} %, {}, {}",
        fr: "{}, {} %, {}, {}",
        tr: "{}, %{}, {}, {}",
        tw: "{}，{}%，{}，{}",
        ko: "{}, {}%, {}, {}",
        uk: "{}, {}%, {}, {}",
        pl: "{}, {}%, {}, {}",
        style, opacity, layout, side
    ))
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

fn clock_hint(enabled: bool) -> &'static str {
    if enabled {
        t!("Компактная карточка часов на рабочем столе rs-desktop", "Compact clock card on the rs-desktop host", ar: "بطاقة ساعة مدمجة على سطح المكتب rs-desktop", ja: "rs-desktop 上のコンパクトな時計カード", pt: "Cartão de relógio compacto no rs-desktop", zh: "在 rs-desktop 桌面上显示紧凑时钟卡片", es: "Tarjeta de reloj compacta en rs-desktop", de: "Kompakte Uhrkarte auf rs-desktop", fr: "Carte horloge compacte sur rs-desktop", tr: "rs-desktop üzerinde kompakt saat kartı", tw: "在 rs-desktop 桌面上顯示精簡時鐘卡片", ko: "rs-desktop의 컴팩트 시계 카드", uk: "Компактна картка годинника на rs-desktop", pl: "Kompaktowa karta zegara na pulpicie rs-desktop")
    } else {
        t!("Включите профиль Luna, чтобы настроить карточку часов", "Enable the Luna profile to toggle the clock card", ar: "فعّل ملف Luna للتحكم ببطاقة الساعة", ja: "時計カードを切り替えるには Luna プロファイルを有効にしてください", pt: "Ative o perfil Luna para alternar o cartão de relógio", zh: "请先启用 Luna 配置文件以切换时钟卡片", es: "Activa el perfil Luna para cambiar la tarjeta de reloj", de: "Luna-Profil aktivieren, um die Uhrkarte umzuschalten", fr: "Activez le profil Luna pour régler la carte horloge", tr: "Saat kartını değiştirmek için Luna profilini etkinleştirin", tw: "請先啟用 Luna 設定檔以切換時鐘卡片", ko: "시계 카드를 전환하려면 Luna 프로필을 활성화하세요", uk: "Увімкніть профіль Luna, щоб налаштувати картку годинника", pl: "Włącz profil Luna, aby przełączyć kartę zegara")
    }
}

pub(crate) fn rows() -> Vec<Row> {
    let profile = ln::load();
    let on = profile.enabled;
    let status = status_text(desktop_host_active(), native_desktop_enabled());
    let mut out = vec![
        Row::Header(heading().into()),
        Row::Switch(
            t!("Профиль Luna", "Luna profile", ar: "ملف Luna", ja: "Luna プロファイル", pt: "Perfil Luna", zh: "Luna 配置文件", es: "Perfil Luna", de: "Luna-Profil", fr: "Profil Luna", tr: "Luna profili", tw: "Luna 設定檔", ko: "Luna 프로필", uk: "Профіль Luna", pl: "Profil Luna").into(),
            luna_on,
            Op::LunaToggle,
        ),
        Row::Hint(
            Box::new(Row::Switch(
                t!("Карточка часов на рабочем столе", "Desktop clock card", ar: "بطاقة الساعة على سطح المكتب", ja: "デスクトップ時計カード", pt: "Cartão de relógio na área de trabalho", zh: "桌面时钟卡片", es: "Tarjeta de reloj en el escritorio", de: "Desktop-Uhrkarte", fr: "Carte horloge du bureau", tr: "Masaüstü saat kartı", tw: "桌面時鐘卡片", ko: "바탕 화면 시계 카드", uk: "Картка годинника на робочому столі", pl: "Karta zegara na pulpicie").into(),
                clock_on,
                Op::LunaClock,
            )),
            clock_hint(on).into(),
        ),
        Row::Info(
            t!("Состояние рабочего стола", "Desktop status", ar: "حالة سطح المكتب", ja: "デスクトップの状態", pt: "Status da área de trabalho", zh: "桌面状态", es: "Estado del escritorio", de: "Desktop-Status", fr: "État du bureau", tr: "Masaüstü durumu", tw: "桌面狀態", ko: "바탕 화면 상태", uk: "Стан робочого стола", pl: "Stan pulpitu").into(),
            status.into(),
        ),
    ];
    if on {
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

pub(crate) fn toggle() {
    let res = if ln::enabled() {
        ln::disable_and_restore()
    } else {
        ln::enable_with_snapshot(PROFILE_ID)
    };
    match res {
        Ok(_) => {
            ln::broadcast();
            winrust_common::style::broadcast();
        }
        Err(e) => note(tf!("Не удалось переключить профиль Luna: {}", "Could not toggle Luna profile: {}", ar: "تعذّر تبديل ملف Luna: {}", ja: "Luna プロファイルを切り替えられませんでした: {}", pt: "Não foi possível alternar o perfil Luna: {}", zh: "无法切换 Luna 配置文件：{}", es: "No se pudo cambiar el perfil Luna: {}", de: "Luna-Profil konnte nicht umgeschaltet werden: {}", fr: "Impossible de basculer le profil Luna : {}", tr: "Luna profili değiştirilemedi: {}", tw: "無法切換 Luna 設定檔：{}", ko: "Luna 프로필을 전환할 수 없습니다: {}", uk: "Не вдалося перемкнути профіль Luna: {}", pl: "Nie udało się przełączyć profilu Luna: {}", e)),
    }
}

pub(crate) fn toggle_clock() {
    if !ln::enabled() {
        return;
    }
    let next = !ln::load().clock_widget;
    match ln::set_clock_widget(next) {
        Ok(_) => ln::broadcast(),
        Err(e) => note(tf!("Не удалось сохранить настройку часов Luna: {}", "Could not save Luna clock setting: {}", ar: "تعذّر حفظ إعداد ساعة Luna: {}", ja: "Luna 時計設定を保存できませんでした: {}", pt: "Não foi possível salvar a configuração do relógio Luna: {}", zh: "无法保存 Luna 时钟设置：{}", es: "No se pudo guardar el ajuste del reloj Luna: {}", de: "Luna-Uhreinstellung konnte nicht gespeichert werden: {}", fr: "Impossible d’enregistrer le réglage de l’horloge Luna : {}", tr: "Luna saat ayarı kaydedilemedi: {}", tw: "無法儲存 Luna 時鐘設定：{}", ko: "Luna 시계 설정을 저장할 수 없습니다: {}", uk: "Не вдалося зберегти налаштування годинника Luna: {}", pl: "Nie udało się zapisać ustawienia zegara Luna: {}", e)),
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
        if len_changed {
            (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
