//! The Rails names of the model attributes: `table_name`, `primary_key`,
//! `#[validate(length(minimum, maximum))]`, `format(with = "regex")` (Rails
//! `format: { with: /../ }`), and `#[polymorphic]`, with `#[morph_to]` still read as its alias.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "w2r_codes")]
pub struct Code {
    #[primary_key]
    pub code_id: Id<Code>,
    // Two regex rules on one field: each keeps its own compiled pattern.
    #[validate(
        length(minimum = 2, maximum = 8),
        format(with = r"^[a-z]+(-[a-z]+)*$"),
        allow_nil
    )]
    #[validate(format(with = "^[^x]*$", message = "has an x"))]
    pub slug: Option<String>,
}

#[model(table_name = "w2r_posts")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "w2r_pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[morph_to(Post)]
    pub target: PinTarget,
}

fn kinds(error: &Error) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(Code::slug).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

#[tokio::test]
async fn rails_attribute_names() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for ddl in [
        "CREATE TABLE w2r_codes (code_id INTEGER PRIMARY KEY AUTOINCREMENT, slug TEXT)",
        "CREATE TABLE w2r_posts (id INTEGER PRIMARY KEY AUTOINCREMENT)",
        "CREATE TABLE w2r_pins (id INTEGER PRIMARY KEY AUTOINCREMENT, target_id INTEGER NOT NULL, \
         target_type TEXT NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }

    let ok = Code::new()
        .set(Code::slug, "ab-cd")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Code::find(ok.code_id)
            .on(&db)
            .await
            .unwrap()
            .slug
            .as_deref(),
        Some("ab-cd")
    );
    // NULL passes a format rule.
    Code::new().create().on(&db).await.unwrap();

    let bad = Code::new()
        .set(Code::slug, "Ab")
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&bad), vec![ErrorKind::Invalid]);
    let short = Code::new()
        .set(Code::slug, "a")
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&short), vec![ErrorKind::TooShort { count: 2 }]);
    let Error::Validation(errors) = Code::new()
        .set(Code::slug, "xy")
        .create()
        .on(&db)
        .await
        .unwrap_err()
    else {
        panic!("not a validation error");
    };
    assert_eq!(errors.full_messages(), vec!["Slug has an x"]);

    // `#[morph_to]` is the same attribute as `#[polymorphic]`.
    let post = Post::new().create().on(&db).await.unwrap();
    let pin = Pin::new()
        .set(Pin::target, post.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(pin.target, PinTarget::Post(post.id));
}
