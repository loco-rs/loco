//! Finds the values of filtered names in a body too long to keep: it is read
//! as it passes, and only those values are held.

use serde_json::Value;

use super::{filter, scrub};

/// `serde_json` refuses what is nested deeper.
const DEPTH: usize = 128;
/// A name longer than this is not kept.
const NAME: usize = 64 * 1024;

/// What a scanner found, up to a limit.
struct Found {
    values: Vec<String>,
    room: usize,
    /// There may be a value that is not in `values`. Nothing more is read then:
    /// no text about the request is shown as it is (see [`scrub`]).
    missed: bool,
}

impl Found {
    fn add(&mut self, value: String) {
        if let Some(room) = self.room.checked_sub(value.len().max(1)) {
            self.room = room;
            self.values.push(value);
        } else {
            self.missed = true;
        }
    }

    fn add_json(&mut self, token: &[u8]) {
        if let Ok(value) = serde_json::from_slice::<Value>(token) {
            let mut values = Vec::new();
            scrub::collect(&value, true, &mut values);
            values.into_iter().for_each(|value| self.add(value));
        } else {
            self.missed = true;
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
}

impl Json {
    /// Holds up to `room` bytes of values.
    pub(super) fn new(room: usize) -> Self {
        Self {
            found: Found {
                values: Vec::new(),
                room,
                missed: false,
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
        while !self.found.missed
            && let Some(&byte) = rest.first()
        {
            match self.at {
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
                    self.end_bare();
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
                    self.found.missed = true;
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
        } else {
            self.found.missed = true;
        }
    }

    fn end_bare(&mut self) {
        if self.hidden.is_some() {
            self.found.add_json(&self.token);
        } else if self.name {
            // A name without its quotes: no JSON, but told all the same.
            self.at = At::Between;
            let filtered = filter::is_filtered(&String::from_utf8_lossy(&self.token));
            return self.end_name(filtered);
        }
        self.end_value();
    }

    fn end_string(&mut self) {
        if !self.name {
            if self.hidden.is_some() {
                self.found.add_json(&self.token);
            }
            return self.end_value();
        }
        self.at = At::Between;
        match serde_json::from_slice::<String>(&self.token) {
            Ok(name) => self.end_name(filter::is_filtered(&name)),
            Err(_) => self.found.missed = true,
        }
    }

    fn end_name(&mut self, filtered: bool) {
        if filtered && self.hidden.is_none() {
            self.hidden = Some(self.open.len());
        }
    }

    fn end_value(&mut self) {
        self.at = At::Between;
        if self.hidden.is_some_and(|open| self.open.len() <= open) {
            self.hidden = None;
        }
    }

    /// The values so far, also a number the body ends with. Says whether that
    /// is all of them.
    pub(super) fn values(&self, found: &mut Vec<String>) -> bool {
        found.extend(self.found.values.iter().cloned());
        if self.found.missed {
            return false;
        }
        if self.hidden.is_none() || self.at == At::Between {
            return true;
        }
        match serde_json::from_slice(&self.token) {
            Ok(value) => {
                scrub::collect(&value, true, found);
                true
            }
            Err(_) => false,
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
                missed: false,
            },
            keep: None,
            token: Vec::new(),
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while !rest.is_empty() && !self.found.missed {
            let name = self.keep.is_none();
            let end = rest
                .iter()
                .position(|b| *b == b'&' || (name && *b == b'='))
                .unwrap_or(rest.len());
            let room = match self.keep {
                None => NAME,
                Some(true) => self.found.room,
                Some(false) => usize::MAX,
            };
            if self.token.len() + end > room {
                self.found.missed = true;
                return;
            }
            if self.keep != Some(false) {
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

    /// The values so far, the one the body ends with too. Says whether that is
    /// all of them.
    pub(super) fn values(&self, found: &mut Vec<String>) -> bool {
        found.extend(self.found.values.iter().cloned());
        if self.keep == Some(true) {
            found.push(decoded(&self.token));
        }
        !self.found.missed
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
        assert!(found.iter().map(String::len).sum::<usize>() <= ROOM);

        let mut deep = Json::new(ROOM);
        deep.feed("[".repeat(ROOM * 100).as_bytes());
        assert!(deep.open.len() <= DEPTH + 1);
    }

    /// What is too long to keep is told, and no piece of it is taken for the
    /// value, wherever the chunks end.
    #[test]
    fn what_is_not_kept_is_told() {
        let text = |len: usize| "x".repeat(len);
        let sizes = [1, 3, ROOM - 1, ROOM, ROOM + 1, usize::MAX];
        for (body, all) in [
            (format!(r#"{{"password":"{}"}}"#, text(ROOM)), true),
            (format!(r#"{{"password":"{}"}}"#, text(ROOM + 1)), false),
            (format!(r#"{{"password":"{}"}}"#, text(ROOM * 9)), false),
            (
                format!(r#"{{"password":["{}","ab"]}}"#, text(ROOM - 1)),
                false,
            ),
            (format!(r#"{{"title":"{}","otp":1}}"#, text(ROOM * 9)), true),
            (format!(r#"{{"{}":1,"otp":1}}"#, text(NAME - 2)), true),
            (format!(r#"{{"password{}":1}}"#, text(NAME)), false),
            (format!(r#"{}{{"otp":1}}"#, "[".repeat(DEPTH - 1)), true),
            (format!(r#"{}{{"otp":1}}"#, "[".repeat(DEPTH)), false),
        ] {
            for size in sizes {
                let mut scan = Json::new(ROOM);
                body.as_bytes().chunks(size).for_each(|c| scan.feed(c));
                let mut found = Vec::new();
                let start = &body[..body.len().min(20)];
                assert_eq!(scan.values(&mut found), all, "{start} by {size}");
                let whole = |value: &String| body.contains(&format!("\"{value}\"")) || value == "1";
                assert!(found.iter().all(whole), "{start} by {size}");
            }
        }
        for (body, all) in [
            (format!("password={}", text(ROOM)), true),
            (format!("password={}&a=b", text(ROOM + 1)), false),
            (format!("password={}&otp=1", text(ROOM)), false),
            (format!("title={}&otp=1", text(ROOM * 9)), true),
            (format!("{}=1&otp=1", text(NAME)), true),
            (format!("password{}=1", text(NAME)), false),
        ] {
            for size in sizes {
                let mut scan = Form::new(ROOM);
                body.as_bytes().chunks(size).for_each(|c| scan.feed(c));
                let start = &body[..body.len().min(20)];
                assert_eq!(scan.values(&mut Vec::new()), all, "{start} by {size}");
            }
        }
    }
}
