//! Deterministic UTF-8 text transformation tools (zero external crates).
use super::text_tools_json::{decode_base64, encode_base64, format_json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStats {
    pub chars: usize,
    pub no_spaces: usize,
    pub words: usize,
    pub lines: usize,
}

const EN_LAYOUT: &str = "`~@#$^&qwertyuiop[]{}asdfghjkl;':\"zxcvbnm,./<>?";
const RU_LAYOUT: &str = "ёЁ\"№;:?йцукенгшщзхъХЪфывапролджэЖЭячсмитьбю.БЮ,";

fn is_cyrillic(c: char) -> bool {
    matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё')
}

fn map_layout_char(c: char, ru_to_en: bool) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    let was_upper = c.is_uppercase() && c != lower;
    if ru_to_en {
        if let Some(pos) = RU_LAYOUT.chars().position(|rc| rc == c) {
            return EN_LAYOUT.chars().nth(pos).unwrap_or(c);
        }
        if let Some(pos) = RU_LAYOUT.chars().position(|rc| rc == lower) {
            let mapped = EN_LAYOUT.chars().nth(pos).unwrap_or(c);
            return if was_upper { mapped.to_uppercase().next().unwrap_or(mapped) } else { mapped };
        }
    } else {
        if let Some(pos) = EN_LAYOUT.chars().position(|ec| ec == c) {
            return RU_LAYOUT.chars().nth(pos).unwrap_or(c);
        }
        if let Some(pos) = EN_LAYOUT.chars().position(|ec| ec == lower) {
            let mapped = RU_LAYOUT.chars().nth(pos).unwrap_or(c);
            return if was_upper { mapped.to_uppercase().next().unwrap_or(mapped) } else { mapped };
        }
    }
    c
}

/// Switches QWERTY <-> ЙЦУКЕН keyboard layout automatically based on dominant script.
pub fn fix_layout(s: &str) -> String {
    let cyr = s.chars().filter(|&c| is_cyrillic(c)).count();
    let lat = s.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let ru_to_en = cyr > lat;
    s.chars().map(|c| map_layout_char(c, ru_to_en)).collect()
}

pub fn to_upper(s: &str) -> String { s.to_uppercase() }
pub fn to_lower(s: &str) -> String { s.to_lowercase() }

pub fn to_title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut new_word = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if new_word {
                for u in ch.to_uppercase() { out.push(u); }
                new_word = false;
            } else {
                for l in ch.to_lowercase() { out.push(l); }
            }
        } else {
            out.push(ch);
            new_word = true;
        }
    }
    out
}

pub fn to_sentence_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap = true;
    for ch in s.chars() {
        if cap && ch.is_alphabetic() {
            for u in ch.to_uppercase() { out.push(u); }
            cap = false;
        } else {
            for l in ch.to_lowercase() { out.push(l); }
            if matches!(ch, '.' | '!' | '?' | '\n') { cap = true; }
        }
    }
    out
}

fn ru_char_to_lat(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' => "e", 'ё' => "yo",
        'ж' => "zh", 'з' => "z", 'и' => "i", 'й' => "y", 'к' => "k", 'л' => "l", 'м' => "m",
        'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s", 'т' => "t", 'у' => "u",
        'ф' => "f", 'х' => "kh", 'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "shch",
        'ъ' => "", 'ы' => "y", 'ь' => "", 'э' => "e", 'ю' => "yu", 'я' => "ya",
        _ => return None,
    })
}

