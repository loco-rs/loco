//! The per-dialect constants of the SQL writer (arch-sql-writer §2.2, step S1).
//!
//! S1 ships what the core buffer needs: the placeholder style, the array switch and the
//! dialect tag. Later steps add the remaining constants of §2.2 beside them.

use crate::error::Dialect;

/// One SQL dialect, fixed at compile time. A third dialect is one more impl plus a
/// [`Dialect`] arm (SPEC §1.3 rule 8).
pub(crate) trait SqlDialect: Copy + Default + 'static {
    const DIALECT: Dialect;
    /// The most bind variables the driver accepts in one statement (SQLite 32766, PostgreSQL
    /// 65535). A statement that would bind more is written again with its `IN` lists as
    /// literals. This is the driver's limit, not Rails' `bind_params_length` (999 on SQLite).
    const BIND_LIMIT: usize;
    /// Writes the placeholder of the `n`-th bind (1-based): `?` or `$n`.
    fn placeholder(sql: &mut String, n: usize);
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Sqlite;

#[derive(Clone, Copy, Default)]
pub(crate) struct Postgres;

impl SqlDialect for Sqlite {
    const DIALECT: Dialect = Dialect::Sqlite;
    const BIND_LIMIT: usize = 32_766;
    fn placeholder(sql: &mut String, _n: usize) {
        sql.push('?');
    }
}

impl SqlDialect for Postgres {
    const DIALECT: Dialect = Dialect::Postgres;
    const BIND_LIMIT: usize = 65_535;
    fn placeholder(sql: &mut String, n: usize) {
        sql.push('$');
        push_uint(sql, n as u64);
    }
}

/// Decimal digits of `n` straight into `out`, through a stack buffer.
pub(crate) fn push_uint(out: &mut String, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut at = buf.len();
    loop {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // ASCII digits pushed as chars: no UTF-8 validation per placeholder.
    out.extend(buf[at..].iter().map(|&b| char::from(b)));
}

/// Calls `f` with the decimal digits of `n`, held in a stack buffer.
pub(crate) fn with_digits(mut n: u64, f: impl FnOnce(&str)) {
    let mut buf = [0u8; 20];
    let mut at = buf.len();
    loop {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    // The buffer holds ASCII digits only.
    f(std::str::from_utf8(&buf[at..]).unwrap_or("0"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_run_to_seventy_thousand() {
        let mut pg = String::new();
        let mut lite = String::new();
        for n in 1..=70_000usize {
            pg.clear();
            Postgres::placeholder(&mut pg, n);
            assert_eq!(pg, format!("${n}"));
            lite.clear();
            Sqlite::placeholder(&mut lite, n);
            assert_eq!(lite, "?");
        }
    }

    #[test]
    fn push_uint_edges() {
        for n in [0u64, 9, 10, 99, 100, u64::MAX] {
            let mut s = String::new();
            push_uint(&mut s, n);
            assert_eq!(s, n.to_string());
        }
    }

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn dialect_tags() {
        assert_eq!(Sqlite::DIALECT, Dialect::Sqlite);
        assert_eq!(Postgres::DIALECT, Dialect::Postgres);
    }
}
