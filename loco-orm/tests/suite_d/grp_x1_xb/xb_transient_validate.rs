//! A `#[transient]` attribute's rules run on a changeset's `validate()` (Rails `valid?` after
//! `pet.nickname = ""`), and the failure is filed under the attribute's own name (D2102).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;

#[model(table_name = "xb_tv_pets")]
pub struct TvPet {
    pub id: Id<TvPet>,
    #[validate(length(minimum = 1))]
    pub name: String,
    #[transient]
    #[validate(length(minimum = 1))]
    pub nickname: String,
}

#[tokio::test]
async fn transient_rules_run_on_a_changeset() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    loco_orm::raw::execute("create table xb_tv_pets (id integer primary key, name text not null)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let pet = TvPet::new()
        .set(TvPet::name, "a")
        .set(TvPet::nickname, "n")
        .create()
        .on(&db)
        .await
        .unwrap();
    let errors = pet
        .clone()
        .change()
        .set(TvPet::nickname, "")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.full_messages(),
        ["Nickname is too short (minimum is 1 character)"]
    );
    assert!(pet
        .clone()
        .change()
        .set(TvPet::nickname, "Fancy")
        .validate()
        .is_ok());
    assert!(pet.change().set(TvPet::name, "").validate().is_err());
}