fn translit_ru_to_lat(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for ch in s.chars() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        if let Some(rep) = ru_char_to_lat(lower) {
            if ch.is_uppercase() && !rep.is_empty() {
                let mut rc = rep.chars();
                if let Some(first) = rc.next() {
                    for u in first.to_uppercase() { out.push(u); }
                    out.push_str(rc.as_str());
                }
            } else {
                out.push_str(rep);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

const LAT_TO_RU: &[(&str, &str)] = &[
    ("shch", "щ"), ("sch", "щ"), ("zh", "ж"), ("kh", "х"), ("ts", "ц"), ("ch", "ч"),
    ("sh", "ш"), ("yo", "ё"), ("yu", "ю"), ("ya", "я"), ("ye", "е"),
    ("a", "а"), ("b", "б"), ("v", "в"), ("g", "г"), ("d", "д"), ("e", "е"),
    ("z", "з"), ("i", "и"), ("j", "й"), ("y", "ы"), ("k", "к"), ("l", "л"),
    ("m", "м"), ("n", "н"), ("o", "о"), ("p", "п"), ("r", "р"), ("s", "с"),
    ("t", "т"), ("u", "у"), ("f", "ф"), ("h", "х"), ("c", "ц"), ("w", "в"),
    ("x", "кс"), ("q", "к"),
];

fn translit_lat_to_ru(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        let matched = LAT_TO_RU.iter().find_map(|&(pat, rep)| {
            let plen = pat.chars().count();
            if i + plen > chars.len() { return None; }
            let ok = chars[i..i + plen].iter().zip(pat.chars()).all(|(c, p)| c.to_ascii_lowercase() == p);
            if ok { Some((plen, rep)) } else { None }
        });
        if let Some((plen, rep)) = matched {
            if chars[i].is_uppercase() {
                let mut rc = rep.chars();
                if let Some(first) = rc.next() {
                    for u in first.to_uppercase() { out.push(u); }
                    out.push_str(rc.as_str());
                }
            } else {
                out.push_str(rep);
            }
            i += plen;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Transliterates RU->Latin if Cyrillic is dominant, otherwise Latin->RU.
pub fn translit(s: &str) -> String {
    let cyr = s.chars().filter(|&c| is_cyrillic(c)).count();
    let lat = s.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if cyr > 0 && cyr >= lat { translit_ru_to_lat(s) } else { translit_lat_to_ru(s) }
}

pub fn join_lines(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn drop_extra_spaces(s: &str) -> String {
    s.lines().map(|line| {
        let mut out = String::with_capacity(line.len());
        let mut prev_ws = true;
        for ch in line.chars() {
            if ch.is_whitespace() {
                if !prev_ws { out.push(' '); prev_ws = true; }
            } else {
                out.push(ch);
                prev_ws = false;
            }
        }
        out.trim_end().to_string()
    }).collect::<Vec<_>>().join("\n")
}

pub fn json_pretty(s: &str) -> Result<String, String> { format_json(s, true) }
pub fn json_minify(s: &str) -> Result<String, String> { format_json(s, false) }
pub fn to_base64(s: &str) -> String { encode_base64(s.as_bytes()) }
pub fn from_base64(s: &str) -> Result<String, String> { decode_base64(s) }

pub fn text_stats(s: &str) -> TextStats {
    TextStats {
        chars: s.chars().count(),
        no_spaces: s.chars().filter(|c| !c.is_whitespace()).count(),
        words: s.split_whitespace().count(),
        lines: if s.is_empty() { 0 } else { s.lines().count() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_case_translit_and_whitespace_tools() {
        assert_eq!(fix_layout("ghbdtn"), "привет");
        assert_eq!(fix_layout("руддщ"), "hello");
        assert_eq!(fix_layout("Ghbdtn"), "Привет");
        assert_eq!(to_upper("привет hi"), "ПРИВЕТ HI");
        assert_eq!(to_lower("ПРИВЕТ HI"), "привет hi");
        assert_eq!(to_title_case("hello WORLD. привет МИР"), "Hello World. Привет Мир");
        assert_eq!(to_sentence_case("HELLO world! how ARE you?"), "Hello world! How are you?");
        assert_eq!(translit("Привет мир"), "Privet mir");
        assert_eq!(translit("Privet mir"), "Привет мир");
        assert_eq!(join_lines("  one\n\n  two \r\n three "), "one two three");
        assert_eq!(drop_extra_spaces("  a   b\tc  \n  d   e "), "a b c\nd e");
        assert_eq!(
            text_stats("hi мир\nnext"),
            TextStats { chars: 11, no_spaces: 9, words: 3, lines: 2 }
        );
        assert_eq!(text_stats(""), TextStats { chars: 0, no_spaces: 0, words: 0, lines: 0 });
    }

    #[test]
    fn json_and_base64_round_trip_and_errors() {
        let min = json_minify("{\n  \"a\": [1, true, null, \"hi\\n\\u0410\"],\n  \"b\": {}\n}").unwrap();
        assert_eq!(min, "{\"a\":[1,true,null,\"hi\\nА\"],\"b\":{}}");
        let pretty = json_pretty(&min).unwrap();
        assert!(pretty.contains("  \"a\": [\n    1,"));
        assert!(json_pretty("{bad}").is_err());
        assert!(json_minify("[1,]").is_err());
        assert!(json_minify("1 2").is_err());

        let enc = to_base64("Привет, Luna!");
        assert_eq!(from_base64(&enc).unwrap(), "Привет, Luna!");
        assert_eq!(from_base64("aGVs\nbG8=").unwrap(), "hello");
        assert!(from_base64("abc").is_err());
        assert!(from_base64("a=b=").is_err());
    }
}
