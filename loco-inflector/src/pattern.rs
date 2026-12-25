//! The regular expressions of the rules, and nothing more: letters, `(a|b)`, `(?:a|b)`, `[ab]`,
//! `[^ab]`, `^`, `$` and `(ab)?`, matched without regard to case.
//!
//! `#[model]` pluralizes in the compiler, so an app pays for the rules on every build: compiling
//! some sixty of them with a regex engine takes longer than expanding a model.

/// A group's place in the word.
type Span = Option<(usize, usize)>;

/// More groups than any rule has.
const GROUPS: usize = 12;

enum Node {
    /// `^`
    Start,
    /// `$`
    End,
    Letter(char),
    /// `[ab]`, or `[^ab]` when `not`.
    Class {
        not: bool,
        letters: String,
    },
    /// `(a|b)` with its number, or `(?:a|b)` without one.
    Group {
        number: Option<usize>,
        choices: Vec<Vec<Node>>,
        optional: bool,
    },
}

/// A rule's pattern.
pub struct Pattern(Vec<Vec<Node>>);

impl Pattern {
    /// The rules are a constant table: what this does not know is a letter.
    pub fn new(text: &str) -> Self {
        Self(choices(&mut text.chars().peekable(), &mut 0))
    }

    /// `word` with the first match (the leftmost, and at that place the earlier choice) replaced;
    /// `\1` is the first group. `first`: the letter the match must begin with, in its case.
    pub fn replace(&self, word: &[char], first: Option<char>, by: &str) -> Option<String> {
        let mut groups = [None; GROUPS];
        let (from, to) = (0..=word.len())
            .filter(|&at| first.is_none_or(|first| word.get(at) == Some(&first)))
            .find_map(|from| {
                groups = [None; GROUPS];
                let mut end = from;
                any(&self.0, word, from, &mut groups, &mut |at, _| {
                    end = at;
                    true
                })
                .then_some((from, end))
            })?;
        let mut out: String = word[..from].iter().collect();
        let mut letters = by.chars();
        while let Some(letter) = letters.next() {
            if letter != '\\' {
                out.push(letter);
                continue;
            }
            let number = letters.next().and_then(|digit| digit.to_digit(10));
            if let Some((from, to)) = number.and_then(|n| *groups.get(n as usize)?) {
                out.extend(&word[from..to]);
            }
        }
        out.extend(&word[to..]);
        Some(out)
    }
}

/// `a|b|c`, up to the `)` that closes it or the end.
fn choices(
    text: &mut std::iter::Peekable<std::str::Chars<'_>>,
    count: &mut usize,
) -> Vec<Vec<Node>> {
    let mut choices = vec![Vec::new()];
    while let Some(letter) = text.next() {
        let node = match letter {
            ')' => break,
            '|' => {
                choices.push(Vec::new());
                continue;
            }
            '^' => Node::Start,
            '$' => Node::End,
            '[' => {
                let letters: String = text.by_ref().take_while(|&c| c != ']').collect();
                let not = letters.starts_with('^');
                Node::Class {
                    not,
                    letters: letters.trim_start_matches('^').to_owned(),
                }
            }
            '(' => {
                let number = if text.next_if_eq(&'?').is_some() {
                    text.next();
                    None
                } else {
                    *count += 1;
                    Some(*count)
                };
                Node::Group {
                    number,
                    choices: self::choices(text, count),
                    optional: text.next_if_eq(&'?').is_some(),
                }
            }
            letter => Node::Letter(letter),
        };
        if let Some(last) = choices.last_mut() {
            last.push(node);
        }
    }
    choices
}

/// What a match goes on with, from a place in the word.
type Then<'a> = &'a mut dyn FnMut(usize, &mut [Span; GROUPS]) -> bool;

/// The first of `choices` that matches at `at` with `then` after it.
fn any(
    choices: &[Vec<Node>],
    word: &[char],
    at: usize,
    groups: &mut [Span; GROUPS],
    then: Then<'_>,
) -> bool {
    choices
        .iter()
        .any(|nodes| all(nodes, word, at, groups, &mut *then))
}

/// Whether `nodes` match one after the other from `at`, with `then` after them.
fn all(
    nodes: &[Node],
    word: &[char],
    at: usize,
    groups: &mut [Span; GROUPS],
    then: Then<'_>,
) -> bool {
    let Some((node, rest)) = nodes.split_first() else {
        return then(at, groups);
    };
    let next = match node {
        Node::Start => (at == 0).then_some(at),
        Node::End => (at == word.len()).then_some(at),
        Node::Letter(letter) => word
            .get(at)
            .is_some_and(|c| c.eq_ignore_ascii_case(letter))
            .then_some(at + 1),
        Node::Class { not, letters } => word
            .get(at)
            .is_some_and(|c| letters.contains(c.to_ascii_lowercase()) != *not)
            .then_some(at + 1),
        Node::Group {
            number,
            choices,
            optional,
        } => {
            let matched = any(choices, word, at, groups, &mut |end, groups| {
                let before = number.map(|n| groups[n].replace((at, end)));
                let matched = all(rest, word, end, groups, &mut *then);
                if let (false, Some(n), Some(before)) = (matched, *number, before) {
                    groups[n] = before;
                }
                matched
            });
            return matched || (*optional && all(rest, word, at, groups, then));
        }
    };
    next.is_some_and(|at| all(rest, word, at, groups, then))
}
