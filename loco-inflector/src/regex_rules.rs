//! The rules as `active_support/inflections.rb` (Rails 8.1) writes them: the reference the table
//! in `lib.rs` is tested against.

use std::fmt::Write as _;

use regex::Regex;

type Rules = Vec<(Regex, String)>;

pub struct Inflections {
    /// Newest first, as Rails' `prepend` leaves them.
    pub plurals: Rules,
    pub singulars: Rules,
    /// `None` only if the constant pattern failed to compile, which it cannot.
    pub uncountable: Option<Regex>,
}

fn rule(pattern: &str, replacement: &str) -> Option<(Regex, String)> {
    rule_raw(&format!("(?i){pattern}"), replacement)
}

fn rule_raw(pattern: &str, replacement: &str) -> Option<(Regex, String)> {
    // Ruby's `\1` is `${1}` here; an unmatched group is empty in both.
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(d)) if d.is_ascii_digit() => {
                // reason: writing to a `String` cannot fail.
                let _ = write!(out, "${{{d}}}");
                chars.next();
            }
            ('$', _) => out.push_str("$$"),
            _ => out.push(c),
        }
    }
    // The rules are a constant table of valid regexes, so this is always `Some`.
    Regex::new(pattern).ok().map(|re| (re, out))
}

/// `inflect.irregular(singular, plural)` for two words that share their first letter's case.
fn irregular(plurals: &mut Rules, singulars: &mut Rules, singular: &str, plural: &str) {
    let (s0, srest) = singular.split_at(1);
    let (p0, prest) = plural.split_at(1);
    if s0.eq_ignore_ascii_case(p0) {
        plurals.extend(rule(&format!("({s0}){srest}$"), &format!("\\1{prest}")));
        plurals.extend(rule(&format!("({p0}){prest}$"), &format!("\\1{prest}")));
        singulars.extend(rule(&format!("({s0}){srest}$"), &format!("\\1{srest}")));
        singulars.extend(rule(&format!("({p0}){prest}$"), &format!("\\1{srest}")));
    } else {
        // The first letters differ (`cow`/`kine`): the first letter keeps its case, the rest is `(?i)`.
        for (letter, rest, to) in [(s0, srest, (p0, prest)), (p0, prest, (p0, prest))] {
            plurals.extend(rule_raw(
                &format!("{}(?i:{rest})$", letter.to_uppercase()),
                &format!("{}{}", to.0.to_uppercase(), to.1),
            ));
            plurals.extend(rule_raw(
                &format!("{}(?i:{rest})$", letter.to_lowercase()),
                &format!("{}{}", to.0.to_lowercase(), to.1),
            ));
        }
        for (letter, rest) in [(s0, srest), (p0, prest)] {
            singulars.extend(rule_raw(
                &format!("{}(?i:{rest})$", letter.to_uppercase()),
                &format!("{}{srest}", s0.to_uppercase()),
            ));
            singulars.extend(rule_raw(
                &format!("{}(?i:{rest})$", letter.to_lowercase()),
                &format!("{}{srest}", s0.to_lowercase()),
            ));
        }
    }
}

pub fn build(extra: &[(&str, &str)]) -> Inflections {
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
    .filter_map(|(p, r)| rule(p, r))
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
    .filter_map(|(p, r)| rule(p, r))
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
    // `\b(?:words)\Z`: the word, at the end, after a non-word character or at the start.
    let words = "equipment|information|rice|money|species|series|fish|sheep|jeans|police";
    Inflections {
        plurals,
        singulars,
        // A constant alternation of plain words is a valid regex, so this is always `Some`.
        uncountable: Regex::new(&format!(r"(?i)\b(?:{words})\z")).ok(),
    }
}

pub fn apply(set: &Inflections, word: &str, rules: &Rules) -> String {
    if word.is_empty() || set.uncountable.as_ref().is_some_and(|u| u.is_match(word)) {
        return word.to_owned();
    }
    for (re, replacement) in rules {
        if re.is_match(word) {
            return re.replace(word, replacement.as_str()).into_owned();
        }
    }
    word.to_owned()
}
