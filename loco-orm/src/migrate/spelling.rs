//! One spelling for what PostgreSQL prints in two.
//!
//! `state IN ('on', 'off')` on a `varchar` is printed as `ARRAY['on'::character varying, ..]::text[]`. Loaded back, that is
//! `ARRAY['on'::character varying::text, ..]`: a cast of an array goes to its values. A database that loaded the dump
//! would differ from one that ran the migrations. `(ARRAY['on', ..]::character varying[])::text[]` has a second cast to
//! stop that, and is what `IN` was.

const VARCHAR: &str = "::character varying";
const TEXT: &str = "::text";

/// `sql` with each such list as the array `IN` makes; `None` when it has none.
pub(super) fn settled(sql: &str) -> Option<String> {
    let mut out = String::new();
    let (mut done, mut at) = (0, 0);
    while let Some(c) = sql[at..].chars().next() {
        if c == '\'' || c == '"' {
            at += quoted(&sql[at..]).unwrap_or(sql.len() - at);
            continue;
        }
        if let Some((read, values)) = list(&sql[at..]) {
            out.push_str(&sql[done..at]);
            out.push_str("(ARRAY[");
            out.push_str(&values.join(", "));
            out.push_str("]::character varying[])::text[]");
            at += read;
            done = at;
            continue;
        }
        at += c.len_utf8();
    }
    (done > 0).then(|| out + &sql[done..])
}

/// The length of the quoted text `sql` starts with. A literal with a backslash is `E'..'`, where it escapes.
fn quoted(sql: &str) -> Option<usize> {
    let quote = sql.chars().next()?;
    let mut chars = sql.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        if c == quote {
            if chars.peek().is_some_and(|(_, next)| *next == quote) {
                chars.next();
            } else {
                return Some(at + 1);
            }
        }
    }
    None
}

/// The list `sql` starts with: its length and its literals.
fn list(sql: &str) -> Option<(usize, Vec<&str>)> {
    let wrapped = sql.starts_with("(ARRAY[");
    let mut rest = sql
        .strip_prefix('(')
        .unwrap_or(sql)
        .strip_prefix("ARRAY[")?;
    let mut values = Vec::new();
    let mut each = None;
    loop {
        let open = rest.strip_prefix('(');
        let from = open.unwrap_or(rest);
        if !from.starts_with('\'') {
            return None;
        }
        let (value, after) = from.split_at(quoted(from)?);
        // PostgreSQL escapes a backslash in `E'..'` alone, which is not read here.
        let mut after = after.strip_prefix(VARCHAR)?;
        if open.is_some() {
            after = after.strip_prefix(')')?;
        }
        let cast = after.strip_prefix(TEXT);
        // One spelling for the whole list, and the one with brackets always casts.
        let casts = cast.is_some();
        if each.is_some_and(|each: bool| each != casts) || (open.is_some() && !casts) {
            return None;
        }
        each = Some(casts);
        values.push(value);
        rest = cast.unwrap_or(after);
        match rest.strip_prefix(", ") {
            Some(more) => rest = more,
            None => break,
        }
    }
    rest = rest.strip_prefix(']')?;
    if each == Some(true) {
        // `(ARRAY[..])` is not printed around a list whose values are cast one by one.
        return (!wrapped).then(|| (sql.len() - rest.len(), values));
    }
    if wrapped {
        rest = rest.strip_prefix(')')?;
    }
    rest = rest.strip_prefix("::text[]")?;
    Some((sql.len() - rest.len(), values))
}

#[cfg(test)]
mod tests {
    use super::settled;

    #[test]
    fn both_spellings_become_one() {
        let one = "state::text = ANY ((ARRAY['on', 'it''s, ]']::character varying[])::text[])";
        for printed in [
            "state::text = ANY (ARRAY['on'::character varying, 'it''s, ]'::character varying]::text[])",
            "state::text = ANY ((ARRAY['on'::character varying, 'it''s, ]'::character varying])::text[])",
            "state::text = ANY (ARRAY['on'::character varying::text, 'it''s, ]'::character varying::text])",
            "state::text = ANY (ARRAY[('on'::character varying)::text, ('it''s, ]'::character varying)::text])",
        ] {
            assert_eq!(settled(printed).as_deref(), Some(one), "{printed}");
        }
        assert_eq!(settled(one), None);
        let two = "a::text = ANY (ARRAY['é'::character varying]::text[]) OR b::text <> ALL (ARRAY['y'::character varying]::text[])";
        assert_eq!(
            settled(two).unwrap(),
            "a::text = ANY ((ARRAY['é']::character varying[])::text[]) OR b::text <> ALL ((ARRAY['y']::character varying[])::text[])"
        );
    }

    #[test]
    fn anything_else_stays() {
        for sql in [
            "",
            "é",
            "'",
            "rank = ANY (ARRAY[1, 2])",
            "x = 'ARRAY[''on''::character varying]::text[]'",
            "\"ARRAY['on'::character varying]::text[]\" > 1",
            "tags = ARRAY['on'::character varying]",
            "state = ANY (ARRAY['on'::character varying(3)]::text[])",
            "state = ANY (ARRAY['on'::character varying, other]::text[])",
            "state = ANY (ARRAY[E'a\\\\b'::character varying]::text[])",
            "ARRAY['on'::character varying",
            "ARRAY['on",
        ] {
            assert_eq!(settled(sql), None, "{sql}");
        }
    }
}
