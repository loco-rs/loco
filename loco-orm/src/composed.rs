//! Value objects stored across columns (Rails `composed_of`, D162).
//!
//! A value object (`Address { street, city, country }`) implements [`Composed`] for the model
//! that stores it: three conditions-and-one-reader that say which columns hold it. Rails'
//! `Customer.where(address: addr)` is then `Customer::query().where_composed(&addr)`: one
//! equality per mapped column, `AND`ed. The mapping is written once, in Rust types, so a
//! column that does not exist does not compile.

use crate::expr::Cond;
use crate::model::Model;
use crate::query::Query;

/// A value object `Self` that model `M` stores across one or more columns.
pub trait Composed<M: Model>: Sized {
    /// Every mapped column equals the matching part of `self`.
    fn matches(&self) -> Cond<M>;
    /// Every mapped column is `NULL` (Rails `where(address: nil)`).
    fn blank() -> Cond<M>;
    /// The value stored in `row`; `None` when every mapped column is `NULL` and the
    /// object allows nil (Rails `allow_nil: true`).
    fn compose(row: &M) -> Option<Self>;
}

impl<M: Model, L> Query<M, M, L> {
    /// Keep the rows storing `value` (Rails `where(address: address)`).
    #[must_use]
    pub fn where_composed<C: Composed<M>>(self, value: &C) -> Self {
        self.filter(value.matches())
    }

    /// Keep the rows storing any of `values` (Rails `where(address: [a, b])`); an empty
    /// list matches nothing.
    #[must_use]
    pub fn where_composed_in<'a, C, I>(self, values: I) -> Self
    where
        C: Composed<M> + 'a,
        I: IntoIterator<Item = &'a C>,
    {
        self.filter(Cond::any_of(values.into_iter().map(Composed::matches)))
    }

    /// Keep the rows whose mapped columns are all `NULL` (Rails `where(address: nil)`).
    #[must_use]
    pub fn where_composed_blank<C: Composed<M>>(self) -> Self {
        self.filter(C::blank())
    }
}
