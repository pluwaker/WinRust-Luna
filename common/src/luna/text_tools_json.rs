//! Strict zero-crate JSON parser/formatter and RFC 4648 Base64 codec for `text_tools`.

enum JVal {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> { self.bytes.get(self.pos).copied() }

    fn parse_value(&mut self) -> Result<JVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JVal::Str),
            Some(b't') => self.expect(b"true").map(|_| JVal::Bool(true)),
            Some(b'f') => self.expect(b"false").map(|_| JVal::Bool(false)),
            Some(b'n') => self.expect(b"null").map(|_| JVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_num().map(JVal::Num),
            Some(b) => Err(format!("unexpected byte '{}' at {}", b as char, self.pos)),
            None => Err("unexpected end of JSON".into()),
        }
    }

    fn expect(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal at {}", self.pos))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() { return Err("truncated \\u escape".into()); }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).map_err(|_| "bad \\u escape")?;
        self.pos += 4;
        u16::from_str_radix(s, 16).map_err(|_| format!("invalid hex escape: {s}"))
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let Some(esc) = self.peek() else { return Err("unterminated escape".into()); };
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hi = self.parse_hex4()?;
                        let ch = if (0xD800..=0xDBFF).contains(&hi) {
                            if !self.bytes[self.pos..].starts_with(b"\\u") { return Err("missing low surrogate".into()); }
                            self.pos += 2;
                            let lo = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&lo) { return Err("invalid low surrogate".into()); }
                            let cp = 0x10000 + (((hi as u32 - 0xD800) << 10) | (lo as u32 - 0xDC00));
                            char::from_u32(cp).ok_or("invalid unicode scalar")?
                        } else {
                            char::from_u32(hi as u32).ok_or("invalid unicode scalar")?
                        };
                        out.push(ch);
                    }
                    _ => return Err(format!("invalid escape \\{}", esc as char)),
                }
            } else if b < 0x20 {
                return Err("control char in JSON string".into());
            } else {
                let slice = std::str::from_utf8(&self.bytes[self.pos..]).map_err(|_| "invalid UTF-8")?;
                let ch = slice.chars().next().ok_or("unexpected EOF")?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string".into())
    }

    fn parse_num(&mut self) -> Result<String, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') { self.pos += 1; }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) { self.pos += 1; }
            }
            _ => return Err(format!("invalid number at {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) { self.pos += 1; }
            if self.pos == frac_start { return Err("empty fraction".into()); }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) { self.pos += 1; }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) { self.pos += 1; }
            if self.pos == exp_start { return Err("empty exponent".into()); }
        }
        Ok(std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("").to_string())
    }

    fn parse_arr(&mut self) -> Result<JVal, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') { self.pos += 1; return Ok(JVal::Arr(items)); }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => { self.pos += 1; return Ok(JVal::Arr(items)); }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JVal, String> {
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') { self.pos += 1; return Ok(JVal::Obj(entries)); }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') { return Err(format!("expected string key at {}", self.pos)); }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') { return Err(format!("expected ':' at {}", self.pos)); }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => { self.pos += 1; return Ok(JVal::Obj(entries)); }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn fmt_val(out: &mut String, v: &JVal, pretty: bool, depth: usize) {
    match v {
        JVal::Null => out.push_str("null"),
        JVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JVal::Num(n) => out.push_str(n),
        JVal::Str(s) => push_json_str(out, s),
        JVal::Arr(items) if items.is_empty() => out.push_str("[]"),
        JVal::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 { out.push(','); }
                if pretty {
                    out.push('\n');
                    for _ in 0..(depth + 1) * 2 { out.push(' '); }
                }
                fmt_val(out, item, pretty, depth + 1);
            }
            if pretty {
                out.push('\n');
                for _ in 0..depth * 2 { out.push(' '); }
            }
            out.push(']');
        }
        JVal::Obj(entries) if entries.is_empty() => out.push_str("{}"),
        JVal::Obj(entries) => {
            out.push('{');
            for (i, (k, val)) in entries.iter().enumerate() {
                if i > 0 { out.push(','); }
                if pretty {
                    out.push('\n');
                    for _ in 0..(depth + 1) * 2 { out.push(' '); }
                }
                push_json_str(out, k);
                out.push_str(if pretty { ": " } else { ":" });
                fmt_val(out, val, pretty, depth + 1);
            }
            if pretty {
                out.push('\n');
                for _ in 0..depth * 2 { out.push(' '); }
            }
            out.push('}');
        }
    }
}

pub(super) fn format_json(s: &str, pretty: bool) -> Result<String, String> {
    let mut p = Parser { bytes: s.as_bytes(), pos: 0 };
    let val = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("trailing bytes at {}", p.pos));
    }
    let mut out = String::with_capacity(s.len());
    fmt_val(&mut out, &val, pretty, 0);
    Ok(out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(super) fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(super) fn decode_base64(s: &str) -> Result<String, String> {
    let raw: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if raw.len() % 4 != 0 { return Err("invalid base64 length".into()); }
    let mut out = Vec::with_capacity(raw.len() / 4 * 3);
    for (ci, chunk) in raw.chunks_exact(4).enumerate() {
        let last = ci + 1 == raw.len() / 4;
        let v0 = b64_val(chunk[0]).ok_or("invalid base64 char")?;
        let v1 = b64_val(chunk[1]).ok_or("invalid base64 char")?;
        let p2 = chunk[2] == b'=';
        let p3 = chunk[3] == b'=';
        if (p2 || p3) && !last { return Err("misplaced base64 padding".into()); }
        if p2 && !p3 { return Err("invalid base64 padding".into()); }
        let v2 = if p2 { 0 } else { b64_val(chunk[2]).ok_or("invalid base64 char")? };
        let v3 = if p3 { 0 } else { b64_val(chunk[3]).ok_or("invalid base64 char")? };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xFF) as u8);
        if !p2 { out.push(((n >> 8) & 0xFF) as u8); }
        if !p3 { out.push((n & 0xFF) as u8); }
    }
    String::from_utf8(out).map_err(|e| format!("invalid UTF-8: {e}"))
}
