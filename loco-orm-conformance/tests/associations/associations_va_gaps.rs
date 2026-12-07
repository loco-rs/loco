//! Unit VA (D221): validation rows of the associations area that wait on a framework feature.
//! Each is a stub with its slug in `GAPS-PP.md`.

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

macro_rules! gap_row {
    ($name:ident, $slug:literal) => {
        #[tokio::test]
        async fn $name() {
            if gap($slug) {
                return;
            }
            unreachable!(concat!("known gap: ", $slug));
        }
    };
}

gap_row!(
    associations__nested_error__test_index_in_association_order,
    "nested-error-objects"
);
gap_row!(
    associations__nested_error__test_index_in_nested_attributes_order,
    "nested-error-objects"
);
gap_row!(
    associations__nested_error__test_index_unaffected_by_reject_if,
    "nested-error-objects"
);
gap_row!(
    associations__nested_error__test_no_index_when_singular_association,
    "nested-error-objects"
);
gap_row!(
    associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_is_nil,
    "persistence-composite-key"
);
gap_row!(
    associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_has_not_changed_and_belongs_to_required_validates_foreign_key_is_set,
    "belongs-to-required-fk"
);
