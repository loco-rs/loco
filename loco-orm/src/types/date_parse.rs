//! The part of Ruby's `Date._parse` that casting a date or a time needs: the words and numbers a
//! person writes, in the order they come (`Wed, 04 Sep 2013 03:00:00 EAT`).

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const DAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

/// Minutes east of UTC of the zone names Ruby knows (`date_parse.c`, `zonetab`), the common ones.
const ZONES: [(&str, i64); 41] = [
    ("z", 0),
    ("ut", 0),
    ("utc", 0),
    ("gmt", 0),
    ("wet", 0),
    ("est", -300),
    ("edt", -240),
    ("cst", -360),
    ("cdt", -300),
    ("mst", -420),
    ("mdt", -360),
    ("pst", -480),
    ("pdt", -420),
    ("akst", -540),
    ("akdt", -480),
    ("hst", -600),
    ("ast", -240),
    ("adt", -180),
    ("nst", -150),
    ("brt", -180),
    ("bst", 60),
    ("west", 60),
    ("cet", 60),
    ("met", 60),
    ("wat", 60),
    ("cest", 120),
    ("eet", 120),
    ("cat", 120),
    ("sast", 120),
    ("eest", 180),
    ("msk", 180),
    ("eat", 180),
    ("ist", 330),
    ("sgt", 480),
    ("hkt", 480),
    ("jst", 540),
    ("kst", 540),
    ("aest", 600),
    ("aedt", 660),
    ("nzst", 720),
    ("nzdt", 780),
];

/// What a text says about a date, a time of day and an offset. A part it does not name is `None`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Parts {
    pub year: Option<i32>,
    pub month: Option<u32>,
    pub day: Option<u32>,
    /// Hour, minute, second, microsecond.
    pub clock: Option<(u32, u32, u32, u32)>,
    /// Minutes east of UTC.
    pub offset: Option<i64>,
}

/// Reads `text`. `None` when a word or number in it is none of the forms known here.
pub(super) fn parse(text: &str) -> Option<Parts> {
    let mut parts = Parts::default();
    for word in text.split(|c: char| c.is_whitespace() || c == ',') {
        if !word.is_empty() {
            parts.read(&word.to_ascii_lowercase())?;
        }
    }
    Some(parts)
}

impl Parts {
    fn read(&mut self, word: &str) -> Option<()> {
        if word.contains(':') && !word.starts_with(['+', '-']) {
            return self.read_clock(word);
        }
        if self.clock.is_some() {
            if matches!(word, "am" | "pm") {
                return self.half_day(word);
            }
            if self.offset.is_none() && word.starts_with(['+', '-']) {
                self.offset = Some(numeric_offset(word)?);
                return Some(());
            }
            if self.offset.is_none() && word.bytes().all(|b| b.is_ascii_alphabetic()) {
                // Ruby reads a zone it does not know as no offset.
                self.offset = zone_name(word);
                return Some(());
            }
        }
        if DAYS.iter().any(|day| names(day, word)) {
            return Some(());
        }
        if let Some(at) = MONTHS.iter().position(|month| names(month, word)) {
            return set(&mut self.month, u32::try_from(at + 1).ok()?);
        }
        if let Some(hour) = word.strip_suffix("am").or_else(|| word.strip_suffix("pm")) {
            let hour = number(hour)?;
            set(&mut self.clock, (hour, 0, 0, 0))?;
            return self.half_day(&word[word.len() - 2..]);
        }
        let iso: Vec<&str> = word.split('-').collect();
        if let [year, month, day] = iso[..]
            && year.len() == 4
        {
            set(&mut self.year, i32::try_from(number(year)?).ok()?)?;
            set(&mut self.month, number(month)?)?;
            return set(&mut self.day, number(day)?);
        }
        let digits = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|suffix| word.strip_suffix(suffix))
            .unwrap_or(word);
        let value = number(digits)?;
        if digits.len() <= 2 && self.day.is_none() {
            self.day = Some(value);
            return Some(());
        }
        let year = match (digits.len(), value) {
            (1 | 2, 69..) => 1900 + value,
            (1 | 2, _) => 2000 + value,
            (3 | 4, _) => value,
            _ => return None,
        };
        set(&mut self.year, i32::try_from(year).ok()?)
    }

    /// `3:00`, `03:00:00.5`, `3:00pm`, `03:00:00Z`, `03:00:00-08:00`, a day and `T` before it allowed.
    fn read_clock(&mut self, word: &str) -> Option<()> {
        let word = match word.split_once('t') {
            Some((day, clock)) if day.bytes().all(|b| b.is_ascii_digit() || b == b'-') => {
                if !day.is_empty() {
                    self.read(day)?;
                }
                clock
            }
            _ => word,
        };
        let end = word
            .find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.')
            .unwrap_or(word.len());
        let (clock, rest) = word.split_at(end);
        let (whole, fraction) = clock.split_once('.').unwrap_or((clock, ""));
        let mut fields = whole.split(':').map(number);
        let (hour, minute) = (fields.next()??, fields.next()??);
        let second = fields.next().unwrap_or(Some(0))?;
        if fields.next().is_some() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let micro = format!("{:0<6}", &fraction[..fraction.len().min(6)]);
        set(&mut self.clock, (hour, minute, second, micro.parse().ok()?))?;
        match rest {
            "" => Some(()),
            rest => self.read(rest),
        }
    }

    fn half_day(&mut self, half: &str) -> Option<()> {
        let (hour, ..) = self.clock.as_mut()?;
        if !(1..=12).contains(hour) {
            return None;
        }
        *hour = *hour % 12 + if half == "pm" { 12 } else { 0 };
        Some(())
    }
}

/// `slot` takes a value once: a second one is a text this does not read.
fn set<T>(slot: &mut Option<T>, value: T) -> Option<()> {
    slot.is_none().then(|| *slot = Some(value))
}

fn number(digits: &str) -> Option<u32> {
    let plain = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| digits.parse().ok()).flatten()
}

/// A full name, or its first three letters.
fn names(full: &str, word: &str) -> bool {
    word == full || word == &full[..3]
}

fn zone_name(word: &str) -> Option<i64> {
    ZONES
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, minutes)| *minutes)
}

/// `+9`, `+09`, `-0800`, `-08:00` in minutes.
pub(super) fn numeric_offset(text: &str) -> Option<i64> {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits = &text[1..];
    let (hours, minutes) = match digits.split_once(':') {
        Some(split) => split,
        None => digits.split_at(match digits.len() {
            1 | 2 => digits.len(),
            3 | 4 => digits.len() - 2,
            _ => return None,
        }),
    };
    let minutes = if minutes.is_empty() {
        0
    } else {
        number(minutes)?
    };
    Some(sign * (i64::from(number(hours)?) * 60 + i64::from(minutes)))
}
