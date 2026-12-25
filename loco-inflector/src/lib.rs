//! Active Support's English inflector (`ActiveSupport::Inflector.pluralize` / `singularize`),
//! ported rule for rule from `active_support/inflections.rb` (Rails 8.1) and applied the way
//! `apply_inflections` does: an uncountable word is returned as it is, otherwise the rules run
//! newest first and the first one that matches rewrites the word.

#[cfg(test)]
mod inflector_cases;
#[cfg(test)]
mod regex_rules;

/// What stands before the letters a rule matches.
#[derive(Clone, Copy)]
enum Before {
    Anything,
    /// `^`: nothing.
    Start,
    /// `[^f]`: a character, but not this one.
    Not(&'static str),
    /// No `$`: `keep` + `drop` start the word, and what follows stays.
    AtStart,
}

use Before::{Anything, AtStart, Not, Start};

/// One rule, letters compared without case: a word that ends in `keep` + `drop` loses `drop` and
/// gets `add`. Rails' regexes are all of this form, and as a constant table they cost no memory
/// and no time at start.
struct Rule {
    before: Before,
    keep: &'static [&'static str],
    drop: &'static [&'static str],
    add: &'static str,
}

const fn rule(
    before: Before,
    keep: &'static [&'static str],
    drop: &'static [&'static str],
    add: &'static str,
) -> Rule {
    Rule {
        before,
        keep,
        drop,
        add,
    }
}

const NONE: &[&str] = &[""];

/// Newest first, as Rails' `prepend` leaves them. The regex in `inflections.rb` is on the right.
static PLURALS: &[Rule] = &[
    // The irregular words.
    rule(Anything, &["z"], &["ombies", "ombie"], "ombies"),
    rule(Anything, &["m"], &["oves", "ove"], "oves"),
    rule(Anything, &["s"], &["exes", "ex"], "exes"),
    rule(Anything, &["c"], &["hildren", "hild"], "hildren"),
    rule(Anything, &["m"], &["en", "an"], "en"),
    rule(Anything, &["p"], &["eople", "erson"], "eople"),
    rule(Anything, &["quiz"], NONE, "zes"),     // (quiz)$
    rule(Start, &["oxen"], NONE, ""),           // ^(oxen)$
    rule(Start, &["ox"], NONE, "en"),           // ^(ox)$
    rule(Start, &["m", "l"], &["ice"], "ice"),  // ^(m|l)ice$
    rule(Start, &["m", "l"], &["ouse"], "ice"), // ^(m|l)ouse$
    rule(Anything, &["matr", "vert", "ind"], &["ix", "ex"], "ices"), // (matr|vert|ind)(?:ix|ex)$
    rule(Anything, &["x", "ch", "ss", "sh"], NONE, "es"), // (x|ch|ss|sh)$
    rule(Not("aeiouy"), NONE, &["y"], "ies"),   // ([^aeiouy]|qu)y$
    rule(Anything, &["qu"], &["y"], "ies"),
    rule(Anything, &["hive"], NONE, "s"), // (hive)$
    rule(Not("f"), NONE, &["fe"], "ves"), // (?:([^f])fe|([lr])f)$
    rule(Anything, &["l", "r"], &["f"], "ves"),
    rule(Anything, NONE, &["sis"], "ses"),               // sis$
    rule(Anything, &["t", "i"], &["a", "um"], "a"),      // ([ti])a$ and ([ti])um$
    rule(Anything, &["buffal", "tomat"], &["o"], "oes"), // (buffal|tomat)o$
    rule(Anything, &["bu"], &["s"], "ses"),              // (bu)s$
    rule(Anything, &["alias", "status"], NONE, "es"),    // (alias|status)$
    rule(Anything, &["octop", "vir"], &["i", "us"], "i"), // (octop|vir)i$ and (octop|vir)us$
    rule(Start, &["ax", "test"], &["is"], "es"),         // ^(ax|test)is$
    rule(Anything, NONE, &["s"], "s"),                   // s$
    rule(Anything, NONE, NONE, "s"),                     // $
];

