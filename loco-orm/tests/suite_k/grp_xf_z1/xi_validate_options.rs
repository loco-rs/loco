//! `allow_nil`, `allow_blank` and `strict` beside the rules of a field (D2805, corpus app `validatesx3`): Rails'
//! `validates :a, length: { minimum: 3 }, allow_blank: true, strict: true`. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_vo_members")]
pub struct Member {
    pub id: Id<Member>,
    #[validate(length(minimum = 3), allow_nil)]
    pub name: Option<String>,
    #[validate(length(minimum = 3), allow_blank)]
    pub nick: Option<String>,
    #[validate(presence, strict)]
    pub code: Option<String>,
    #[validate(uniqueness, allow_blank)]
    pub email: Option<String>,
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn s(v: &str) -> Option<String> {
    Some(v.to_owned())
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for st in ddl {
        raw::execute(st).run().on(db).await?;
    }
    let ok = || Member::new().set(Member::code, "c");
    // allow_nil: NULL passes; "" and " " are checked.
    assert!(ok().validate().is_ok());
    assert!(ok().set(Member::name, None::<String>).validate().is_ok());
    assert!(ok().set(Member::name, s("")).validate().is_err());
    assert!(ok().set(Member::name, s("ab")).validate().is_err());
    assert!(ok().set(Member::name, s("abc")).validate().is_ok());
    // allow_blank: NULL, "" and whitespace pass; a short value fails.
    for blank in [None, s(""), s("  ")] {
        assert!(ok().set(Member::nick, blank).validate().is_ok());
    }
    assert!(ok().set(Member::nick, s("ab")).validate().is_err());

    // strict: the failure is raised, as the full message of the first strict failure.
    let errors = Member::new().validate().unwrap_err();
    assert_eq!(
        errors.strict_failure().as_deref(),
        Some("Code can't be blank")
    );
    let Err(Error::StrictValidation { message, .. }) = Member::new().create().on(db).await else {
        panic!("a blank strict field raises");
    };
    assert_eq!(message, "Code can't be blank");
    assert_eq!(Member::query().count().on(db).await?, 0);
    // A failing rule that is not strict is collected as before.
    let errors = ok().set(Member::nick, s("ab")).validate().unwrap_err();
    assert!(errors.strict_failure().is_none());

    // allow_blank on `unique`: a blank email is never a duplicate.
    ok().set(Member::email, s("a@x.io")).create().on(db).await?;
    assert!(ok()
        .set(Member::email, s("a@x.io"))
        .validate_with()
        .on(db)
        .await
        .is_err());
    ok().set(Member::email, s("")).create().on(db).await?;
    assert!(ok()
        .set(Member::email, s(""))
        .validate_with()
        .on(db)
        .await
        .is_ok());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &["CREATE TABLE xi_vo_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, nick TEXT, code TEXT, email TEXT)"]).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_validate_options: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &["DROP TABLE IF EXISTS xi_vo_members", "CREATE TABLE xi_vo_members (id bigserial PRIMARY KEY, name text, nick text, code text, email text)"]).await?;
    raw::execute("DROP TABLE xi_vo_members")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
