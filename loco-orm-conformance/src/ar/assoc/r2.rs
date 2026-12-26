//! Unit R2 (D171): models of the relation ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `developers` with the aliased stamp columns of `Developer` (`created_at`/`updated_at` are
/// `legacy_created_at`/`legacy_updated_at`, `created_on`/`updated_on` the other pair), the
/// updated ones managed so `touch_all` writes them.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(
    table_name = "developers",
    alias_attribute(updated_at = "legacy_updated_at")
)]
pub struct TouchDeveloper {
    pub id: Id<TouchDeveloper>,
    pub name: Option<String>,
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(TouchDeveloper);