/// As [`PLURALS`].
static SINGULARS: &[Rule] = &[
    // The irregular words.
    rule(Anything, &["z"], &["ombies", "ombie"], "ombie"),
    rule(Anything, &["m"], &["oves", "ove"], "ove"),
    rule(Anything, &["s"], &["exes", "ex"], "ex"),
    rule(Anything, &["c"], &["hildren", "hild"], "hild"),
    rule(Anything, &["m"], &["en", "an"], "an"),
    rule(Anything, &["p"], &["eople", "erson"], "erson"),
    rule(Anything, &["database"], &["s"], ""), // (database)s$
    rule(Anything, &["quiz"], &["zes"], ""),   // (quiz)zes$
    rule(Anything, &["matr"], &["ices"], "ix"), // (matr)ices$
    rule(Anything, &["vert", "ind"], &["ices"], "ex"), // (vert|ind)ices$
    rule(AtStart, &["ox"], &["en"], ""),       // ^(ox)en
    rule(Anything, &["alias", "status"], &["es", ""], ""), // (alias|status)(es)?$
    rule(Anything, &["octop", "vir"], &["us", "i"], "us"), // (octop|vir)(us|i)$
    rule(Start, &["a"], &["xis", "xes"], "xis"), // ^(a)x[ie]s$
    rule(Anything, &["cris", "test"], &["is", "es"], "is"), // (cris|test)(is|es)$
    rule(Anything, &["shoe"], &["s"], ""),     // (shoe)s$
    rule(Anything, &["o"], &["es"], ""),       // (o)es$
    rule(Anything, &["bus"], &["es", ""], ""), // (bus)(es)?$
    rule(Start, &["m", "l"], &["ice"], "ouse"), // ^(m|l)ice$
    rule(Anything, &["x", "ch", "ss", "sh"], &["es"], ""), // (x|ch|ss|sh)es$
    rule(Anything, &["m"], &["ovies"], "ovie"), // (m)ovies$
    rule(Anything, &["s"], &["eries"], "eries"), // (s)eries$
    rule(Not("aeiouy"), NONE, &["ies"], "y"),  // ([^aeiouy]|qu)ies$
    rule(Anything, &["qu"], &["ies"], "y"),
    rule(Anything, &["l", "r"], &["ves"], "f"), // ([lr])ves$
    rule(Anything, &["tive", "hive"], &["s"], ""), // (tive)s$ and (hive)s$
    rule(Not("f"), NONE, &["ves"], "fe"),       // ([^f])ves$
    // (^analy)(sis|ses)$ and ((a)naly|(b)a|(d)iagno|(p)arenthe|(p)rogno|(s)ynop|(t)he)(sis|ses)$
    rule(
        Anything,
        &[
            "analy", "ba", "diagno", "parenthe", "progno", "synop", "the",
        ],
        &["sis", "ses"],
        "sis",
    ),
    rule(Anything, &["t", "i"], &["a"], "um"), // ([ti])a$
    rule(Anything, &["n"], &["ews"], "ews"),   // (n)ews$
    rule(Anything, &["ss"], NONE, ""),         // (ss)$
    rule(Anything, NONE, &["s"], ""),          // s$
];

/// Words that are their own plural, also as the last word of a phrase:
/// `\b(?:equipment|..)\Z`.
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

/// `word` without `end`, letters compared without case.
fn strip_end<'a>(word: &'a str, end: &str) -> Option<&'a str> {
    let (rest, tail) = word.split_at_checked(word.len().checked_sub(end.len())?)?;
    tail.eq_ignore_ascii_case(end).then_some(rest)
}

fn uncountable(word: &str) -> bool {
    UNCOUNTABLE.iter().any(|it| {
        strip_end(word, it).is_some_and(|rest| {
            // The `\b`: `my_fish` is one word, `my fish` is two.
            !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    })
}

/// `word` without `start`, letters compared without case.
fn strip_start<'a>(word: &'a str, start: &str) -> Option<&'a str> {
    let (head, rest) = word.split_at_checked(start.len())?;
    head.eq_ignore_ascii_case(start).then_some(rest)
}

