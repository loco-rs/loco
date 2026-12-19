//! `xml` queries: `xpath`, `xpath_exists`, `xml_is_well_formed` (D1610). PostgreSQL only;
//! SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Xml;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1610_docs")]
pub struct Doc {
    pub id: Id<Doc>,
    pub name: String,
    pub body: Option<Xml>,
    pub raw: Option<String>,
}

#[test]
fn sql_snapshots() -> Result<()> {
    let cases: [(&str, Query<Doc>, &str); 3] = [
        (
            "exists",
            Doc::query().filter(Doc::body.xpath_exists("/a/b")),
            r#"xpath_exists('/a/b', "d1610_docs"."body")"#,
        ),
        (
            "well_formed",
            Doc::query().filter(Doc::raw.is_well_formed_xml()),
            r#"xml_is_well_formed("d1610_docs"."raw")"#,
        ),
        (
            "xpath",
            Doc::query().filter(Doc::body.xpath("/a").is_not_null()),
            r#"xpath('/a', "d1610_docs"."body")"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q.clone().select(Doc::id).to_sql(Dialect::Postgres)?;
        // Bound text may render as a placeholder; accept either spelling.
        let ok =
            pg.contains(want) || pg.contains(&want.replace("'/a/b'", "$1").replace("'/a'", "$1"));
        assert!(ok, "{name}: {pg}");
        assert!(
            q.select(Doc::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
    Ok(())
}

#[tokio::test]
async fn xml_ops() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1610_xml_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1610_docs")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1610_docs (id bigserial PRIMARY KEY, name text NOT NULL, body xml, raw text)",
    )
    .run().on(&db)
    .await?;
    Doc::new()
        .set(Doc::name, "a")
        .set(Doc::body, Xml::new("<a><b>one</b><b>two</b></a>"))
        .set(Doc::raw, "<a/>".to_owned())
        .create()
        .on(&db)
        .await?;
    Doc::new()
        .set(Doc::name, "c")
        .set(Doc::body, Xml::new("<c><d/></c>"))
        .set(Doc::raw, "<a>".to_owned())
        .create()
        .on(&db)
        .await?;

    let has_b = Doc::query()
        .filter(Doc::body.xpath_exists("/a/b"))
        .all()
        .on(&db)
        .await?;
    assert_eq!(has_b.len(), 1);
    assert_eq!(has_b[0].name, "a");
    let ok = Doc::query()
        .filter(Doc::raw.is_well_formed_xml())
        .all()
        .on(&db)
        .await?;
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].name, "a");

    let nodes: (Option<Vec<Xml>>,) = Doc::query()
        .filter(Doc::name.eq("a".to_owned()))
        .select((Doc::body.xpath("/a/b"),))
        .one()
        .on(&db)
        .await?;
    let got: Vec<String> = nodes.0.unwrap().into_iter().map(|x| x.0).collect();
    assert_eq!(got, ["<b>one</b>", "<b>two</b>"]);
    Ok(())
}
