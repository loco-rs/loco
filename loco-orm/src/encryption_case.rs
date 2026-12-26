//! `encrypts :name, deterministic: true, ignore_case: true`.
//!
//! Rails keeps two columns: `name` holds the *downcased* value (so an equality query ignores
//! case) and `original_name` holds the value as written, encrypted too. Reading `name` returns
//! the original. Here the two columns are two typed fields, and [`IgnoreCase`] ties them
//! together: [`IgnoreCase::pair`] builds both on write, [`IgnoreCase::read`] picks the value on
//! read, and [`IgnoreCase::query`] is the filter operand.
//!
//! ```
//! # use loco_orm::prelude::*; use loco_orm::{encryption::*, IgnoreCase}; fn enc() -> &'static Encryptor { unimplemented!() }
//! struct NameFolded; // Scheme: DETERMINISTIC = true, DOWNCASE = true
//! # impl Scheme for NameFolded { const DETERMINISTIC: bool = true; const DOWNCASE: bool = true; fn encryptor() -> &'static Encryptor { enc() } }
//! struct NameOriginal; // Scheme: default (random IV)
//! # impl Scheme for NameOriginal { fn encryptor() -> &'static Encryptor { enc() } }
//! type Name = IgnoreCase<NameFolded, NameOriginal>;
//! #[model(table_name = "people")]
//! struct Person { id: Id<Person>, name: Option<Encrypted<NameFolded>>,
//!                 original_name: Option<Encrypted<NameOriginal>> }
//! # fn main() {} fn run(row: Person) {
//! let (name, original_name) = Name::pair("Alice");
//! let found = Person::filter(Person::name.eq(Name::query("ALICE"))); // finds it
//! let shown = Name::read(row.name.as_ref(), row.original_name.as_ref()); // Some("Alice")
//! # }
//! ```

use std::marker::PhantomData;

use crate::encryption::{Encrypted, Scheme};

/// The pair of schemes behind an `ignore_case` attribute: `Folded` is the queryable
/// (deterministic, `DOWNCASE`) column, `Original` the `original_*` sibling.
pub struct IgnoreCase<Folded: Scheme, Original: Scheme>(PhantomData<(Folded, Original)>);

impl<Folded: Scheme, Original: Scheme> IgnoreCase<Folded, Original> {
    /// Compile-time check that the queryable column is the downcased one.
    pub const FOLDED_DOWNCASES: () = assert!(
        Folded::DOWNCASE && Folded::DETERMINISTIC,
        "the folded scheme of an ignore_case attribute must set DETERMINISTIC = true and DOWNCASE = true \
         (Rails: `ignore_case: can only be used with deterministic encryption`)"
    );

    /// Both columns for a write: the downcased one and the one that keeps the case.
    #[must_use]
    pub fn pair(plaintext: &str) -> (Encrypted<Folded>, Encrypted<Original>) {
        let () = Self::FOLDED_DOWNCASES;
        (Encrypted::new(plaintext), Encrypted::new(plaintext))
    }

    /// The operand for an equality filter on the folded column; case does not matter.
    #[must_use]
    pub fn query(plaintext: &str) -> Encrypted<Folded> {
        let () = Self::FOLDED_DOWNCASES;
        Encrypted::new(plaintext)
    }

    /// Every value the folded column may hold for `plaintext` (current and previous schemes),
    /// for `in_list`.
    #[must_use]
    pub fn queries(plaintext: &str) -> Vec<Encrypted<Folded>> {
        let () = Self::FOLDED_DOWNCASES;
        Encrypted::<Folded>::candidates(plaintext)
    }

    /// The attribute's value (Rails' reader of `name`): the original, but the folded column when it holds clear text or
    /// NULL and unencrypted data is supported, for such a row was not written through the pair. A folded value without
    /// an original (a row from before `original_*` existed) reads as it is, where Rails answers nil.
    #[must_use]
    pub fn read(
        folded: Option<&Encrypted<Folded>>,
        original: Option<&Encrypted<Original>>,
    ) -> Option<String> {
        let clear = match folded {
            Some(folded) => folded.read_in_clear(),
            None => Encrypted::<Folded>::reads_clear_text(),
        };
        let original = original.filter(|_| !clear).map(|o| o.0.clone());
        original.or_else(|| folded.map(|f| f.0.clone()))
    }
}
