//! D1918: `unique` records the refused value, as Rails' `errors.details[:email]` does
//! (`{error: :taken, value: "ann@example.com"}`).
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d1918_users")]
pub struct User {
    pub id: Id<User>,
    #[validate(uniqueness)]
    pub email: String,
    #[validate(uniqueness(scope = org))]
    pub handle: String,
    pub org: i64,
}

#[tokio::test]
async fn taken_carries_the_refused_value() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE d1918_users (id INTEGER PRIMARY KEY, email TEXT NOT NULL, handle TEXT NOT NULL, org INTEGER NOT NULL)")
        .run().on(&db)
        .await
        .unwrap();
    User::new()
        .set(User::email, "a@x.io")
        .set(User::handle, "a")
        .set(User::org, 1)
        .create()
        .on(&db)
        .await
        .unwrap();
    let err = User::new()
        .set(User::email, "a@x.io")
        .set(User::handle, "a")
        .set(User::org, 1)
        .create()
        .on(&db)
        .await
        .unwrap_err();
    let Error::Validation(errors) = err else {
        panic!("expected a validation error")
    };
    let details: Vec<_> = errors
        .details_valued()
        .map(|(name, kind, _, value)| (name.to_string(), kind.code(), value.cloned()))
        .collect();
    assert_eq!(
        details,
        [
            ("email".into(), "taken", Some(serde_json::json!("a@x.io"))),
            ("handle".into(), "taken", Some(serde_json::json!("a"))),
        ]
    );
}
