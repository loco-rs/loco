//! Collectors of a compiled statement (Rails `Arel::Collectors`): the SQL text, the bound values,
//! both at once, and the text with the values quoted into it.
//!
//! A statement compiles to text and binds together (`to_sql_with_binds`); these types are what
//! Rails' `SQLString`, `Bind`, `Composite` and `SubstituteBinds` give a caller of the visitor: one
//! collector per kind of output, and a `retryable` flag a composite hands to each of its parts.

/// Rails `Collectors::SQLString`: the statement text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SqlString {
    /// The statement text, placeholders as written.
    pub sql: String,
    /// Whether the statement may be retried after a connection error (Rails `retryable`).
    pub retryable: bool,
}

/// Rails `Collectors::Bind`: the values bound to the placeholders, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindCollector<V> {
    /// The bound values.
    pub binds: Vec<V>,
    /// Whether the statement may be retried after a connection error (Rails `retryable`).
    pub retryable: bool,
}

impl<V> Default for BindCollector<V> {
    fn default() -> Self {
        Self {
            binds: Vec::new(),
            retryable: false,
        }
    }
}

/// Rails `Collectors::Composite`: two collectors fed by one compilation. Setting `retryable`
/// sets it on both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composite<A, B> {
    /// The left collector (Rails passes the SQL string collector).
    pub left: A,
    /// The right collector (the bind collector).
    pub right: B,
}

/// A collector that carries the `retryable` flag.
pub trait Retryable {
    /// Set the flag.
    fn set_retryable(&mut self, retryable: bool);
    /// The flag.
    fn retryable(&self) -> bool;
}

impl Retryable for SqlString {
    fn set_retryable(&mut self, retryable: bool) {
        self.retryable = retryable;
    }
    fn retryable(&self) -> bool {
        self.retryable
    }
}

impl<V> Retryable for BindCollector<V> {
    fn set_retryable(&mut self, retryable: bool) {
        self.retryable = retryable;
    }
    fn retryable(&self) -> bool {
        self.retryable
    }
}

impl<A: Retryable, B: Retryable> Retryable for Composite<A, B> {
    fn set_retryable(&mut self, retryable: bool) {
        self.left.set_retryable(retryable);
        self.right.set_retryable(retryable);
    }
    fn retryable(&self) -> bool {
        self.left.retryable() && self.right.retryable()
    }
}

impl<A, B> Composite<A, B> {
    /// Collect into two collectors.
    pub const fn new(left: A, right: B) -> Self {
        Self { left, right }
    }
}

/// Rails `Collectors::SubstituteBinds`: the statement text with each placeholder (`?` or `$n`,
/// outside quotes) replaced by what `quote` makes of its value. Rails delegates the quoting to the
/// caller's quoter; so does this.
#[must_use]
pub fn substitute_binds<V>(sql: &str, binds: &[V], quote: impl Fn(&V) -> String) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut next = 0;
    let mut chars = sql.chars().peekable();
    let mut quoted: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quoted {
            out.push(c);
            if c == q {
                quoted = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => {
                quoted = Some(c);
                out.push(c);
            }
            '?' => {
                if let Some(v) = binds.get(next) {
                    out.push_str(&quote(v));
                }
                next += 1;
            }
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                let mut n = String::new();
                while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                    n.push(d);
                    chars.next();
                }
                let index = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                if let Some(v) = binds.get(index) {
                    out.push_str(&quote(v));
                }
            }
            _ => out.push(c),
        }
    }
    out
}
