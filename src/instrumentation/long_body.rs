//! Finds the values of filtered names in a body too long to keep: it is read
//! as it passes, and only those values are held.

use serde_json::Value;

use super::{filter, scrub};

/// `serde_json` refuses what is nested deeper.
const DEPTH: usize = 128;
/// A name longer than this is not looked at.
const NAME: usize = 64 * 1024;

/// What a scanner found, up to a limit.
struct Found {
    values: Vec<String>,
    room: usize,
}

impl Found {
    fn add(&mut self, value: String) {
        if let Some(room) = self.room.checked_sub(value.len().max(1)) {
            self.room = room;
            self.values.push(value);
        }
    }

    fn add_json(&mut self, token: &[u8]) {
        if let Ok(value) = serde_json::from_slice::<Value>(token) {
            let mut values = Vec::new();
            scrub::collect(&value, true, &mut values);
            values.into_iter().for_each(|value| self.add(value));
        }
    }
}

/// A JSON body, or several one after the other.
pub(super) struct Json {
    found: Found,
    /// The objects (`true`) and arrays (`false`) that are open.
    open: Vec<bool>,
    /// How many were open at the filtered name whose value is being read.
    hidden: Option<usize>,
    /// The next string is a name.
    name: bool,
    at: At,
    /// The string or number being read, if it is a name or hidden.
    token: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Between,
    String {
        escaped: bool,
    },
    /// A number, `true`, `false` or `null`.
    Bare,
    /// Nested too deep: nothing after it is read.
    Refused,
}

