//! Full-text search (D1603): `to_tsvector`, the `to_tsquery` family, `@@`, `ts_rank`,
//! `setweight`, tsvector and tsquery columns. PostgreSQL only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{
    phraseto_tsquery, plainto_tsquery, to_tsquery, to_tsvector, websearch_to_tsquery, TsQuery,
    TsQueryOps, Tsvector, TsvectorMore, TsvectorOps, Weight,
};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1603_articles")]
pub struct Article {
    pub id: Id<Article>,
    pub title: String,
    pub body: String,
    pub doc: Option<Tsvector>,
    pub saved: Option<TsQuery>,
}

#[test]
fn sql_snapshots() {
    let sql = |q: Query<Article>, d| q.select(Article::id).to_sql(d);
    let cases: [(&str, Query<Article>, &str); 4] = [
        (
            "match",
            Article::query().filter(
                to_tsvector("english", Article::body).matches(to_tsquery("english", "cat & dog")),
            ),
            r#"WHERE to_tsvector(CAST($1 AS regconfig), "d1603_articles"."body") @@ to_tsquery(CAST($2 AS regconfig), $3)"#,
        ),
        (
            "stored column",
            Article::query().filter(Article::doc.matches(plainto_tsquery("simple", "a b"))),
            r#"WHERE "d1603_articles"."doc" @@ plainto_tsquery(CAST($1 AS regconfig), $2)"#,
        ),
        (
            "and",
            Article::query().filter(
                Article::doc.matches(
                    websearch_to_tsquery("english", "x").and(phraseto_tsquery("english", "y z")),
                ),
            ),
            "websearch_to_tsquery(CAST($1 AS regconfig), $2) && phraseto_tsquery(CAST($3 AS regconfig), $4)",
        ),
        (
            "weight",
            Article::query().filter(
                Article::doc
                    .set_weight(Weight::A)
                    .matches(to_tsquery("simple", "a")),
            ),
            r#"setweight("d1603_articles"."doc", 'A')"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = sql(q.clone(), Dialect::Postgres).unwrap();
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            sql(q, Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
}

async fn names(q: Query<Article>, db: &Db) -> Result<Vec<String>> {
    Ok(q.all().on(db).await?.into_iter().map(|a| a.title).collect())
}

#[tokio::test]
async fn full_text_search() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1603_fulltext: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1603_articles")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1603_articles (id bigserial PRIMARY KEY, title text NOT NULL, \
         body text NOT NULL, doc tsvector, saved tsquery)",
    )
    .run()
    .on(&db)
    .await?;
    for (title, body) in [
        ("cats", "The cat sat with the dog on the mat"),
        ("dogs", "Dogs chase cats; a dog never rests"),
        ("birds", "Birds sing at dawn"),
    ] {
        Article::new()
            .set(Article::title, title)
            .set(Article::body, body)
            .create()
            .on(&db)
            .await?;
    }

    // Matching over an expression, with stemming: "cats" finds "cat", "dogs" finds "dog".
    let both = names(
        Article::query()
            .filter(
                to_tsvector("english", Article::body).matches(to_tsquery("english", "cats & dogs")),
            )
            .order(Article::title),
        &db,
    )
    .await?;
    assert_eq!(both, ["cats", "dogs"]);
    let either = names(
        Article::query()
            .filter(
                to_tsvector("english", Article::body).matches(to_tsquery("english", "mat | dawn")),
            )
            .order(Article::title),
        &db,
    )
    .await?;
    assert_eq!(either, ["birds", "cats"]);
    let not_dog = names(
        Article::query()
            .filter(
                to_tsvector("english", Article::body).matches(to_tsquery("english", "cat & !mat")),
            )
            .order(Article::title),
        &db,
    )
    .await?;
    assert_eq!(not_dog, ["dogs"]);

    // The query builders.
    let phrase = names(
        Article::query().filter(
            to_tsvector("english", Article::body)
                .matches(phraseto_tsquery("english", "sing at dawn")),
        ),
        &db,
    )
    .await?;
    assert_eq!(phrase, ["birds"]);
    let web = names(
        Article::query()
            .filter(
                to_tsvector("english", Article::body)
                    .matches(websearch_to_tsquery("english", "cat -mat")),
            )
            .order(Article::title),
        &db,
    )
    .await?;
    assert_eq!(web, ["dogs"]);
    let plain = names(
        Article::query().filter(
            to_tsvector("english", Article::body).matches(plainto_tsquery("english", "dog mat")),
        ),
        &db,
    )
    .await?;
    assert_eq!(plain, ["cats"]);

    // Rank orders the best match first.
    let ranked: Vec<(String, f64)> = Article::query()
        .filter(to_tsvector("english", Article::body).matches(to_tsquery("english", "dog")))
        .select((
            Article::title,
            to_tsvector("english", Article::body).rank(to_tsquery("english", "dog")),
        ))
        .order(
            to_tsvector("english", Article::body)
                .rank(to_tsquery("english", "dog"))
                .desc(),
        )
        .all()
        .on(&db)
        .await?;
    assert_eq!(ranked.len(), 2);
    assert!(ranked[0].1 >= ranked[1].1);

    // A stored document column, built by the database and read back as text.
    raw::execute("UPDATE d1603_articles SET doc = to_tsvector('english', body)")
        .run()
        .on(&db)
        .await?;
    let stored = names(
        Article::query()
            .filter(Article::doc.matches(to_tsquery("english", "dawn")))
            .order(Article::title),
        &db,
    )
    .await?;
    assert_eq!(stored, ["birds"]);
    let birds = Article::query()
        .filter(Article::title.eq("birds"))
        .first()
        .on(&db)
        .await?
        .unwrap();
    assert_eq!(birds.doc, Some(Tsvector::new("'bird':1 'dawn':4 'sing':2")));
    // Weights and concatenation.
    let weighted: Vec<(Option<Tsvector>,)> = Article::query()
        .filter(Article::title.eq("birds"))
        .select((Article::doc.set_weight(Weight::A).strip(),))
        .all()
        .on(&db)
        .await?;
    assert_eq!(weighted[0].0, Some(Tsvector::new("'bird' 'dawn' 'sing'")));
    let w = Article::query()
        .filter(Article::title.eq("birds"))
        .select((Article::doc.set_weight(Weight::A),))
        .all()
        .on(&db)
        .await?;
    assert_eq!(w[0].0, Some(Tsvector::new("'bird':1A 'dawn':4A 'sing':2A")));
    let count = Article::query()
        .filter(Article::title.eq("birds"))
        .select((Article::doc.lexeme_count(),))
        .all()
        .on(&db)
        .await?;
    assert_eq!(count[0].0, Some(3));

    // A tsquery column round trips (binary read back as text) and combines.
    let cat = Article::query()
        .filter(Article::title.eq("cats"))
        .first()
        .on(&db)
        .await?
        .unwrap();
    for text in [
        "'a' & 'b'",
        "'a' | 'b' & 'c'",
        "!'a'",
        "'a':*A",
        "'a' <-> 'b'",
        "'a' <3> 'b'",
        "( 'a' | 'b' ) & 'c'",
    ] {
        let saved = cat
            .clone()
            .change()
            .set(Article::saved, TsQuery::new(text))
            .update()
            .on(&db)
            .await?;
        let back = Article::find(saved.id).on(&db).await?.saved.unwrap();
        let server: (String,) =
            raw::query::<(String,)>("SELECT saved::text FROM d1603_articles WHERE id = $1")
                .bind(saved.id)
                .one()
                .on(&db)
                .await?;
        assert_eq!(back.as_str(), server.0, "round trip of {text}");
    }
    let combined: Vec<(Option<TsQuery>,)> = Article::query()
        .filter(Article::title.eq("cats"))
        .select((Article::saved.and(to_tsquery("simple", "z")),))
        .all()
        .on(&db)
        .await?;
    assert!(combined[0].0.as_ref().unwrap().as_str().contains("'z'"));
    let negated: Vec<(Option<TsQuery>,)> = Article::query()
        .filter(Article::title.eq("cats"))
        .select((Article::saved.negate(),))
        .all()
        .on(&db)
        .await?;
    assert!(negated[0].0.as_ref().unwrap().as_str().starts_with('!'));
    Ok(())
}
