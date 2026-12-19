//! D1039: locale switching for validation messages (Rails `I18n.with_locale`): per-call
//! (`Locales::in_locale`, `translate_in`) and per-scope (`with_locale`), typed catalogues with a
//! fallback chain. SQLite always, Postgres when `ORM_PG_URL` is set. Guide §490.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::{Error, ErrorKind};
use loco_orm::locale::{scoped_locale, with_locale, with_locale_sync, Locales, UnknownLocale};
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "be_loc_pages")]
pub struct Page {
    pub id: Id<Page>,
    #[validate(presence)]
    pub title: String,
    #[validate(uniqueness)]
    pub slug: String,
}

fn locales() -> Locales {
    let es = Messages::new()
        .default_message(&ErrorKind::Taken, "ya está en uso")
        .attribute_message(Page::title, &ErrorKind::Blank, "no puede estar vacío");
    // Mexican Spanish overrides one message and asks `es` for the rest.
    let es_mx = Messages::new().default_message(&ErrorKind::Taken, "ya existe");
    let fr = Messages::new().default_message(&ErrorKind::Taken, "déjà pris");
    Locales::new()
        .locale("en", Messages::new())
        .locale("es", es)
        .locale("es-MX", es_mx)
        .locale("fr", fr)
        .fallback("es-MX", "es")
        .default_locale("en")
}

fn errors(e: &Error) -> loco_orm::error::ValidationErrors {
    match e {
        Error::Validation(v) => v.clone(),
        other => panic!("not a validation error: {other}"),
    }
}

fn texts(v: &loco_orm::error::ValidationErrors) -> Vec<String> {
    v.full_messages()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    Page::new()
        .set(Page::title, "Home")
        .set(Page::slug, "home")
        .create()
        .on(db)
        .await?;
    let taken = errors(
        &Page::new()
            .set(Page::title, "Again")
            .set(Page::slug, "home")
            .create()
            .on(db)
            .await
            .unwrap_err(),
    );
    let blank = errors(
        &Page::new()
            .set(Page::title, "")
            .set(Page::slug, "other")
            .create()
            .on(db)
            .await
            .unwrap_err(),
    );
    let l = locales();

    // Per call: the tag is an argument; the locale in force is not touched.
    assert_eq!(texts(&taken), ["Slug has already been taken"]);
    let es = l.translate_in::<Page>("es", &taken).unwrap();
    assert_eq!(texts(&es), ["Slug ya está en uso"]);
    let es_blank = l.translate_in::<Page>("es", &blank).unwrap();
    assert_eq!(texts(&es_blank), ["Title no puede estar vacío"]);

    // A parent locale answers what the child has no entry for; the child wins where it has one.
    let mx = l.translate_in::<Page>("es-MX", &taken).unwrap();
    assert_eq!(texts(&mx), ["Slug ya existe"]);
    let mx_blank = l.translate_in::<Page>("es-MX", &blank).unwrap();
    assert_eq!(texts(&mx_blank), ["Title no puede estar vacío"]);

    // Per scope: `with_locale` sets the locale for the future, across `.await`s, then restores it.
    assert_eq!(l.current(), "en");
    let inside = with_locale("fr", async {
        tokio::task::yield_now().await;
        assert_eq!(scoped_locale().as_deref(), Some("fr"));
        texts(&l.translate::<Page>(&taken).unwrap())
    })
    .await;
    assert_eq!(inside, ["Slug déjà pris"]);
    assert_eq!(scoped_locale(), None);
    assert_eq!(
        texts(&l.translate::<Page>(&taken).unwrap()),
        ["Slug has already been taken"]
    );

    // Nesting shadows, then restores the outer scope.
    with_locale("es", async {
        with_locale("fr", async { assert_eq!(l.current(), "fr") }).await;
        assert_eq!(l.current(), "es");
    })
    .await;
    with_locale_sync("es", || {
        assert_eq!(
            texts(&l.translate::<Page>(&taken).unwrap()),
            ["Slug ya está en uso"]
        );
    });

    // A scope is the task's own: a concurrent task still sees the default.
    let other = tokio::spawn(async { scoped_locale() });
    let scoped = with_locale("fr", async {
        tokio::task::yield_now().await;
        scoped_locale()
    })
    .await;
    assert_eq!(other.await.unwrap(), None);
    assert_eq!(scoped.as_deref(), Some("fr"));

    // An unknown tag is an error, never the default.
    assert_eq!(
        l.in_locale("de").unwrap_err(),
        UnknownLocale("de".to_owned())
    );
    assert!(with_locale("de", async { l.translate::<Page>(&taken) })
        .await
        .is_err());
    assert!(l.available("es-MX") && !l.available("de"));
    assert_eq!(l.tags(), ["en", "es", "es-MX", "fr"]);

    // A fallback cycle ends where it closes instead of looping.
    let cyc = Locales::new()
        .locale("a", Messages::new().default_message(&ErrorKind::Taken, "A"))
        .locale("b", Messages::new())
        .fallback("a", "b")
        .fallback("b", "a");
    assert_eq!(
        texts(&cyc.translate_in::<Page>("b", &taken).unwrap()),
        ["Slug A"]
    );
    Ok(())
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE be_loc_pages (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     title TEXT NOT NULL, slug TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS be_loc_pages",
    "CREATE TABLE be_loc_pages (id BIGSERIAL PRIMARY KEY, title TEXT NOT NULL, slug TEXT NOT NULL)",
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_locale: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE be_loc_pages")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