impl Rule {
    fn apply(&self, word: &str) -> Option<String> {
        if matches!(self.before, AtStart) {
            return self.keep.iter().find_map(|keep| {
                let end = strip_start(word, keep)?;
                let end = self.drop.iter().find_map(|drop| strip_start(end, drop))?;
                Some(format!("{}{}{end}", word.get(..keep.len())?, self.add))
            });
        }
        self.drop.iter().find_map(|drop| {
            let stem = strip_end(word, drop)?;
            self.keep.iter().find_map(|keep| {
                let rest = strip_end(stem, keep)?;
                let fits = match self.before {
                    Anything | AtStart => true,
                    Start => rest.is_empty(),
                    Not(these) => rest
                        .chars()
                        .next_back()
                        .is_some_and(|c| !these.contains(c.to_ascii_lowercase())),
                };
                fits.then(|| format!("{stem}{}", self.add))
            })
        })
    }
}

fn apply<'r>(word: &str, rules: impl IntoIterator<Item = &'r Rule>) -> String {
    if word.is_empty() || uncountable(word) {
        return word.to_owned();
    }
    rules
        .into_iter()
        .find_map(|rule| rule.apply(word))
        .unwrap_or_else(|| word.to_owned())
}

/// `word.pluralize`.
#[must_use]
pub fn pluralize(word: &str) -> String {
    apply(word, PLURALS)
}

/// `word.singularize`.
#[must_use]
pub fn singularize(word: &str) -> String {
    apply(word, SINGULARS)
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

    /// The table gives what Rails' regexes give: for every word of the test table, for the rules'
    /// own letters in any order and case, and for text that is not ASCII.
    #[test]
    fn the_table_is_the_regexes() {
        let set = regex_rules::build(&[]);
        let check = |word: &str| {
            assert_eq!(
                pluralize(word),
                regex_rules::apply(&set, word, &set.plurals),
                "pluralize {word:?}"
            );
            assert_eq!(
                singularize(word),
                regex_rules::apply(&set, word, &set.singulars),
                "singularize {word:?}"
            );
        };
        let mut parts: Vec<String> = [
            "", " ", "_", "-", "é", "日", "f", "e", "y", "u", "qu", "oxen", "analy",
        ]
        .map(String::from)
        .to_vec();
        for rule in PLURALS.iter().chain(SINGULARS) {
            for keep in rule.keep {
                parts.push((*keep).to_owned());
                for drop in rule.drop {
                    parts.push(format!("{keep}{drop}"));
                    parts.push((*drop).to_owned());
                }
                parts.push(format!("{keep}{}", rule.add));
            }
        }
        parts.extend(UNCOUNTABLE.iter().map(|word| (*word).to_owned()));
        for (singular, plural) in SINGULAR_TO_PLURAL.iter().chain(IRREGULARITIES) {
            parts.push((*singular).to_owned());
            parts.push((*plural).to_owned());
        }
        parts.sort();
        parts.dedup();
        for a in &parts {
            check(a);
            check(&a.to_uppercase());
            for b in &parts {
                check(&format!("{a}{b}"));
                check(&format!("{}{b}", cap(a)));
            }
        }
    }

    /// Rails' `test_irregularities_*`: the defaults plus `cow`/`kine` and `genus`/`genera`, which
    /// the test adds to cover irregulars whose first letters differ.
    #[test]
    fn irregularities() {
        let plurals = [
            rule(Anything, NONE, &["kine", "cow"], "kine"),
            rule(Anything, &["g"], &["enera", "enus"], "enera"),
        ];
        let singulars = [
            rule(Anything, NONE, &["kine", "cow"], "cow"),
            rule(Anything, &["g"], &["enera", "enus"], "enus"),
        ];
        for (singular, plural) in IRREGULARITIES {
            let to_plural = |word| apply(word, plurals.iter().chain(PLURALS));
            assert_eq!(
                apply(plural, singulars.iter().chain(SINGULARS)),
                *singular,
                "singularize {plural}"
            );
            assert_eq!(to_plural(singular), *plural, "pluralize {singular}");
            assert_eq!(to_plural(plural), *plural, "pluralize {plural}");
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
}
