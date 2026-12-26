//! Active Support's English inflector (`ActiveSupport::Inflector.pluralize` / `singularize`),
//! ported rule for rule from `active_support/inflections.rb` (Rails 8.1) and applied the way
//! `apply_inflections` does: an uncountable word is returned as it is, otherwise the rules run
//! newest first and the first one that matches rewrites the word.

use std::borrow::Cow;
use std::sync::OnceLock;

mod pattern;

#[cfg(test)]
mod inflector_cases;

/// What `inflections.rb` writes as `inflect.plural(/pattern/i, 'replacement')`.
struct Rule {
    pattern: Cow<'static, str>,
    /// `\1` is what the first group matched.
    replacement: Cow<'static, str>,
    ignore_case: bool,
}

type Rules = Vec<Rule>;

struct Inflections {
    /// Newest first, as Rails' `prepend` leaves them.
    plurals: Rules,
    singulars: Rules,
}

/// The words with one form, also after a non-word character (`my money`).
const UNCOUNTABLE: &[&str] = &[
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
];

impl Rule {
    fn new(
        pattern: impl Into<Cow<'static, str>>,
        replacement: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            pattern: pattern.into(),
            replacement: replacement.into(),
            ignore_case: true,
        }
    }

    fn with_case(pattern: String, replacement: String) -> Self {
        Self {
            ignore_case: false,
            ..Self::new(pattern, replacement)
        }
    }

    /// `word` with the match replaced, `None` without one.
    fn apply(&self, word: &str) -> Option<String> {
        let groups = pattern::find(&self.pattern, word, self.ignore_case)?;
        let (from, to) = groups.whole();
        let mut out = word[..from].to_owned();
        let mut chars = self.replacement.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    let group = chars.next().and_then(|n| n.to_digit(10)).unwrap_or(0);
                    out.push_str(groups.text(word, group as usize));
                }
                _ => out.push(c),
            }
        }
        out.push_str(&word[to..]);
        Some(out)
    }
}

/// `inflect.irregular(singular, plural)` for two words that share their first letter's case.
fn irregular(plurals: &mut Rules, singulars: &mut Rules, singular: &str, plural: &str) {
    let (s0, srest) = singular.split_at(1);
    let (p0, prest) = plural.split_at(1);
    if s0.eq_ignore_ascii_case(p0) {
        plurals.push(Rule::new(format!("({s0}){srest}$"), format!("\\1{prest}")));
        plurals.push(Rule::new(format!("({p0}){prest}$"), format!("\\1{prest}")));
        singulars.push(Rule::new(format!("({s0}){srest}$"), format!("\\1{srest}")));
        singulars.push(Rule::new(format!("({p0}){prest}$"), format!("\\1{srest}")));
    } else {
        // The first letters differ (`cow`/`kine`): the first letter keeps its case, the rest is `(?i)`.
        for (letter, rest, to) in [(s0, srest, (p0, prest)), (p0, prest, (p0, prest))] {
            plurals.push(Rule::with_case(
                format!("{}(?i:{rest})$", letter.to_uppercase()),
                format!("{}{}", to.0.to_uppercase(), to.1),
            ));
            plurals.push(Rule::with_case(
                format!("{}(?i:{rest})$", letter.to_lowercase()),
                format!("{}{}", to.0.to_lowercase(), to.1),
            ));
        }
        for (letter, rest) in [(s0, srest), (p0, prest)] {
            singulars.push(Rule::with_case(
                format!("{}(?i:{rest})$", letter.to_uppercase()),
                format!("{}{srest}", s0.to_uppercase()),
            ));
            singulars.push(Rule::with_case(
                format!("{}(?i:{rest})$", letter.to_lowercase()),
                format!("{}{srest}", s0.to_lowercase()),
            ));
        }
    }
}

