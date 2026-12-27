//! Ranges of text as Ruby reads them (`("aaa".."bbb").include?("abc")`): the texts met by counting from the
//! first to the last with `String#succ`, not the texts that sort between the two.

/// `(start..end).include?(value)`, or `(start...end)` when `exclusive`.
pub fn includes(start: &str, end: &str, value: &str, exclusive: bool) -> bool {
    if let ([first], [last]) = (start.as_bytes(), end.as_bytes()) {
        // One character each: the characters between them, and always the last one, as in Ruby.
        return matches!(value.as_bytes(), [v]
            if (first <= v && v < last) || (!exclusive && v == last));
    }
    if digits(start)
        && digits(end)
        && let (Ok(from), Ok(to)) = (start.parse::<u64>(), end.parse::<u64>())
    {
        // Numbers, written with at least as many digits as the first.
        let Ok(number) = value.parse::<u64>() else {
            return false;
        };
        return from <= number
            && (number < to || (!exclusive && number == to))
            && value == format!("{number:0width$}", width = start.len());
    }
    if start > end || (exclusive && start == end) {
        return false;
    }
    // `succ` never shortens a text: past the length of `end` or of `value` there is nothing to find.
    let mut current = start.to_owned();
    let after_end = succ(end);
    loop {
        if current == after_end && current != start {
            return false;
        }
        if current == value {
            return true;
        }
        if current == end {
            return false;
        }
        current = succ(&current);
        if (exclusive && current == end)
            || current.len() > end.len()
            || current.len() > value.len()
            || current.is_empty()
        {
            return false;
        }
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Ruby's `String#succ`: the rightmost letter or digit moves on, and carries to the one at its left (`"az"` is
/// followed by `"ba"`, `"zz"` by `"aaa"`). Letters outside ASCII count as other characters.
fn succ(text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let mut carried: Option<(usize, char)> = None;
    let mut gap = false;
    for at in (0..chars.len()).rev() {
        let c = chars[at];
        if !c.is_ascii_alphanumeric() {
            gap = true;
            continue;
        }
        // Across other characters a digit carries only to a digit and a letter only to a letter.
        if gap
            && let Some((last, _)) = carried
            && chars[last].is_ascii_digit() != c.is_ascii_digit()
        {
            break;
        }
        gap = false;
        let (wrapped, carry) = match c {
            '9' => ('0', '1'),
            'z' => ('a', 'a'),
            'Z' => ('A', 'A'),
            _ => {
                chars[at] = char::from_u32(u32::from(c) + 1).unwrap_or(c);
                return chars.into_iter().collect();
            }
        };
        chars[at] = wrapped;
        carried = Some((at, carry));
    }
    if let Some((at, carry)) = carried {
        chars.insert(at, carry);
    } else if let Some(last) = chars.last_mut() {
        // No letter or digit: the last character moves on.
        *last = char::from_u32(u32::from(*last) + 1).unwrap_or(*last);
    }
    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{includes, succ};

    #[test]
    fn succ_as_ruby() {
        // `ruby -e 'p %w[..].map(&:succ)'`
        for (text, next) in [
            ("aaa", "aab"),
            ("az", "ba"),
            ("zz", "aaa"),
            ("Zz", "AAa"),
            ("a9", "b0"),
            ("zz99", "aaa00"),
            ("1.9.9", "2.0.0"),
            ("a-9", "a-10"),
            ("a-z", "b-a"),
            ("***", "**+"),
            ("<<koala>>", "<<koalb>>"),
        ] {
            assert_eq!(succ(text), next, "{text}");
        }
    }

    #[test]
    fn ranges_as_ruby() {
        // `ruby -e 'p ("aaa".."bbb").include?("aaab")'` and so on.
        for (range, value, wanted) in [
            (("aaa", "bbb"), "aaa", true),
            (("aaa", "bbb"), "abc", true),
            (("aaa", "bbb"), "bbb", true),
            (("aaa", "bbb"), "bbc", false),
            (("aaa", "bbb"), "aa", false),
            (("aaa", "bbb"), "aaab", false),
            (("a", "g"), "g", true),
            (("a", "g"), "gg", false),
            (("08", "11"), "9", false),
            (("08", "11"), "09", true),
            (("8", "11"), "10", true),
            (("a", "zz"), "bc", true),
            (("b", "a"), "a", true),
            (("bb", "aa"), "aa", false),
        ] {
            assert_eq!(
                includes(range.0, range.1, value, false),
                wanted,
                "{range:?} {value}"
            );
        }
        assert!(!includes("a", "g", "g", true));
        assert!(!includes("aaa", "bbb", "bbb", true));
    }
}
