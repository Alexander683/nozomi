//! Just enough JSON to read what `rustc`, `rustdoc` and Cargo say.

#[derive(Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fs) => fs.iter().find(|f| f.0 == key).map(|f| &f.1),
            _ => None,
        }
    }
    /// A field that is there and not `null`.
    pub fn has(&self, key: &str) -> Option<&Json> {
        self.get(key).filter(|x| !matches!(x, Json::Null))
    }
    /// The one field of `{"struct": …}`: its name and its value.
    pub fn only(&self) -> Option<(&str, &Json)> {
        match self {
            Json::Object(fs) => fs.first().map(|f| (f.0.as_str(), &f.1)),
            _ => None,
        }
    }
    pub fn fields(self) -> Vec<(String, Json)> {
        match self {
            Json::Object(fs) => fs,
            _ => vec![],
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let Json::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn number(&self) -> Option<f64> {
        if let Json::Number(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn write(&self, out: &mut String) {
        use std::fmt::Write;
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => _ = write!(out, "{b}"),
            Json::Number(n) => _ = write!(out, "{n}"),
            Json::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' | '\\' => out.extend(['\\', c]),
                        c if c < ' ' => _ = write!(out, "\\u{:04x}", c as u32),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Json::Array(xs) => {
                out.push('[');
                for (i, x) in xs.iter().enumerate() {
                    out.push_str(if i == 0 { "" } else { "," });
                    x.write(out);
                }
                out.push(']');
            }
            Json::Object(fs) => {
                out.push('{');
                for (i, (key, x)) in fs.iter().enumerate() {
                    out.push_str(if i == 0 { "" } else { "," });
                    Json::Str(key.clone()).write(out);
                    out.push(':');
                    x.write(out);
                }
                out.push('}');
            }
        }
    }
    pub fn is_true(&self) -> bool {
        matches!(self, Json::Bool(true))
    }
    pub fn items(&self) -> &[Json] {
        if let Json::Array(xs) = self {
            xs
        } else {
            &[]
        }
    }
}

pub fn parse(text: &str) -> Option<Json> {
    let mut p = Parser { s: text.as_bytes(), i: 0 };
    let v = p.value()?;
    p.space();
    (p.i == p.s.len()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, token: &str) -> Option<()> {
        self.space();
        self.s[self.i..].starts_with(token.as_bytes()).then(|| self.i += token.len())
    }
    fn value(&mut self) -> Option<Json> {
        self.space();
        match self.s.get(self.i)? {
            b'n' => self.eat("null").map(|_| Json::Null),
            b't' => self.eat("true").map(|_| Json::Bool(true)),
            b'f' => self.eat("false").map(|_| Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.eat("[")?;
                let mut items = Vec::new();
                if self.eat("]").is_some() {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    if self.eat(",").is_none() {
                        self.eat("]")?;
                        return Some(Json::Array(items));
                    }
                }
            }
            b'{' => {
                self.eat("{")?;
                let mut fields = Vec::new();
                if self.eat("}").is_some() {
                    return Some(Json::Object(fields));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.eat(":")?;
                    fields.push((key, self.value()?));
                    if self.eat(",").is_none() {
                        self.eat("}")?;
                        return Some(Json::Object(fields));
                    }
                }
            }
            _ => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }
    fn hex(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        self.eat("\"")?;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let c = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut n = self.hex()?;
                            if (0xD800..0xDC00).contains(&n) {
                                self.eat("\\u")?;
                                n = 0x10000 + ((n - 0xD800) << 10) + self.hex()?.checked_sub(0xDC00)?;
                            }
                            char::from_u32(n)?
                        }
                        other => other as char,
                    };
                    out.extend(c.encode_utf8(&mut [0; 4]).bytes());
                }
                c => out.push(c),
            }
        }
    }
}
