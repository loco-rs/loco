//! The `annotate` notes of the scopes along a `through` (Rails 8.1): a preload writes a link's own
//! note and the relation's on each statement, a joined read the relation's alone, a join none.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::query_assertions::capture_queries;
use loco_orm::{raw, Dialect};

#[model(table_name = "tn_pirates")]
#[has_many(noted: Tre, scope = |q| q.annotate("mid"))]
#[has_many(noted_ests: Est, through = noted, source = ests)]
#[has_many(own_ests: Est, through = noted, source = ests, scope = |q| q.annotate("own"))]
#[has_many(src_ests: Est, through = noted, source = sests)]
#[has_many(all3: Est, through = noted, source = sests, scope = |q| q.annotate("own"))]
#[has_many(dj: Est, through = noted, source = sests, scope = |q| q.annotate("own"), disable_joins)]
pub struct Pirate {
    pub id: Id<Pirate>,
}

#[model(table_name = "tn_tres")]
#[belongs_to(pirate: Pirate)]
#[has_many(ests: Est)]
#[has_many(sests: Est, scope = |q| q.annotate("src"))]
pub struct Tre {
    pub id: Id<Tre>,
}

#[model(table_name = "tn_ests")]
#[belongs_to(tre: Tre)]
pub struct Est {
    pub id: Id<Est>,
}

/// The notes of each statement but the first `skip`.
fn notes(sent: &[String], skip: usize) -> Vec<String> {
    let note = |sql: &String| {
        let parts: Vec<&str> = sql
            .split("/* ")
            .skip(1)
            .map(|p| p.split(" */").next().unwrap())
            .collect();
        parts.join(" ")
    };
    sent.iter().skip(skip).map(note).collect()
}

#[tokio::test]
async fn each_way_of_reading_writes_the_notes_rails_does() {
    let mut all = vec![sqlite().await];
    all.extend(pg("through_annotations").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE tn_pirates (id {pk})"),
            format!("CREATE TABLE tn_tres (id {pk}, pirate_id bigint NOT NULL)"),
            format!("CREATE TABLE tn_ests (id {pk}, tre_id bigint NOT NULL)"),
            "INSERT INTO tn_pirates (id) VALUES (1)".to_owned(),
            "INSERT INTO tn_tres (id, pirate_id) VALUES (1, 1)".to_owned(),
            "INSERT INTO tn_ests (id, tre_id) VALUES (1, 1)".to_owned(),
        ] {
            raw::execute(&sql).run().on(db).await.unwrap();
        }
        let pirate = Pirate::find(1).on(db).await.unwrap();
        macro_rules! check {
            ($rel:ident, $preload:expr, $related:expr) => {{
                let (rows, sent) = capture_queries(Pirate::query().includes(Pirate::$rel).all())
                    .on(db)
                    .await;
                rows.unwrap();
                assert_eq!(
                    notes(&sent.queries, 1),
                    $preload,
                    "preload {}",
                    stringify!($rel)
                );
                let (rows, sent) = capture_queries(pirate.related(Pirate::$rel).all())
                    .on(db)
                    .await;
                assert_eq!(rows.unwrap().len(), 1);
                assert!(
                    notes(&sent.queries, 0).iter().all(|n| n == $related),
                    "related {}: {sent:?}",
                    stringify!($rel)
                );
                let (n, sent) = capture_queries(pirate.related(Pirate::$rel).count())
                    .on(db)
                    .await;
                assert_eq!(n.unwrap(), 1);
                assert!(
                    notes(&sent.queries, 0).iter().all(|n| n == $related),
                    "count {}: {sent:?}",
                    stringify!($rel)
                );
                let (rows, sent) = capture_queries(Pirate::query().eager_load(Pirate::$rel).all())
                    .on(db)
                    .await;
                rows.unwrap();
                assert_eq!(notes(&sent.queries, 0), [""]);
                let (rows, sent) = capture_queries(Pirate::query().left_joins(Pirate::$rel).all())
                    .on(db)
                    .await;
                rows.unwrap();
                assert_eq!(notes(&sent.queries, 0), [""]);
                let (rows, sent) = capture_queries(Pirate::filter(Pirate::$rel.exists()).all())
                    .on(db)
                    .await;
                rows.unwrap();
                assert_eq!(notes(&sent.queries, 0), [""]);
            }};
        }
        check!(noted, ["mid"], "mid");
        check!(noted_ests, ["mid", ""], "");
        check!(own_ests, ["mid own", "own"], "own");
        check!(src_ests, ["mid src", "src"], "");
        check!(all3, ["mid src own", "src own"], "own");
        check!(dj, ["mid", "src own"], "");
    }
}
