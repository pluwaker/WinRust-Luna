//! Minimal zero-dependency JSON parser for Open-Meteo geocoding and forecast payloads.
use std::collections::BTreeMap;

const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub(super) fn get(&self, key: &str) -> Option<&Json> {
        match self { Json::Obj(map) => map.get(key), _ => None }
    }
    pub(super) fn as_str(&self) -> Option<&str> {
        match self { Json::Str(s) => Some(s.as_str()), _ => None }
    }
    pub(super) fn as_f64(&self) -> Option<f64> {
        match self { Json::Num(n) if n.is_finite() => Some(*n), _ => None }
    }
    pub(super) fn as_arr(&self) -> Option<&[Json]> {
        match self { Json::Arr(a) => Some(a.as_slice()), _ => None }
    }
}

pub(super) fn parse(input: &str) -> Option<Json> {
    let mut p = Parser { src: input.as_bytes(), pos: 0 };
    let val = p.value(0)?;
    p.skip_ws();
    (p.pos == p.src.len()).then_some(val)
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.src.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') { self.pos += 1; } else { break; }
        }
    }

    fn peek(&self) -> Option<u8> { self.src.get(self.pos).copied() }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) { self.pos += 1; true } else { false }
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_DEPTH { return None; }
        self.skip_ws();
        match self.peek()? {
            b'{' => self.object(depth + 1),
            b'[' => self.array(depth + 1),
            b'"' => self.string().map(Json::Str),
            b't' => self.literal(b"true", Json::Bool(true)),
            b'f' => self.literal(b"false", Json::Bool(false)),
            b'n' => self.literal(b"null", Json::Null),
            b'-' | b'0'..=b'9' => self.number().map(Json::Num),
            _ => None,
        }
    }

    fn literal(&mut self, lit: &[u8], out: Json) -> Option<Json> {
        if self.src.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(out)
        } else {
            None
        }
    }

    fn hex4(&mut self) -> Option<u16> {
        let slice = self.src.get(self.pos..self.pos + 4)?;
        let s = std::str::from_utf8(slice).ok()?;
        let val = u16::from_str_radix(s, 16).ok()?;
        self.pos += 4;
        Some(val)
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') { return None; }
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while let Some(&b) = self.src.get(self.pos) {
            if b == b'"' {
                out.push_str(std::str::from_utf8(&self.src[chunk_start..self.pos]).ok()?);
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                out.push_str(std::str::from_utf8(&self.src[chunk_start..self.pos]).ok()?);
                self.pos += 1;
                let esc = *self.src.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) && self.src.get(self.pos..self.pos + 2) == Some(b"\\u") {
                            self.pos += 2;
                            let low = self.hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) { return None; }
                            let cp = 0x1_0000 + (((code - 0xD800) as u32) << 10) + (low - 0xDC00) as u32;
                            out.push(char::from_u32(cp)?);
                        } else {
                            out.push(char::from_u32(code as u32)?);
                        }
                    }
                    _ => return None,
                }
                chunk_start = self.pos;
            } else if b < 0x20 {
                return None;
            } else {
                self.pos += 1;
            }
        }
        None
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.peek() == Some(b'-') { self.pos += 1; }
        let digits_start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) { self.pos += 1; }
        if self.pos == digits_start { return None; }
        if self.eat(b'.') {
            let frac = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) { self.pos += 1; }
            if self.pos == frac { return None; }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) { self.pos += 1; }
            let exp = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) { self.pos += 1; }
            if self.pos == exp { return None; }
        }
        std::str::from_utf8(&self.src[start..self.pos]).ok()?.parse::<f64>().ok().filter(|n| n.is_finite())
    }

    fn array(&mut self, depth: usize) -> Option<Json> {
        self.eat(b'[');
        let mut out = Vec::new();
        self.skip_ws();
        if self.eat(b']') { return Some(Json::Arr(out)); }
        loop {
            out.push(self.value(depth)?);
            self.skip_ws();
            if self.eat(b']') { return Some(Json::Arr(out)); }
            if !self.eat(b',') { return None; }
        }
    }

    fn object(&mut self, depth: usize) -> Option<Json> {
        self.eat(b'{');
        let mut out = BTreeMap::new();
        self.skip_ws();
        if self.eat(b'}') { return Some(Json::Obj(out)); }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            if !self.eat(b':') { return None; }
            let val = self.value(depth)?;
            out.insert(key, val);
            self.skip_ws();
            if self.eat(b'}') { return Some(Json::Obj(out)); }
            if !self.eat(b',') { return None; }
        }
    }
}