fn build(extra: &[(&str, &str)]) -> Inflections {
    // Definition order; reversed at the end (Rails prepends).
    let mut plurals: Rules = [
        ("$", "s"),
        ("s$", "s"),
        ("^(ax|test)is$", "\\1es"),
        ("(octop|vir)us$", "\\1i"),
        ("(octop|vir)i$", "\\1i"),
        ("(alias|status)$", "\\1es"),
        ("(bu)s$", "\\1ses"),
        ("(buffal|tomat)o$", "\\1oes"),
        ("([ti])um$", "\\1a"),
        ("([ti])a$", "\\1a"),
        ("sis$", "ses"),
        ("(?:([^f])fe|([lr])f)$", "\\1\\2ves"),
        ("(hive)$", "\\1s"),
        ("([^aeiouy]|qu)y$", "\\1ies"),
        ("(x|ch|ss|sh)$", "\\1es"),
        ("(matr|vert|ind)(?:ix|ex)$", "\\1ices"),
        ("^(m|l)ouse$", "\\1ice"),
        ("^(m|l)ice$", "\\1ice"),
        ("^(ox)$", "\\1en"),
        ("^(oxen)$", "\\1"),
        ("(quiz)$", "\\1zes"),
    ]
    .into_iter()
    .map(|(pattern, replacement)| Rule::new(pattern, replacement))
    .collect();
    let mut singulars: Rules = [
        ("s$", ""),
        ("(ss)$", "\\1"),
        ("(n)ews$", "\\1ews"),
        ("([ti])a$", "\\1um"),
        (
            "((a)naly|(b)a|(d)iagno|(p)arenthe|(p)rogno|(s)ynop|(t)he)(sis|ses)$",
            "\\1sis",
        ),
        ("(^analy)(sis|ses)$", "\\1sis"),
        ("([^f])ves$", "\\1fe"),
        ("(hive)s$", "\\1"),
        ("(tive)s$", "\\1"),
        ("([lr])ves$", "\\1f"),
        ("([^aeiouy]|qu)ies$", "\\1y"),
        ("(s)eries$", "\\1eries"),
        ("(m)ovies$", "\\1ovie"),
        ("(x|ch|ss|sh)es$", "\\1"),
        ("^(m|l)ice$", "\\1ouse"),
        ("(bus)(es)?$", "\\1"),
        ("(o)es$", "\\1"),
        ("(shoe)s$", "\\1"),
        ("(cris|test)(is|es)$", "\\1is"),
        ("^(a)x[ie]s$", "\\1xis"),
        ("(octop|vir)(us|i)$", "\\1us"),
        ("(alias|status)(es)?$", "\\1"),
        ("^(ox)en", "\\1"),
        ("(vert|ind)ices$", "\\1ex"),
        ("(matr)ices$", "\\1ix"),
        ("(quiz)zes$", "\\1"),
        ("(database)s$", "\\1"),
    ]
    .into_iter()
    .map(|(pattern, replacement)| Rule::new(pattern, replacement))
    .collect();
    for (s, p) in [
        ("person", "people"),
        ("man", "men"),
        ("child", "children"),
        ("sex", "sexes"),
        ("move", "moves"),
        ("zombie", "zombies"),
    ]
    .iter()
    .chain(extra)
    {
        irregular(&mut plurals, &mut singulars, s, p);
    }
    plurals.reverse();
    singulars.reverse();
    Inflections { plurals, singulars }
}

