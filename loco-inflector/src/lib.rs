//! Active Support's English inflector (`ActiveSupport::Inflector.pluralize` / `singularize`),
//! ported rule for rule from `active_support/inflections.rb` (Rails 8.1) and applied the way
//! `apply_inflections` does: an uncountable word is returned as it is, otherwise the rules run
//! newest first and the first one that matches rewrites the word.

use std::sync::OnceLock;

mod pattern;

use pattern::Pattern;

#[cfg(test)]
mod inflector_cases;

/// `inflect.plural(pattern, replacement)`.
struct Rule {
    pattern: Pattern,
    /// The match must begin with this letter, in this case.
    first: Option<char>,
    /// `\1` is the pattern's first group.
    replacement: String,
}

type Rules = Vec<Rule>;

struct Inflections {
    /// Newest first, as Rails' `prepend` leaves them.
    plurals: Rules,
    singulars: Rules,
}

/// The words that have no plural.
const UNCOUNTABLE: [&str; 10] = [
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

fn rule(pattern: &str, replacement: &str) -> Rule {
    Rule {
        pattern: Pattern::new(pattern),
        first: None,
        replacement: replacement.to_owned(),
    }
}

/// `inflect.irregular(singular, plural)` for two words that share their first letter's case.
fn irregular(plurals: &mut Rules, singulars: &mut Rules, singular: &str, plural: &str) {
    let (s0, srest) = singular.split_at(1);
    let (p0, prest) = plural.split_at(1);
    if s0.eq_ignore_ascii_case(p0) {
        plurals.push(rule(&format!("({s0}){srest}$"), &format!("\\1{prest}")));
        plurals.push(rule(&format!("({p0}){prest}$"), &format!("\\1{prest}")));
        singulars.push(rule(&format!("({s0}){srest}$"), &format!("\\1{srest}")));
        singulars.push(rule(&format!("({p0}){prest}$"), &format!("\\1{srest}")));
    } else {
        // The first letters differ (`cow`/`kine`): the first letter keeps its case.
        for from in [singular, plural] {
            for (rules, to) in [(&mut *plurals, plural), (&mut *singulars, singular)] {
                let (letter, rest) = to.split_at(1);
                for upper in [true, false] {
                    let case = |text: &str| {
                        if upper {
                            text.to_uppercase()
                        } else {
                            text.to_lowercase()
                        }
                    };
                    rules.push(Rule {
                        first: case(&from[..1]).chars().next(),
                        ..rule(&format!("{from}$"), &format!("{}{rest}", case(letter)))
                    });
                }
            }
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
    .iter()
    .map(|(p, r)| rule(p, r))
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
    .iter()
    .map(|(p, r)| rule(p, r))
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

fn inflections() -> &'static Inflections {
    static CELL: OnceLock<Inflections> = OnceLock::new();
    CELL.get_or_init(|| build(&[]))
}

/// Whether `word` ends with an uncountable word, after a non-word character or at the start
/// (`\b(?:words)\Z`).
fn uncountable(word: &str) -> bool {
    UNCOUNTABLE.iter().any(|end| {
        word.len()
            .checked_sub(end.len())
            .and_then(|at| word.split_at_checked(at))
            .is_some_and(|(before, last)| {
                last.eq_ignore_ascii_case(end)
                    && !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
            })
    })
}

fn apply(word: &str, rules: &Rules) -> String {
    if word.is_empty() || uncountable(word) {
        return word.to_owned();
    }
    let letters: Vec<char> = word.chars().collect();
    rules
        .iter()
        .find_map(|rule| {
            rule.pattern
                .replace(&letters, rule.first, &rule.replacement)
        })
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
}
