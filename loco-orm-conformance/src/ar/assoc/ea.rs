//! Unit EA (D525-D529): models of the aliased eager-load and group-by-association ports.
//!
//! - `AuthorAddressesAuthors` is `author_addresses` read a second time, under the name Rails
//!   gives the second path of `Post.includes(author: :author_address, authors: :author_address)`.
#![allow(missing_docs)]

use super::j1::AuthorAddress;

loco_orm::alias!(
    /// Rails' `author_addresses_authors`: the second read of `author_addresses`.
    pub AuthorAddressesAuthors = AuthorAddress as "author_addresses_authors"
);
