// sea-orm writes `pub enum Relation {}` for tables with no relations, and
// `cargo loco db entities` rewrites these files, so the allow lives here.
// `unknown_lints` keeps toolchains older than the `empty_enums` lint quiet.
#[allow(unknown_lints, clippy::empty_enums)]
pub mod _entities;
pub mod comments;
pub mod post_tags;
pub mod posts;
pub mod tags;
pub mod users;
pub mod validation;
