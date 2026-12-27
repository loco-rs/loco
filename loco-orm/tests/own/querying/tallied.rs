//! Which counts of an owner move, and how often, when its children keep more than one, or name one column twice. The
//! numbers are those of Rails 8.1.4.1 unless the test says otherwise.
use loco_orm::Graph;

use super::*;

#[model(table_name = "tl_crates")]
#[has_many(packs: Pack, foreign_key = crate_id)]
#[has_many(tins: Tin, foreign_key = crate_id)]
#[has_many(named: Pack, foreign_key = crate_id, counter_cache = b_count)]
#[has_many(idle: Pack, foreign_key = crate_id, counter_cache(column = b_count, active = false))]
pub struct Crate {
    pub id: Id<Crate>,
    pub a_count: i64,
    pub b_count: i64,
    pub tins_count: i64,
}

/// Counts in two columns over one key.
#[model(table_name = "tl_packs")]
#[belongs_to(holder: Crate, foreign_key = crate_id, optional, counter_cache = a_count)]
#[belongs_to(other: Crate, foreign_key = crate_id, optional, counter_cache = b_count)]
pub struct Pack {
    pub id: Id<Pack>,
    pub crate_id: Option<Id<Crate>>,
}

/// As [`Pack`], and one of the columns is called after the association.
#[model(table_name = "tl_packs")]
#[belongs_to(holder: Crate, foreign_key = crate_id, optional, counter_cache = a_count)]
#[belongs_to(other: Crate, foreign_key = crate_id, optional, counter_cache = tins_count)]
pub struct Tin {
    pub id: Id<Tin>,
    pub crate_id: Option<Id<Crate>>,
}

#[model(table_name = "tl_boxes")]
#[has_many(stickers: Sticker, as = on)]
pub struct Box1 {
    pub id: Id<Box1>,
    #[column(default)]
    pub stickers_count: i64,
}

#[model(table_name = "tl_boxes")]
pub struct Box2 {
    pub id: Id<Box2>,
    #[column(default)]
    pub stickers_count: i64,
}

/// Two models of one table: the count column is named once for each.
#[model(table_name = "tl_stickers")]
pub struct Sticker {
    pub id: Id<Sticker>,
    #[polymorphic(Box1, Box2, counter_cache = stickers_count)]
    pub on: Option<StickerOn>,
}

async fn worlds(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        for sql in [
            format!("CREATE TABLE tl_crates (id {key}, a_count bigint NOT NULL, b_count bigint NOT NULL, tins_count bigint NOT NULL)"),
            format!("CREATE TABLE tl_packs (id {key}, crate_id bigint)"),
            format!("CREATE TABLE tl_boxes (id {key}, stickers_count bigint NOT NULL DEFAULT 0)"),
            format!("CREATE TABLE tl_stickers (id {key}, on_type text, on_id bigint)"),
            "INSERT INTO tl_crates (a_count, b_count, tins_count) VALUES (0, 0, 0)".to_owned(),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

/// The crate with three packs, and 10 in each count.
async fn filled(db: &Db) -> Crate {
    run(db, "DELETE FROM tl_packs").await;
    run(db, "INSERT INTO tl_packs (crate_id) VALUES (1), (1), (1)").await;
    run(
        db,
        "UPDATE tl_crates SET a_count = 10, b_count = 10, tins_count = 10",
    )
    .await;
    Crate::find(1).on(db).await.unwrap()
}

async fn counts(db: &Db) -> (i64, i64, i64) {
    let c = Crate::find(1).on(db).await.unwrap();
    (c.a_count, c.b_count, c.tins_count)
}

#[tokio::test]
async fn children_that_leave_move_the_count_of_the_association() {
    for db in worlds("own_tl_leave").await {
        let first = async || {
            Pack::query()
                .order(Pack::id)
                .first()
                .on(&db)
                .await
                .unwrap()
                .unwrap()
        };
        // The relation names its column: that one alone, `active` or not.
        let c = filled(&db).await;
        c.assoc(Crate::named)
            .delete(&first().await)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(counts(&db).await, (10, 9, 10));
        let c = filled(&db).await;
        c.assoc(Crate::idle).clear().on(&db).await.unwrap();
        assert_eq!(counts(&db).await, (10, 7, 10));
        let c = filled(&db).await;
        c.assoc(Crate::named)
            .replace(&[first().await])
            .on(&db)
            .await
            .unwrap();
        assert_eq!(counts(&db).await, (10, 8, 10));
        // It names none, and the child counts in `tins_count`.
        let c = filled(&db).await;
        c.assoc(Crate::tins).clear().on(&db).await.unwrap();
        assert_eq!(counts(&db).await, (10, 10, 7));
        // No column has the association's name. Rails moves none and leaves both too high; here both follow.
        let c = filled(&db).await;
        c.assoc(Crate::packs)
            .delete(&first().await)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(counts(&db).await, (9, 9, 10));
        // A destroyed child runs its callbacks, which move every count it keeps.
        let c = filled(&db).await;
        c.assoc(Crate::named)
            .destroy(&first().await)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(counts(&db).await, (9, 9, 10));
    }
}

#[tokio::test]
async fn a_column_named_for_two_models_of_a_table_moves_once() {
    for db in worlds("own_tl_once").await {
        let graph = Graph::create(Box1::new()).has_many(Box1::stickers, Sticker::new());
        let made = graph
            .has_many(Box1::stickers, Sticker::new())
            .save()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(made.stickers_count, 2);
        let stored = Box1::find(made.id).on(&db).await.unwrap();
        assert_eq!(stored.stickers_count, 2);
        let one = Sticker::query().first().on(&db).await.unwrap().unwrap();
        stored
            .assoc(Box1::stickers)
            .delete(&one)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(Box1::find(made.id).on(&db).await.unwrap().stickers_count, 1);
    }
}
