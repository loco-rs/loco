//! Rails `valid?` on a new record runs only the declared rules: a NOT NULL column left unset
//! is not `blank` there (the insert is what refuses it), and it does not hide the declared
//! rules' errors from `validate_with`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "vur_members")]
pub struct Member {
    pub id: Id<Member>,
    #[validate(length(minimum = 3))]
    pub name: String,
    pub email: String,
    #[validate(inclusion = ["admin".to_string(), "user".to_string()])]
    pub role: String,
}

#[tokio::test]
async fn unset_required_column_is_not_a_validation_error() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE vur_members (id integer PRIMARY KEY, name text NOT NULL, \
         email text NOT NULL, role text NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    let bad = Member::new()
        .set(Member::name, "ab")
        .set(Member::role, "boss");
    let errors = bad.validate().unwrap_err();
    assert!(errors.kinds_on(Member::email).next().is_none());
    assert_eq!(errors.kinds_on(Member::role).count(), 1);
    assert_eq!(errors.kinds_on(Member::name).count(), 1);
    let Err(Error::Validation(with)) = bad.validate_with().on(&db).await else {
        panic!("expected the declared rules to fail");
    };
    assert_eq!(with.len(), errors.len());
    assert!(with.kinds_on(Member::email).next().is_none());

    let good = Member::new()
        .set(Member::name, "carol")
        .set(Member::role, "user");
    assert!(good.validate().is_ok());
    assert!(good.validate_with().on(&db).await.is_ok());
    let Err(Error::Validation(at_create)) = good.create().on(&db).await else {
        panic!("the unset column still stops the insert");
    };
    let blank: Vec<_> = at_create.kinds_on(Member::email).cloned().collect();
    assert_eq!(blank, [ErrorKind::Blank]);
    Ok(())
}
