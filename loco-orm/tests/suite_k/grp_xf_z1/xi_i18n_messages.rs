//! Message catalogs the way Rails' I18n reads them (D2800, corpus app `i18nerr`): `%{value}` and `%{model}` in a
//! message, interpolation of a rule's own `message`, `errors.format` and (with `customize_full_message`) the model and
//! attribute formats, plural model names, `lookup_ancestors` for messages, `errors.attributes.<attr>.<kind>`,
//! `%{errors}` in `record_invalid`, and a list of string literals for `inclusion`. SQLite always, Postgres when
//! `ORM_PG_URL` is set (the last check writes a row through the connection).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ErrorKind;
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum(text)]
pub enum Kind {
    #[stored("Featured")]
    Featured,
}

#[model(table_name = "xi_i18n_posts", sti(column = kind))]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, length(minimum = 3, maximum = 10))]
    pub title: Option<String>,
    #[validate(numericality(greater_than = 0))]
    pub qty: Option<i32>,
    #[validate(inclusion = ["draft", "live"])]
    pub status: Option<String>,
    pub kind: Option<Kind>,
}

#[model(table_name = "xi_i18n_posts", sti(column = kind, kinds = [Kind::Featured]))]
pub struct Featured {
    pub id: Id<Featured>,
    #[validate(presence)]
    pub title: Option<String>,
    pub qty: Option<i32>,
    pub status: Option<String>,
    pub kind: Kind,
}

#[model(table_name = "xi_i18n_memos")]
pub struct Memo {
    pub id: Id<Memo>,
    #[validate(length(minimum = 3, message = "%{attribute} is under %{count}"))]
    pub title: Option<String>,
}

fn bad() -> loco_orm::error::ValidationErrors {
    Post::new()
        .set(Post::title, "")
        .set(Post::qty, 0)
        .set(Post::status, "x")
        .validate()
        .unwrap_err()
}

fn full(m: &Messages, e: &loco_orm::error::ValidationErrors) -> Vec<String> {
    m.full_messages::<Post>(&m.translate::<Post>(e))
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }

    // `%{value}`, `%{model}` and `%{attribute}` of a record-wide message.
    let m = Messages::new()
        .message(
            &ErrorKind::TooShort { count: 0 },
            "%{attribute} of %{model} needs %{count}+ (got %{value})",
        )
        .message(&ErrorKind::Inclusion, "%{value} is not a %{attribute}")
        .model_name::<Post>("Article");
    let e = Post::new()
        .set(Post::title, "ab")
        .set(Post::qty, 1)
        .set(Post::status, "x")
        .validate()
        .unwrap_err();
    assert_eq!(
        m.translate::<Post>(&e)
            .details()
            .map(|(_, _, t)| t.to_owned())
            .collect::<Vec<_>>(),
        ["Title of Article needs 3+ (got ab)", "x is not a Status"]
    );

    // A rule's own `message` is interpolated too (Rails passes it through I18n with the same options).
    let e = Memo::new().set(Memo::title, "a").validate().unwrap_err();
    assert_eq!(
        Messages::new()
            .translate::<Memo>(&e)
            .details()
            .next()
            .unwrap()
            .2,
        "Title is under 3"
    );

    // `errors.format` always; the model's and the attribute's only with `customize_full_message`.
    let global = Messages::new().format("%{message} (%{attribute})");
    let formats = global
        .clone()
        .model_format::<Post>("%{attribute}: %{message}")
        .attribute_format(Post::title, "!! %{message}");
    assert_eq!(full(&global, &bad())[0], "can't be blank (Title)");
    assert_eq!(full(&formats, &bad())[0], "can't be blank (Title)");
    let on = formats.customize_full_message();
    assert_eq!(
        full(&on, &bad())[..2],
        [
            "!! can't be blank",
            "!! is too short (minimum is 3 characters)"
        ]
    );
    assert_eq!(full(&on, &bad())[2], "Qty: must be greater than 0");
    assert_eq!(
        full(&Messages::new(), &bad())[3],
        "Status is not included in the list"
    );

    // `model_name.human(count:)` with `one` / `other`; `lookup_ancestors` for names and messages.
    let m = Messages::new()
        .model_name_forms::<Post>("Article", "Articles")
        .attribute_message(Post::title, &ErrorKind::Blank, "(post) empty")
        .inherits::<Featured, Post>();
    assert_eq!(
        [1, 2, 0].map(|n| m.human_model_name_count::<Post>(n)),
        ["Article", "Articles", "Articles"]
    );
    assert_eq!(m.human_model_name::<Featured>(), "Article");
    let e = Featured::new()
        .set(Featured::title, "")
        .validate()
        .unwrap_err();
    assert_eq!(
        m.translate::<Featured>(&e).details().next().unwrap().2,
        "(post) empty"
    );

    // Scope order: attribute, model, `activerecord.errors.messages`, `errors.attributes`, `errors.messages`.
    let k = ErrorKind::Blank;
    let title = |m: &Messages| {
        m.translate::<Post>(
            &Post::new()
                .set(Post::title, "")
                .set(Post::qty, 1)
                .set(Post::status, "live")
                .validate()
                .unwrap_err(),
        )
        .details()
        .next()
        .unwrap()
        .2
        .to_owned()
    };
    let all = Messages::new()
        .default_message(&k, "E")
        .global_attribute_message(Post::title, &k, "G");
    assert_eq!(title(&all), "G");
    assert_eq!(title(&all.clone().message(&k, "A")), "A");
    assert_eq!(title(&Messages::new().default_message(&k, "E")), "E");

    // `%{errors}` of `record_invalid`, written under the catalog's formats.
    let m = Messages::new()
        .record_invalid("Not saved: %{errors}")
        .attribute_name(Post::title, "Headline");
    let t = m.translate::<Post>(
        &Post::new()
            .set(Post::title, "")
            .set(Post::qty, 1)
            .set(Post::status, "live")
            .validate()
            .unwrap_err(),
    );
    assert_eq!(
        m.record_invalid_message_of::<Post>(&t),
        "Not saved: Headline can't be blank, Headline is too short (minimum is 3 characters)"
    );

    // A write that fails still hands the errors to the catalog.
    let Err(Error::Validation(e)) = Post::new()
        .set(Post::title, "")
        .set(Post::qty, 0)
        .set(Post::status, "x")
        .create()
        .on(db)
        .await
    else {
        panic!("invalid");
    };
    assert_eq!(e.len(), 4);
    assert!(raw::execute("SELECT 1").run().on(db).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_i18n_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, qty INTEGER, status TEXT, kind TEXT)",
            "CREATE TABLE xi_i18n_memos (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_i18n_messages: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_i18n_posts",
            "DROP TABLE IF EXISTS xi_i18n_memos",
            "CREATE TABLE xi_i18n_posts (id bigserial PRIMARY KEY, title text, qty integer, status text, kind text)",
            "CREATE TABLE xi_i18n_memos (id bigserial PRIMARY KEY, title text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE xi_i18n_posts")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE xi_i18n_memos")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
