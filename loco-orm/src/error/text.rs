//! Message text helpers: Rails' `humanize`, message interpolation, `pluralize`, and the crate's internal hasher.

// ---- message text helpers (re-exported by `messages`; they live here so `error` stays the lowest layer)

/// `"price_estimate"` / `"PriceEstimate"` as Rails' `humanize`: `"Price estimate"`; a trailing
/// `_id` is dropped (`author_id` is `Author`).
#[must_use]
pub fn humanize(name: &str) -> String {
    let mut words = String::with_capacity(name.len() + 1);
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch == '_' {
            words.push(' ');
            prev_lower = false;
        } else if ch.is_uppercase() && prev_lower {
            words.push(' ');
            words.extend(ch.to_lowercase());
            prev_lower = false;
        } else {
            words.extend(ch.to_lowercase());
            prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        }
    }
    let sentence = words.trim();
    let sentence = sentence.strip_suffix(" id").unwrap_or(sentence);
    if sentence.as_bytes().first().is_some_and(u8::is_ascii) && words.starts_with(sentence) {
        let end = sentence.len();
        words.truncate(end);
        words[..1].make_ascii_uppercase();
        return words;
    }
    let words = sentence;
    let mut chars = words.chars();
    let mut sentence = String::with_capacity(words.len());
    if let Some(first) = chars.next() {
        sentence.extend(first.to_uppercase());
        sentence.push_str(chars.as_str());
    }
    sentence
}

/// Replace `%{attribute}`, `%{count}` and `%{value}` in a message (Rails' I18n interpolation of
/// the options `generate_message` passes). A name with no value is left as written.
#[must_use]
pub fn interpolate(
    text: &str,
    attribute: Option<&str>,
    count: Option<&str>,
    value: Option<&str>,
) -> String {
    let mut out = text.to_owned();
    if !text.contains("%{") {
        return out;
    }
    for (key, with) in [("attribute", attribute), ("count", count), ("value", value)] {
        if let Some(with) = with {
            out = out.replace(&format!("%{{{key}}}"), with);
        }
    }
    out
}

pub mod fx {
    //! Internal non-cryptographic hashing (kept under `error`, the one module every layer may use).
    //!
    //! A small non-cryptographic hasher (the Firefox/rustc "Fx" hash) for the crate's internal
    //! maps keyed by ids and small values: `SipHash`'s flood resistance costs more than the
    //! lookup it protects when the keys are the caller's own row ids.

    use std::collections::{HashMap, HashSet};
    use std::hash::{BuildHasherDefault, Hasher};

    const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

    /// The Fx hasher.
    #[derive(Default, Clone, Copy)]
    pub struct FxHasher {
        hash: u64,
    }

    impl FxHasher {
        #[inline]
        const fn add(&mut self, word: u64) {
            self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
        }
    }

    impl Hasher for FxHasher {
        #[inline]
        fn write(&mut self, bytes: &[u8]) {
            let (chunks, rest) = bytes.as_chunks::<8>();
            for chunk in chunks {
                self.add(u64::from_le_bytes(*chunk));
            }
            if !rest.is_empty() {
                let mut word = [0u8; 8];
                word[..rest.len()].copy_from_slice(rest);
                self.add(u64::from_le_bytes(word));
            }
        }
        #[inline]
        fn write_u8(&mut self, n: u8) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u16(&mut self, n: u16) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u32(&mut self, n: u32) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u64(&mut self, n: u64) {
            self.add(n);
        }
        #[inline]
        fn write_usize(&mut self, n: usize) {
            self.add(n as u64);
        }
        #[inline]
        fn finish(&self) -> u64 {
            self.hash
        }
    }

    /// `HashMap` with the Fx hasher.
    pub type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
    /// `HashSet` with the Fx hasher.
    pub type FxHashSet<T> = HashSet<T, BuildHasherDefault<FxHasher>>;
}

/// `"MercedesCar".pluralize`: Active Support's English plural rules, newest first
/// (irregulars, then the defaults down to `$` -> `s`), and its uncountable words.
pub fn pluralize(word: &str) -> String {
    let w = Word {
        text: word,
        lower: word.to_ascii_lowercase(),
    };
    w.uncountable()
        .or_else(|| w.irregular())
        .or_else(|| w.special())
        .or_else(|| w.sibilant_and_vowel_rules())
        .or_else(|| w.latin_rules())
        .or_else(|| w.default_rules())
        .unwrap_or_else(|| w.with(0, "s"))
}

/// The word being pluralized with its lowercase form, for the rule tests.
struct Word<'a> {
    text: &'a str,
    lower: String,
}