impl Json {
    /// Holds up to `room` bytes of values.
    pub(super) fn new(room: usize) -> Self {
        Self {
            found: Found {
                values: Vec::new(),
                room,
            },
            open: Vec::new(),
            hidden: None,
            name: false,
            at: At::Between,
            token: Vec::new(),
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while let Some(&byte) = rest.first() {
            match self.at {
                At::Refused => return,
                At::Between => {
                    self.between(byte);
                    rest = &rest[1..];
                }
                At::String { escaped: true } => {
                    self.take(&rest[..1]);
                    self.at = At::String { escaped: false };
                    rest = &rest[1..];
                }
                At::String { escaped: false } => {
                    let end = rest.iter().position(|b| matches!(b, b'"' | b'\\'));
                    let Some(end) = end else {
                        return self.take(rest);
                    };
                    self.take(&rest[..=end]);
                    if rest[end] == b'"' {
                        self.end_string();
                    } else {
                        self.at = At::String { escaped: true };
                    }
                    rest = &rest[end + 1..];
                }
                At::Bare => {
                    let end = rest.iter().position(|b| {
                        matches!(b, b',' | b']' | b'}' | b':' | b'"') || b.is_ascii_whitespace()
                    });
                    let Some(end) = end else {
                        return self.take(rest);
                    };
                    self.take(&rest[..end]);
                    if self.hidden.is_some() {
                        self.found.add_json(&self.token);
                    }
                    self.end_value();
                    rest = &rest[end..];
                }
            }
        }
    }

    fn between(&mut self, byte: u8) {
        match byte {
            b'{' | b'[' => {
                self.open.push(byte == b'{');
                self.name = byte == b'{';
                if self.open.len() > DEPTH {
                    self.at = At::Refused;
                }
            }
            b'}' | b']' => {
                self.open.pop();
                self.name = false;
                self.end_value();
            }
            b',' => self.name = self.open.last() == Some(&true),
            b':' => self.name = false,
            _ if byte.is_ascii_whitespace() => {}
            _ => {
                self.at = if byte == b'"' {
                    At::String { escaped: false }
                } else {
                    At::Bare
                };
                self.token.clear();
                self.take(&[byte]);
            }
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let room = if self.hidden.is_some() {
            self.found.room.saturating_add(2)
        } else if self.name {
            NAME
        } else {
            return;
        };
        if self.token.len() + bytes.len() <= room {
            self.token.extend_from_slice(bytes);
        }
    }

    fn end_string(&mut self) {
        if !self.name {
            if self.hidden.is_some() {
                self.found.add_json(&self.token);
            }
            return self.end_value();
        }
        self.at = At::Between;
        if self.hidden.is_none()
            && serde_json::from_slice::<String>(&self.token)
                .is_ok_and(|name| filter::is_filtered(&name))
        {
            self.hidden = Some(self.open.len());
        }
    }

    fn end_value(&mut self) {
        self.at = At::Between;
        if self.hidden.is_some_and(|open| self.open.len() <= open) {
            self.hidden = None;
        }
    }

    /// The values so far, also a number the body ends with.
    pub(super) fn values(&self, found: &mut Vec<String>) {
        found.extend(self.found.values.iter().cloned());
        if self.at == At::Bare
            && self.hidden.is_some()
            && let Ok(value) = serde_json::from_slice(&self.token)
        {
            scrub::collect(&value, true, found);
        }
    }
}

/// A form body.
pub(super) struct Form {
    found: Found,
    /// The value of a filtered name is being read (`Some(true)`), another
    /// value, or a name.
    keep: Option<bool>,
    token: Vec<u8>,
}

impl Form {
    /// Holds up to `room` bytes of values.
    pub(super) fn new(room: usize) -> Self {
        Self {
            found: Found {
                values: Vec::new(),
                room,
            },
            keep: None,
            token: Vec::new(),
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while !rest.is_empty() {
            let name = self.keep.is_none();
            let end = rest
                .iter()
                .position(|b| *b == b'&' || (name && *b == b'='))
                .unwrap_or(rest.len());
            let room = match self.keep {
                None => NAME,
                Some(true) => self.found.room,
                Some(false) => 0,
            };
            if self.token.len() + end <= room {
                self.token.extend_from_slice(&rest[..end]);
            }
            let Some(&byte) = rest.get(end) else { return };
            if byte == b'=' {
                self.keep = Some(filter::is_filtered(&decoded(&self.token)));
            } else {
                if self.keep == Some(true) {
                    self.found.add(decoded(&self.token));
                }
                self.keep = None;
            }
            self.token.clear();
            rest = &rest[end + 1..];
        }
    }

    /// The values so far, the one the body ends with too.
    pub(super) fn values(&self, found: &mut Vec<String>) {
        found.extend(self.found.values.iter().cloned());
        if self.keep == Some(true) {
            found.push(decoded(&self.token));
        }
    }
}

/// A name or value of a form as it was typed.
fn decoded(encoded: &[u8]) -> String {
    url::form_urlencoded::parse(&[b"=", encoded].concat())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: usize = 1024;

    fn json(body: &str, size: usize) -> Vec<String> {
        let mut json = Json::new(ROOM);
        body.as_bytes()
            .chunks(size)
            .for_each(|chunk| json.feed(chunk));
        let mut found = Vec::new();
        json.values(&mut found);
        found
    }

    /// The scanner finds what a parser does, however the body is cut.
    #[test]
    fn json_is_read_as_it_passes() {
        for body in [
            r#"{"password":"hunter2","title":"x","password":1}"#,
            r#"{"user":{"token":"a-1"},"user":2,"title":[1,"b"]}"#,
            r#"{ "pass\u0077ord" : "a\"b\\" , "x" : "\"password\":\"no\"" }"#,
            r#"{"password":[-7,1.5,true,null,{"a":"b","c":{}},[]],"title":"x"}"#,
            r#"[{"title":"x","count":3},{"token":"caf\u00e9 é"}, 5]"#,
            r#"{"password":{},"title":"x","token":[],"a":1}"#,
            r#"{"password":"hunter2","title":"#,
            r#"{"password":918273"#,
            r#"{"password":"   "}"#,
            "{\"token\":1}\n{\"token\":2}\n",
            "\"password\"",
            "no json",
        ] {
            let mut expected = Vec::new();
            super::super::secrets::json(body.as_bytes(), &mut expected);
            for size in [1, 2, 7, body.len()] {
                assert_eq!(json(body, size), expected, "{body} in chunks of {size}");
            }
        }
    }

    #[test]
    fn a_form_is_read_as_it_passes() {
        let body = "title=password&pass%77ord=a%26b+c&x=password=1&token=&user[otp]=12%33";
        for size in [1, 2, 7, body.len()] {
            let mut form = Form::new(ROOM);
            body.as_bytes()
                .chunks(size)
                .for_each(|chunk| form.feed(chunk));
            let mut found = Vec::new();
            form.values(&mut found);
            assert_eq!(found, ["a&b c", "", "123"], "chunks of {size}");
        }
    }

    #[test]
    fn little_is_held_of_a_long_body() {
        let long = "x".repeat(ROOM * 100);
        let mut scan = Json::new(ROOM);
        scan.feed(format!(r#"{{"title":"{long}","password":["#).as_bytes());
        for _ in 0..ROOM {
            scan.feed(br#""hunter2-leak","#);
        }
        scan.feed(format!(r#""{long}"],"#).as_bytes());
        assert!(scan.found.values.iter().map(String::len).sum::<usize>() <= ROOM);
        assert!(scan.token.capacity() <= 4 * ROOM);

        let mut form = Form::new(ROOM);
        form.feed(format!("title={long}&password={long}&token=t-1").as_bytes());
        assert!(form.token.capacity() <= 4 * ROOM);
        let mut found = Vec::new();
        form.values(&mut found);
        assert_eq!(found, ["", "t-1"]);

        let mut deep = Json::new(ROOM);
        deep.feed("[".repeat(ROOM * 100).as_bytes());
        assert!(deep.open.len() <= DEPTH + 1);
    }
}
