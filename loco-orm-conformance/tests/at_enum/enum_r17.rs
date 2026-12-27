//! `enum_test.rb` rows that were `na(R17)` and have a typed form (D3018): `validate:` on an enum
//! and a value named `id` under a prefix. A name outside the declared variants cannot be built
//! (`from_name` answers `None`), which is where Rails' `validate: { allow_nil: true }` rejects it.
use super::models::*;
use loco_orm::prelude::*;
use loco_orm::types::DbIntEnum;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

/// Rails `validate: true`: the value must be one of the declared ones, nil is not.
fn declared(v: &Validator<'_, ValidatedBook>) {
    if v.get(ValidatedBook::status).is_none() {
        v.error(ValidatedBook::status, "is not included in the list");
    }
}

/// `enum :status, [:proposed, :written], validate: true`: nil (and so an unknown name) is invalid.
#[model(table_name = "books", validate = declared)]
pub struct ValidatedBook {
    pub id: Id<ValidatedBook, i32>,
    pub status: Option<Status1>,
}

/// `enum :status, [:proposed, :written], validate: { allow_nil: true }`.
#[model(table_name = "books")]
pub struct NilOkBook {
    pub id: Id<NilOkBook, i32>,
    pub status: Option<Status1>,
}

/// `enum :status_1, [:id], prefix: true` and `enum :status_2, [:id], suffix: true`.
#[db_enum(
    int,
    on(IdBook::status_1, prefix = true),
    on(IdBook::status_2, suffix = true)
)]
pub enum StatusWithId {
    Id = 0,
}

/// The class of the two enums.
#[model(table_name = "books")]
pub struct IdBook {
    pub id: Id<IdBook, i32>,
    pub status_1: Option<StatusWithId>,
    pub status_2: Option<StatusWithId>,
}

#[tokio::test]
async fn enum__test_validation_with_validate_true_option() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let named = |n: &str| ValidatedBook::new().set(ValidatedBook::status, Status1::from_name(n));
    check("L323", &named("proposed").validate().is_ok());
    check("L326", &named("written").validate().is_ok());
    check("L329", &ValidatedBook::new().validate().is_err());
    check("L332", &named("unknown").validate().is_err());
}

#[tokio::test]
async fn enum__test_validation_with_validate_hash_option() {
    let _cx = Cx::new(&[]).await;
    // `klass.new(status: text).valid?`: a text that names no variant is the `inclusion` error of the column.
    let valid = |text: Option<&str>| {
        loco_orm::validate::enum_label::<Status1>(text).is_ok_and(|status| {
            NilOkBook::new()
                .set(NilOkBook::status, status)
                .validate()
                .is_ok()
        })
    };
    check("L342", &valid(Some("proposed")));
    check("L345", &valid(Some("written")));
    check("L348", &valid(None));
    check("L351", &!valid(Some("unknown")));
}

#[tokio::test]
async fn enum__test_can_use_id_as_a_value_with_a_prefix_or_suffix() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // Declaring them compiled, and `id` is part of a longer name in each: `IdBook::id` stays the
    // column.
    let _ = (IdBook::status_1_id(), IdBook::id_status_2());
    let _ = (IdBook::is_status_1_id, IdBook::is_id_status_2, IdBook::id);
    check_holds("L573", StatusWithId::from_int(0).is_some());
}
