//! The guide's models and its doctests: every `rust` block of a page compiles against [`bookstore`]
//! (`cargo test -p loco-orm --doc --all-features`). Not in the published crate.

pub mod bookstore;

#[cfg(doctest)]
#[doc = include_str!("../docs/guide/basics.md")]
pub mod basics_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/querying.md")]
pub mod querying_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/associations.md")]
pub mod associations_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/migrations.md")]
pub mod migrations_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/fixtures.md")]
pub mod fixtures_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/encryption.md")]
pub mod encryption_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/differences.md")]
pub mod differences_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/associations-loading.md")]
pub mod associations_loading_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/writes.md")]
pub mod writes_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/callbacks-and-validations.md")]
pub mod callbacks_and_validations_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/models-and-types.md")]
pub mod models_and_types_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/pg-types.md")]
pub mod pg_types_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/guide/connections-and-schema.md")]
pub mod connections_and_schema_page {}
#[cfg(doctest)]
#[doc = include_str!("../docs/differential-tests.md")]
pub mod differential_tests_page {}
