//! The part of Ruby's patterns that `inflections.rb` uses, matched as they are written: letters,
//! `[..]`, `(..)`, `(?:..)`, `(?i:..)`, `|`, a `?` after a group, `^` and `$`.
//!
//! Dozens of rules are tried for one word. Compiled to regular expressions they take milliseconds
//! and megabytes, in every process that needs the plural of a single word.

/// Where each group matched. `0` is the whole match, as in Ruby.
#[derive(Clone, Copy, Default)]
pub struct Groups([Option<(usize, usize)>; 10]);

impl Groups {
    /// Where the pattern matched.
    pub fn whole(&self) -> (usize, usize) {
        self.0[0].unwrap_or_default()
    }

    /// What group `n` of `word` matched: empty when it did not, as in Ruby.
    pub fn text<'w>(&self, word: &'w str, n: usize) -> &'w str {
        let place = self.0.get(n).copied().flatten();
        place.map_or("", |(from, to)| &word[from..to])
    }
}

/// The first place in `word` where `pattern` matches. `fold` ignores case.
pub fn find(pattern: &str, word: &str, fold: bool) -> Option<Groups> {
    let ends = word.char_indices().map(|(at, _)| at).chain([word.len()]);
    ends.into_iter().find_map(|from| {
        let mut groups = Groups::default();
        Matcher { pattern, word }
            .any(
                (0, pattern.len()),
                from,
                fold,
                &mut groups,
                &mut |to, groups| {
                    groups.0[0] = Some((from, to));
                    true
                },
            )
            .then_some(groups)
    })
}

/// Goes on with the rest of the pattern from a place in the word.
type Rest<'r> = &'r mut dyn FnMut(usize, &mut Groups) -> bool;

/// A range of the pattern.
type Part = (usize, usize);

struct Matcher<'a> {
    pattern: &'a str,
    word: &'a str,
}

impl Matcher<'_> {
    /// One of the alternatives in `part`, the first that lets the rest match.
    fn any(&self, part: Part, at: usize, fold: bool, groups: &mut Groups, rest: Rest<'_>) -> bool {
        let (mut from, end) = part;
        loop {
            let to = self.end_of(from, end, b'|');
            if self.sequence((from, to), at, fold, groups, rest) {
                return true;
            }
            if to == end {
                return false;
            }
            from = to + 1;
        }
    }

    /// Everything in `part`, one after the other.
    fn sequence(
        &self,
        part: Part,
        at: usize,
        fold: bool,
        groups: &mut Groups,
        rest: Rest<'_>,
    ) -> bool {
        let (from, end) = part;
        let mut pattern = self.pattern[from..end].chars();
        let Some(first) = pattern.next() else {
            return rest(at, groups);
        };
        match first {
            '^' => at == 0 && self.sequence((from + 1, end), at, fold, groups, rest),
            '$' => at == self.word.len() && self.sequence((from + 1, end), at, fold, groups, rest),
            '(' => {
                let close = self.end_of(from + 1, end, b')');
                let after = close + 1;
                let optional = self.pattern[after..end].starts_with('?');
                let after = (after + usize::from(optional), end);
                let inside = &self.pattern[from + 1..close];
                let (skip, group, inner) = if inside.starts_with("?:") {
                    (2, None, fold)
                } else if inside.starts_with("?i:") {
                    (3, None, true)
                } else {
                    (0, Some(self.group_at(from)), fold)
                };
                let before = *groups;
                let matched = self.any(
                    (from + 1 + skip, close),
                    at,
                    inner,
                    groups,
                    &mut |to, groups| {
                        if let Some(group) = group {
                            groups.0[group] = Some((at, to));
                        }
                        self.sequence(after, to, fold, groups, rest)
                    },
                );
                if matched {
                    return true;
                }
                *groups = before;
                optional && self.sequence(after, at, fold, groups, rest)
            }
            _ => {
                let Some(letter) = self.word[at..].chars().next() else {
                    return false;
                };
                let same = |c: char| c == letter || (fold && c.eq_ignore_ascii_case(&letter));
                let (fits, after) = if first == '[' {
                    let close = self.end_of(from + 1, end, b']');
                    let class = &self.pattern[from + 1..close];
                    let fits = class
                        .strip_prefix('^')
                        .map_or_else(|| class.chars().any(same), |not| !not.chars().any(same));
                    (fits, close + 1)
                } else {
                    (same(first), from + first.len_utf8())
                };
                fits && self.sequence((after, end), at + letter.len_utf8(), fold, groups, rest)
            }
        }
    }

    /// The place of the next `mark` that is not inside a group, or `end`.
    fn end_of(&self, from: usize, end: usize, mark: u8) -> usize {
        let mut depth = 0;
        for (i, byte) in self.pattern.as_bytes()[from..end].iter().enumerate() {
            match byte {
                _ if depth == 0 && *byte == mark => return from + i,
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
        }
        end
    }

    /// The number of the group that opens at `open`.
    fn group_at(&self, open: usize) -> usize {
        let opened = self.pattern.as_bytes()[..=open].windows(2);
        // The one at `open` has no byte after it here.
        1 + opened
            .filter(|two| two[0] == b'(' && two[1] != b'?')
            .count()
    }
}