/// Rails' `/\b(?:words)\Z/i`: one of them at the end, after a non-word character or at the start.
fn is_uncountable(word: &str) -> bool {
    UNCOUNTABLE.iter().any(|uncountable| {
        let Some(from) = word.len().checked_sub(uncountable.len()) else {
            return false;
        };
        word.get(from..)
            .is_some_and(|end| end.eq_ignore_ascii_case(uncountable))
            && !word[..from].ends_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}

fn inflections() -> &'static Inflections {
    static CELL: OnceLock<Inflections> = OnceLock::new();
    CELL.get_or_init(|| build(&[]))
}

fn apply(word: &str, rules: &Rules) -> String {
    if word.is_empty() || is_uncountable(word) {
        return word.to_owned();
    }
    rules
        .iter()
        .find_map(|rule| rule.apply(word))
        .unwrap_or_else(|| word.to_owned())
}

/// `word.pluralize`.
#[must_use]
pub fn pluralize(word: &str) -> String {
    apply(word, &inflections().plurals)
}

/// `word.singularize`.
#[must_use]
pub fn singularize(word: &str) -> String {
    apply(word, &inflections().singulars)
}

#[cfg(test)]
mod tests {
    use super::inflector_cases::{IRREGULARITIES, SINGULAR_TO_PLURAL};
    use super::*;

    fn cap(word: &str) -> String {
        let mut chars = word.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    }

    #[test]
    fn singular_to_plural() {
        for (singular, plural) in SINGULAR_TO_PLURAL {
            assert_eq!(pluralize(singular), *plural, "pluralize {singular}");
            assert_eq!(
                pluralize(&cap(singular)),
                cap(plural),
                "pluralize {singular} capitalized"
            );
            assert_eq!(singularize(plural), *singular, "singularize {plural}");
            assert_eq!(
                singularize(&cap(plural)),
                cap(singular),
                "singularize {plural} capitalized"
            );
            assert_eq!(pluralize(plural), *plural, "pluralize the plural {plural}");
        }
    }

    /// Rails' `test_irregularities_*`: the defaults plus `cow`/`kine` and `genus`/`genera`, which
    /// the test adds to cover irregulars whose first letters differ.
    #[test]
    fn irregularities() {
        let set = build(&[("cow", "kine"), ("genus", "genera")]);
        for (singular, plural) in IRREGULARITIES {
            assert_eq!(
                apply(plural, &set.singulars),
                *singular,
                "singularize {plural}"
            );
            assert_eq!(
                apply(singular, &set.plurals),
                *plural,
                "pluralize {singular}"
            );
            assert_eq!(apply(plural, &set.plurals), *plural, "pluralize {plural}");
        }
    }

    #[test]
    fn uncountables() {
        for word in [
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
            assert_eq!(pluralize(word), word);
            assert_eq!(singularize(word), word);
        }
        assert_eq!(pluralize("plurals"), "plurals");
        assert_eq!(pluralize(""), "");
    }

    /// Rails treats `-ta` as a plural of `-tum` (`data`), so `delta` and `beta` pluralize to
    /// themselves; `alpha` is an ordinary word.
    #[test]
    fn greek_letters() {
        for (singular, plural) in [("delta", "delta"), ("beta", "beta"), ("alpha", "alphas")] {
            assert_eq!(pluralize(singular), plural);
        }
        assert_eq!(singularize("alphas"), "alpha");
        assert_eq!(singularize("deltas"), "delta");
    }

    #[test]
    fn app_names() {
        assert_eq!(singularize("courses"), "course");
        assert_eq!(singularize("houses"), "house");
        assert_eq!(singularize("diagnoses"), "diagnosis");
        assert_eq!(pluralize("diagnosis"), "diagnoses");
        assert_eq!(singularize("databases"), "database");
        assert_eq!(pluralize("node_child"), "node_children");
    }

    /// Every rule finds and replaces what the regular expression it is written as does.
    #[test]
    fn rules_match_as_regular_expressions() {
        let set = build(&[("cow", "kine")]);
        let parts = [
            "s", "es", "ies", "ves", "is", "us", "i", "a", "um", "x", "ox", "en", "ch", "ss", "sh",
            "quy", "y", "f", "fe", "ff", "lf", "o", "ti", "ews", "n", "m", "l", "ice", "ouse",
            "matr", "vert", "ind", "ix", "ex", "ices", "quiz", "zes", "cris", "test", "octop",
            "analy", "diagno", "the", "sis", "ses", "hive", "tive", "bus", "shoe", "alias",
            "status", "database", "series", "movies", "buffalo", "tomato", "person", "people",
            "man", "men", "child", "ren", "sex", "move", "zombie", "cow", "kine", "K", "C", "S",
            "é", "日", "_", "-", " ", "1", "money", "Fish",
        ];
        let word = |mut n: usize| {
            let mut word = String::new();
            while n > 0 {
                word.push_str(parts[n % parts.len()]);
                n /= parts.len();
            }
            word
        };
        let uncountable =
            regex::Regex::new(&format!(r"(?i)\b(?:{})\z", UNCOUNTABLE.join("|"))).unwrap();
        // All words of up to two parts, and some longer ones.
        let words: Vec<String> = (0..parts.len() * parts.len())
            .chain((0..4000).map(|n| n * 104_729))
            .map(word)
            .flat_map(|word| [word.to_uppercase(), word])
            .collect();
        for word in &words {
            assert_eq!(is_uncountable(word), uncountable.is_match(word), "{word}");
        }
        for rule in set.plurals.iter().chain(&set.singulars) {
            let flags = if rule.ignore_case { "(?i)" } else { "" };
            let regex = regex::Regex::new(&format!("{flags}{}", rule.pattern)).unwrap();
            let replacement = rule
                .replacement
                .replace("\\1", "${1}")
                .replace("\\2", "${2}");
            for word in &words {
                let want = regex
                    .is_match(word)
                    .then(|| regex.replace(word, replacement.as_str()).into_owned());
                assert_eq!(rule.apply(word), want, "/{}/ on {word}", rule.pattern);
            }
        }
    }
}
