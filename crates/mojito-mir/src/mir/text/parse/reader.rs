//! The value-tree reader: tokenizes the textual artifact into nested
//! `Value` records for the decoder.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl<'a> Parser<'a> {
    pub(super) const fn new(source: &'a str) -> Self {
        Self {
            source,
            pos: 0,
            diagnostics: Vec::new(),
            legacy: false,
            minor: crate::mir::text::VERSION_MINOR,
        }
    }

    pub(super) fn header(&mut self) {
        self.space();
        let start = self.pos;
        let magic = self.atom();
        if magic.as_deref() != Some("mojito-mir") {
            self.error(
                (start, self.pos.max(start + 1)),
                "expected `mojito-mir` header",
            );
        }
        self.space();
        let version_start = self.pos;
        let version = self.take_while(|byte| byte.is_ascii_digit() || byte == b'.');
        if let Some(minor) = version
            .strip_prefix("1.")
            .and_then(|minor| minor.parse().ok())
        {
            self.minor = minor;
        }
        match version {
            "1.0" => self.legacy = true,
            "1.1" | "1.2" | "1.3" | "1.4" | "1.5" | "1.6" | "1.7" | "1.8" | "1.9" | "1.10"
            | "1.11" | "1.12" | "1.13" | "1.14" | "1.15" | "1.16" | "1.17" | "1.18" | "1.19"
            | "1.20" | "1.21" | "1.22" | "1.23" | "1.24" | "1.25" | "1.26" | "1.27" | "1.28"
            | "1.29" | "1.30" | "1.31" | "1.32" | "1.33" | "1.34" | "1.35" | "1.36" | "1.37"
            | "1.38" | "1.39" | "1.40" | "1.41" | "1.42" | "1.43" | "1.44" | "1.45" | "1.46"
            | "1.47" | "1.48" | "1.49" | "1.50" | "1.51" | "1.52" | "1.53" | "1.54" | "1.55"
            | "1.56" | "1.57" | "1.58" | "1.59" | "1.60" | "1.61" | "1.62" | "1.63" | "1.64"
            | "1.65" | "1.66" | "1.67" | "1.68" | "1.69" | "1.70" | "1.71" | "1.72" | "1.73"
            | "1.74" | "1.75" | "1.76" | "1.77" | "1.78" | "1.79" | "1.80" | "1.81" | "1.82"
            | "1.83" | "1.84" | "1.85" | "1.86" | "1.87" | "1.88" | "1.89" | "1.90" | "1.91"
            | "1.92" | "1.93" | "1.94" | "1.95" | "1.96" | "1.97" | "1.98" | "1.99" | "1.100"
            | "1.101" | "1.102" | "1.103" | "1.104" | "1.105" | "1.106" | "1.107" | "1.108"
            | "1.109" | "1.110" | "1.111" | "1.112" | "1.113" | "1.114" | "1.115" | "1.116"
            | "1.117" | "1.118" | "1.119" | "1.120" | "1.121" | "1.122" | "1.123" | "1.124"
            | "1.125" | "1.126" | "1.127" | "1.128" | "1.129" | "1.130" | "1.131" | "1.132"
            | "1.133" | "1.134" | "1.135" | "1.136" | "1.137" | "1.138" | "1.139" | "1.140"
            | "1.141" | "1.142" | "1.143" | "1.144" | "1.145" | "1.146" | "1.147" | "1.148"
            | "1.149" | "1.150" | "1.151" | "1.152" | "1.153" | "1.154" | "1.155" | "1.156"
            | "1.157" | "1.158" | "1.159" | "1.160" | "1.161" | "1.162" | "1.163" | "1.164"
            | "1.165" | "1.166" | "1.167" | "1.168" | "1.169" | "1.170" | "1.171" | "1.172"
            | "1.173" | "1.174" | "1.175" | "1.176" | "1.177" | "1.178" | "1.179" | "1.180"
            | "1.181" | "1.182" | "1.183" | "1.184" | "1.185" | "1.186" | "1.187" | "1.188"
            | "1.189" | "1.190" | "1.191" | "1.192" | "1.193" | "1.194" | "1.195" | "1.196"
            | "1.197" | "1.198" | "1.199" | "1.200" | "1.201" | "1.202" | "1.203" | "1.204"
            | "1.205" | "1.206" | "1.207" | "1.208" | "1.209" | "1.210" | "1.211" | "1.212"
            | "1.213" | "1.214" | "1.215" | "1.216" | "1.217" | "1.218" | "1.219" | "1.220"
            | "1.221" | "1.222" | "1.223" | "1.224" | "1.225" | "1.226" | "1.227" | "1.228"
            | "1.229" | "1.230" | "1.231" | "1.232" | "1.233" | "1.234" | "1.235" | "1.236"
            | "1.237" | "1.238" | "1.239" | "1.240" | "1.241" | "1.242" | "1.243" | "1.244"
            | "1.245" | "1.246" | "1.247" | "1.248" | "1.249" | "1.250" | "1.251" | "1.252"
            | "1.253" | "1.254" | "1.255" | "1.256" | "1.257" | "1.258" | "1.259" | "1.260"
            | "1.261" | "1.262" | "1.263" | "1.264" | "1.265" | "1.266" | "1.267" | "1.268"
            | "1.269" | "1.270" | "1.271" | "1.272" | "1.273" | "1.274" | "1.275" | "1.276"
            | "1.277" | "1.278" | "1.279" | "1.280" | "1.281" | "1.282" | "1.283" | "1.284"
            | "1.285" | "1.286" | "1.287" | "1.288" | "1.289" | "1.290" | "1.291" => {}
            value if value.starts_with("1.") => self.error(
                (version_start, self.pos),
                "unsupported MIR 1.x minor version",
            ),
            _ => self.error(
                (version_start, self.pos.max(version_start + 1)),
                "unsupported MIR artifact version",
            ),
        }
    }

    pub(super) fn value(&mut self) -> Option<Value> {
        self.space();
        let start = self.pos;
        match self.peek()? {
            b'[' => {
                self.pos += 1;
                let mut values = Vec::new();
                loop {
                    self.space();
                    if self.eat(b']') {
                        break;
                    }
                    let before = self.pos;
                    if let Some(value) = self.value() {
                        values.push(value);
                    }
                    if self.pos == before {
                        self.pos += 1;
                    }
                    self.space();
                    if self.eat(b']') {
                        break;
                    }
                    if !self.eat(b',') {
                        self.error_here("expected `,` or `]`");
                        self.sync(b']');
                    }
                }
                Some(Value {
                    kind: ValueKind::List(values),
                    span: (start, self.pos),
                })
            }
            b'"' => self.string().map(|value| Value {
                kind: ValueKind::String(value),
                span: (start, self.pos),
            }),
            _ => {
                let tag = self.atom()?;
                self.space();
                if self.eat(b'(') {
                    let value = self.value()?;
                    self.space();
                    if !self.eat(b')') {
                        self.error_here("expected `)`");
                    }
                    Some(Value {
                        kind: ValueKind::Positional(tag, Box::new(value)),
                        span: (start, self.pos),
                    })
                } else if self.eat(b'{') {
                    let mut fields = Vec::new();
                    loop {
                        self.space();
                        if self.eat(b'}') {
                            break;
                        }
                        let name_start = self.pos;
                        let Some(name) = self.atom() else {
                            self.error_here("expected field name");
                            self.sync(b'}');
                            continue;
                        };
                        let name_span = (name_start, self.pos);
                        self.space();
                        if !self.eat(b':') {
                            self.error_here("expected `:` after field name");
                        }
                        if let Some(value) = self.value() {
                            fields.push(Field {
                                name,
                                name_span,
                                value,
                            });
                        }
                        self.space();
                        if self.eat(b'}') {
                            break;
                        }
                        if !self.eat(b',') {
                            self.error_here("expected `,` or `}`");
                            self.sync(b'}');
                        }
                    }
                    Some(Value {
                        kind: ValueKind::Record(tag, fields),
                        span: (start, self.pos),
                    })
                } else {
                    Some(Value {
                        kind: ValueKind::Atom(tag),
                        span: (start, self.pos),
                    })
                }
            }
        }
    }

    pub(super) fn string(&mut self) -> Option<String> {
        let start = self.pos;
        self.pos += 1;
        let mut output = String::new();
        while let Some(character) = self.source[self.pos..].chars().next() {
            self.pos += character.len_utf8();
            match character {
                '"' => return Some(output),
                '\\' => {
                    let escape_start = self.pos - 1;
                    let Some(escape) = self.source[self.pos..].chars().next() else {
                        break;
                    };
                    self.pos += escape.len_utf8();
                    match escape {
                        '"' => output.push('"'),
                        '\\' => output.push('\\'),
                        'n' => output.push('\n'),
                        'r' => output.push('\r'),
                        't' => output.push('\t'),
                        'u' => {
                            if !self.eat(b'{') {
                                self.error(
                                    (escape_start, self.pos),
                                    "expected `{` in Unicode escape",
                                );
                                continue;
                            }
                            let digits_start = self.pos;
                            let digits = self.take_while(|byte| byte.is_ascii_hexdigit());
                            let scalar = u32::from_str_radix(digits, 16)
                                .ok()
                                .and_then(char::from_u32);
                            let closed = self.eat(b'}');
                            if let Some(scalar) = scalar.filter(|_| !digits.is_empty() && closed) {
                                output.push(scalar);
                            } else {
                                self.error(
                                    (escape_start, self.pos),
                                    "invalid Unicode scalar escape",
                                );
                            }
                            if self.pos == digits_start {
                                self.pos = self.pos.max(digits_start + 1);
                            }
                        }
                        _ => self.error((escape_start, self.pos), "unknown string escape"),
                    }
                }
                value if value.is_control() => self.error(
                    (self.pos - value.len_utf8(), self.pos),
                    "unescaped control character in string",
                ),
                value => output.push(value),
            }
        }
        self.error((start, self.pos), "unterminated string");
        None
    }

    pub(super) fn atom(&mut self) -> Option<String> {
        self.space();
        let value =
            self.take_while(|byte| !byte.is_ascii_whitespace() && !b"[]{}():,#".contains(&byte));
        if value.is_empty() {
            None
        } else {
            Some(value.to_owned())
        }
    }

    pub(super) fn space(&mut self) {
        loop {
            while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
                self.pos += 1;
            }
            if self.peek() == Some(b'#') {
                self.pos += 1;
                while self.peek().is_some_and(|byte| byte != b'\n') {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }
    pub(super) fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.pos).copied()
    }
    pub(super) fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    pub(super) fn take_while(&mut self, predicate: impl Fn(u8) -> bool) -> &'a str {
        let start = self.pos;
        while self.peek().is_some_and(&predicate) {
            self.pos += 1;
        }
        &self.source[start..self.pos]
    }
    pub(super) fn error_here(&mut self, message: &str) {
        self.error((self.pos, (self.pos + 1).min(self.source.len())), message);
    }
    pub(super) fn error(&mut self, span: (usize, usize), message: &str) {
        if self.diagnostics.len() < MAX_DIAGNOSTICS {
            self.diagnostics.push(diagnostic(span, message));
        }
    }
    pub(super) fn sync(&mut self, closer: u8) {
        while let Some(byte) = self.peek() {
            if byte == b',' {
                self.pos += 1;
                break;
            }
            if byte == closer {
                break;
            }
            self.pos += 1;
        }
    }
}