impl Word<'_> {
    fn ends(&self, suffix: &str) -> bool {
        self.lower.ends_with(suffix)
    }

    fn whole(&self, text: &str) -> bool {
        self.lower == text
    }

    const fn len(&self) -> usize {
        self.text.len()
    }

    #[allow(clippy::unnecessary_wraps, reason = "matches its sibling checks")]
    fn same(&self) -> Option<String> {
        Some(self.text.to_owned())
    }

    /// The word with its last `cut` bytes replaced by `tail`.
    fn with(&self, cut: usize, tail: &str) -> String {
        format!("{}{tail}", &self.text[..self.len() - cut])
    }

    /// `\b(?:equipment|information|..)\Z`: a whole word at the end, after a non-word character.
    fn uncountable(&self) -> Option<String> {
        for uncountable in [
            "equipment",
            "information",
            "rice",
            "money",
            "species",
            "series",
            "fish",
            "sheep",
            "jeans",
            "police",
        ] {
            if self.lower.ends_with(uncountable) {
                let before = self.lower[..self.len() - uncountable.len()]
                    .chars()
                    .next_back();
                if before.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
                    return self.same();
                }
            }
        }
        None
    }

    /// The irregulars, newest first: `(p)erson$` -> `\1eople`, and the plural itself stays.
    fn irregular(&self) -> Option<String> {
        let (word, len) = (self.text, self.len());
        for (singular, plural) in [
            ("zombie", "zombies"),
            ("move", "moves"),
            ("sex", "sexes"),
            ("child", "children"),
            ("man", "men"),
            ("person", "people"),
        ] {
            for form in [plural, singular] {
                if self.ends(form) {
                    return Some(format!(
                        "{}{}{}",
                        &word[..len - form.len()],
                        &word[len - form.len()..=len - form.len()],
                        &plural[1..]
                    ));
                }
            }
        }
        None
    }

    /// `quiz`, `ox`, `mouse`/`louse` and the `-ix`/`-ex` words.
    fn special(&self) -> Option<String> {
        if self.ends("quiz") {
            return Some(self.with(0, "zes"));
        }
        if self.whole("oxen") {
            return Some(self.with(2, ""));
        }
        if self.whole("ox") {
            return Some(self.with(0, "en"));
        }
        if self.whole("mice") || self.whole("lice") {
            return self.same();
        }
        if self.whole("mouse") || self.whole("louse") {
            return Some(self.with(4, "ice"));
        }
        for stem in ["matr", "vert", "ind"] {
            for tail in ["ix", "ex"] {
                if self.ends(&format!("{stem}{tail}")) {
                    return Some(self.with(2, "ices"));
                }
            }
        }
        None
    }

    /// `x`/`ch`/`ss`/`sh`, consonant + `y`, `hive`, `fe`, `lf`/`rf`.
    fn sibilant_and_vowel_rules(&self) -> Option<String> {
        let len = self.len();
        if ["x", "ch", "ss", "sh"].iter().any(|t| self.ends(t)) {
            return Some(self.with(0, "es"));
        }
        if self.lower.ends_with('y')
            && len >= 2
            && (!matches!(
                self.lower.as_bytes()[len - 2],
                b'a' | b'e' | b'i' | b'o' | b'u' | b'y'
            ) || self.ends("quy"))
        {
            return Some(self.with(1, "ies"));
        }
        if self.ends("hive") {
            return Some(self.with(0, "s"));
        }
        if self.ends("fe") && len >= 3 && self.lower.as_bytes()[len - 3] != b'f' {
            return Some(self.with(2, "ves"));
        }
        if (self.ends("lf") || self.ends("rf")) && len >= 2 {
            return Some(self.with(1, "ves"));
        }
        None
    }

    /// `-sis`, `-ta`/`-ia`, `-tum`/`-ium`, `buffalo`/`tomato`.
    fn latin_rules(&self) -> Option<String> {
        if self.ends("sis") {
            return Some(self.with(3, "ses"));
        }
        if self.ends("ta") || self.ends("ia") {
            return self.same();
        }
        if self.ends("tum") || self.ends("ium") {
            return Some(self.with(2, "a"));
        }
        if self.ends("buffalo") || self.ends("tomato") {
            return Some(self.with(0, "es"));
        }
        None
    }

    /// `bus`, `alias`/`status`, `octopus`/`virus`, `axis`/`testis`, and the words already plural.
    fn default_rules(&self) -> Option<String> {
        if self.ends("bus") {
            return Some(self.with(1, "ses"));
        }
        if self.ends("alias") || self.ends("status") {
            return Some(self.with(0, "es"));
        }
        if self.ends("octopi") || self.ends("viri") {
            return self.same();
        }
        if self.ends("octopus") || self.ends("virus") {
            return Some(self.with(2, "i"));
        }
        if self.whole("axis") || self.whole("testis") {
            return Some(self.with(2, "es"));
        }
        if self.ends("s") {
            return self.same();
        }
        None
    }
}

#[cfg(test)]
mod pluralize_tests {
    use super::pluralize;

    #[test]
    fn follows_active_support_defaults() {
        for (word, plural) in [
            ("MercedesCar", "MercedesCars"),
            ("Index", "Indices"),
            ("Person", "People"),
            ("Child", "Children"),
            ("Salesperson", "Salespeople"),
            ("Woman", "Women"),
            ("Box", "Boxes"),
            ("Category", "Categories"),
            ("Day", "Days"),
            ("Quiz", "Quizzes"),
            ("Matrix", "Matrices"),
            ("Mouse", "Mice"),
            ("Ox", "Oxen"),
            ("Wolf", "Wolves"),
            ("Knife", "Knives"),
            ("Status", "Statuses"),
            ("Analysis", "Analyses"),
            ("Bus", "Buses"),
            ("Tomato", "Tomatoes"),
            ("Datum", "Data"),
            ("Octopus", "Octopi"),
            ("Move", "Moves"),
            ("Sex", "Sexes"),
            ("Series", "Series"),
            ("Sheep", "Sheep"),
            ("Money", "Money"),
            ("Post", "Posts"),
            ("Comments", "Comments"),
        ] {
            assert_eq!(pluralize(word), plural, "{word}");
        }
    }
}
