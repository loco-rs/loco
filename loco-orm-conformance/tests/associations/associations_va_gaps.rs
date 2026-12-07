//! Unit VA (D221): validation rows of the associations area that wait on a framework feature.
//! Each is a stub with its slug in `GAPS-PP.md`.

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn associations__nested_error__test_index_in_association_order() {
    if gap("nested-error-objects") {
        return;
    }
    unreachable!("known gap: nested-error-objects");
}

#[tokio::test]
async fn associations__nested_error__test_index_in_nested_attributes_order() {
    if gap("nested-error-objects") {
        return;
    }
    unreachable!("known gap: nested-error-objects");
}

#[tokio::test]
async fn associations__nested_error__test_index_unaffected_by_reject_if() {
    if gap("nested-error-objects") {
        return;
    }
    unreachable!("known gap: nested-error-objects");
}

#[tokio::test]
async fn associations__nested_error__test_no_index_when_singular_association() {
    if gap("nested-error-objects") {
        return;
    }
    unreachable!("known gap: nested-error-objects");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_is_nil() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_has_not_changed_and_belongs_to_required_validates_foreign_key_is_set() {
    if gap("belongs-to-required-fk") {
        return;
    }
    unreachable!("known gap: belongs-to-required-fk");
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_error_with_locale() {
    // Rails L292: `Messages` renames an attribute in validation messages only; the restrict
    // error is `Error::Restricted`, which takes no catalog.
    if gap("i18n-restrict-attribute-name") {
        return;
    }
    unreachable!("known gap: i18n-restrict-attribute-name");
}
