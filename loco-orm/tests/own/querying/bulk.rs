//! Bulk writes over a shared table, a default scope, and rows that name one target twice. Every expected row is what
//! Rails 8.1.4.1 leaves for the same `insert_all` / `upsert_all`; PostgreSQL refuses Rails' one statement for a repeated
//! target, so there it is the answer of SQLite.
use loco_orm::sql::{concat, raw_expr};
use loco_orm::write::NewRow;
use loco_orm::{excluded, raw, Graph};

use super::*;

#[db_enum]
pub enum Kind {
    #[stored("Tool")]
    Tool,
}

#[model(table_name = "bk_goods", sti(column = kind))]
pub struct Good {
    pub id: Id<Good>,
    pub kind: Option<Kind>,
    pub sku: String,
    pub qty: i64,
    pub mood: Option<String>,
    pub updated_at: Option<Timestamp>,
}

#[model(table_name = "bk_goods", sti(column = kind, kinds = [Kind::Tool], within = [Good]))]
pub struct Tool {
    pub id: Id<Tool>,
    pub kind: Kind,
    pub sku: String,
    pub qty: i64,
}

#[model(table_name = "bk_goods", record_timestamps = false, default_scope = |q| q.filter(Hot::mood.eq("hot")))]
pub struct Hot {
    pub id: Id<Hot>,
    pub sku: String,
    pub qty: i64,
    pub mood: Option<String>,
    pub updated_at: Option<Timestamp>,
}

async fn worlds(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = match db.dialect() {
            Dialect::Postgres => ("bigserial PRIMARY KEY", "timestamptz"),
            _ => ("INTEGER PRIMARY KEY", "text"),
        };
        for sql in [
            format!("CREATE TABLE bk_goods (id {key}, kind text, sku text NOT NULL, qty bigint NOT NULL DEFAULT 0, mood text, updated_at {time})"),
            "CREATE UNIQUE INDEX bk_goods_sku ON bk_goods (sku)".to_owned(),
            "INSERT INTO bk_goods (kind, sku, qty) VALUES ('Tool', 'saw', 1), (NULL, 'pen', 2)".to_owned(),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

type Row = (String, Option<String>, i64, Option<String>);

/// `sku`, `kind`, `qty` and `mood` of each row, by `sku`.
async fn rows(db: &Db) -> Vec<Row> {
    let sql = "SELECT sku, kind, qty, mood FROM bk_goods ORDER BY sku";
    raw::query::<Row>(sql).all().on(db).await.unwrap()
}

fn row(sku: &str, kind: Option<&str>, qty: i64, mood: Option<&str>) -> Row {
    (sku.into(), kind.map(Into::into), qty, mood.map(Into::into))
}

fn good(sku: &str, qty: i64) -> impl NewRow<Good> {
    Good::new().set(Good::sku, sku).set(Good::qty, qty)
}

#[tokio::test]
async fn an_upsert_through_the_base_keeps_the_type_of_a_row() {
    for db in worlds("own_bk_base").await {
        let upsert = Good::upsert_all([good("saw", 5), good("cup", 6)]);
        upsert
            .on_conflict(Good::sku)
            .update_all_columns()
            .run()
            .on(&db)
            .await
            .unwrap();
        let tool = Some("Tool");
        let left = [
            row("cup", None, 6, None),
            row("pen", None, 2, None),
            row("saw", tool, 5, None),
        ];
        assert_eq!(rows(&db).await, left);
        // Given, it is a column like any other.
        let typeless = Good::new()
            .set(Good::sku, "saw")
            .set(Good::qty, 5)
            .set(Good::kind, None);
        let upsert = Good::upsert(typeless)
            .on_conflict(Good::sku)
            .update_all_columns();
        upsert.run().on(&db).await.unwrap();
        assert_eq!(rows(&db).await[2], row("saw", None, 5, None));
    }
}

#[tokio::test]
async fn an_insert_from_a_select_writes_the_type() {
    for db in worlds("own_bk_select").await {
        let pens = Good::filter(Good::sku.eq("pen"));
        let copies = Tool::insert_select(
            (Tool::sku, Tool::qty),
            pens.select((concat((Good::sku, "2")), Good::qty)),
        );
        assert_eq!(copies.run().on(&db).await.unwrap(), 1);
        assert_eq!(rows(&db).await[1], row("pen2", Some("Tool"), 2, None));
        assert_eq!(Tool::query().count().on(&db).await.unwrap(), 2);
        // A model without managed timestamps gets none.
        let saws = Good::filter(Good::sku.eq("saw")).select((concat((Good::sku, "2")), Good::qty));
        Hot::insert_select((Hot::sku, Hot::qty), saws)
            .run()
            .on(&db)
            .await
            .unwrap();
        let saw = Good::filter(Good::sku.eq("saw2"))
            .sole()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(saw.updated_at, None);
    }
}

#[tokio::test]
async fn bulk_rows_start_with_the_default_scope() {
    for db in worlds("own_bk_scope").await {
        let hot = |sku: &str| Hot::new().set(Hot::sku, sku).set(Hot::qty, 1);
        Hot::insert_all([hot("a"), hot("b").set(Hot::mood, "mild")])
            .run()
            .on(&db)
            .await
            .unwrap();
        Hot::upsert_all([hot("pen")])
            .on_conflict(Hot::sku)
            .update_all_columns()
            .run()
            .on(&db)
            .await
            .unwrap();
        let left = rows(&db).await;
        let hot = Some("hot");
        assert_eq!(
            left[..3],
            [
                row("a", None, 1, hot),
                row("b", None, 1, Some("mild")),
                row("pen", None, 1, hot)
            ]
        );
        let bare = Hot::new().set(Hot::sku, "c").set(Hot::qty, 1);
        Hot::unscoped()
            .insert_all([bare])
            .run()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows(&db).await[2], row("c", None, 1, None));
    }
}

#[tokio::test]
async fn a_target_named_twice_meets_the_row_before_it() {
    for db in worlds("own_bk_twice").await {
        let moody = |sku: &str, qty, mood: &str| {
            Good::new()
                .set(Good::sku, sku)
                .set(Good::qty, qty)
                .set(Good::mood, mood)
        };
        // `on_duplicate: Arel.sql("qty = goods.qty + excluded.qty")`
        let add = Good::upsert_all([good("a", 1), good("pen", 1), good("a", 2), good("a", 3)]);
        let add = add
            .on_conflict(Good::sku)
            .set(Good::qty, Good::qty + excluded(Good::qty));
        let skus: Vec<_> = add
            .returning()
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|g| (g.sku, g.qty))
            .collect();
        assert_eq!(
            skus,
            [
                ("a".into(), 1),
                ("pen".into(), 3),
                ("a".into(), 3),
                ("a".to_owned(), 6)
            ]
        );
        // `update_only: :qty`: the rest is the first row's.
        let only = Good::upsert_all([moody("b", 1, "m"), moody("b", 2, "n")]);
        only.on_conflict(Good::sku)
            .update(Good::qty)
            .run()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows(&db).await[1], row("b", None, 2, Some("m")));
        // `on_duplicate: :skip`: the first row went in.
        let skip = Good::upsert_all([good("c", 1), good("c", 2)])
            .on_conflict(Good::sku)
            .ignore();
        assert_eq!(skip.run().on(&db).await.unwrap(), 1);
        assert_eq!(rows(&db).await[2], row("c", None, 1, None));
    }
}

/// A row of another type does not read as the type asked for. The error leaves nothing written.
#[tokio::test]
async fn an_upsert_that_cannot_read_its_row_back_writes_nothing() {
    for db in worlds("own_bk_undone").await {
        let pen = || Tool::new().set(Tool::sku, "pen").set(Tool::qty, 9);
        let many = Tool::upsert_all([pen()])
            .on_conflict(Tool::sku)
            .update(Tool::qty);
        assert!(many.returning().on(&db).await.is_err());
        let one = Tool::upsert(pen()).on_conflict(Tool::sku).update(Tool::qty);
        assert!(one.returning().on(&db).await.is_err());
        assert_eq!(rows(&db).await[0], row("pen", None, 2, None));
    }
}

/// Upserts goods by their `mood`, which has a unique index or not.
async fn by_mood<E: loco_orm::Primary>(on: &E) -> Result<u64> {
    let row = Good::new().set(Good::sku, "saw").set(Good::mood, "new");
    Good::upsert(row)
        .on_conflict(Good::mood)
        .update(Good::qty)
        .run()
        .on(on)
        .await
}

async fn is_not_a_target<E: loco_orm::Primary>(on: &E, what: &str) {
    // The refusal is not remembered as a success.
    for _ in 0..2 {
        let out = by_mood(on).await;
        assert!(
            matches!(&out, Err(Error::Configuration(m)) if m == "No unique index found for mood"),
            "{what}: {out:?}"
        );
    }
}

/// Rails `ArgumentError` "No unique index found for ..", on every kind of handle, before the upsert is sent; once the index
/// is there the upsert goes out, and the schema is read for it once.
#[tokio::test]
async fn an_upsert_on_columns_without_a_unique_index_is_refused() {
    for db in worlds("own_bk_target").await {
        let log = support::statements(&db);
        is_not_a_target(&db, "database").await;
        is_not_a_target(&db.no_touching::<Good>(), "guard").await;
        is_not_a_target(&db.suppress::<Tool>(), "guard").await;
        let tx = db.begin().await.unwrap();
        is_not_a_target(&tx, "transaction").await;
        let point = tx.begin_savepoint().await.unwrap();
        is_not_a_target(&point, "savepoint").await;
        point.release().await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(log.count("INSERT"), 0);

        // A plain index is not one, nor is a unique one of more columns.
        run(&db, "CREATE INDEX plain ON bk_goods (mood)").await;
        run(&db, "CREATE UNIQUE INDEX two ON bk_goods (mood, sku)").await;
        is_not_a_target(&db, "other indexes").await;

        run(&db, "UPDATE bk_goods SET mood = 'new' WHERE sku = 'saw'").await;
        run(&db, "CREATE UNIQUE INDEX one ON bk_goods (mood)").await;
        by_mood(&db).await.unwrap();
        let before = log.all().len();
        by_mood(&db).await.unwrap();
        assert_eq!(log.all().len(), before + 1, "{:?}", &log.all()[before..]);
        assert_eq!(Good::query().count().on(&db).await.unwrap(), 2);
        db.close().await;
    }
}

/// Rails `Bulb.new.name`, `car.bulbs.build` then `car.save`: a new record of a graph starts with the default scope's
/// equalities too, and keeps what it sets itself.
#[tokio::test]
async fn a_graph_creates_through_the_default_scope() {
    for db in worlds("own_bk_graph").await {
        let new = |sku: &str| Hot::new().set(Hot::sku, sku).set(Hot::qty, 1);
        Graph::create(new("tea")).save().on(&db).await.unwrap();
        let cold = new("ice").set(Hot::mood, "cold");
        Graph::create(cold).save().on(&db).await.unwrap();
        let left = [
            row("ice", None, 1, Some("cold")),
            row("pen", None, 2, None),
            row("saw", Some("Tool"), 1, None),
            row("tea", None, 1, Some("hot")),
        ];
        assert_eq!(rows(&db).await, left);
        db.close().await;
    }
}

/// Loads with a mark that it does not dump, as an attribute type that overrides `deserialize` alone.
pub struct Marked;

impl loco_orm::Codec for Marked {
    type Value = String;
    fn dump(value: &String) -> Option<String> {
        Some(value.clone())
    }
    fn load(text: Option<&str>) -> std::result::Result<String, String> {
        Ok(format!("<{}>", text.unwrap_or_default()))
    }
}

#[model(table_name = "bk_goods", record_timestamps = false)]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub sku: loco_orm::Coded<Marked>,
    #[transient]
    pub label: Option<loco_orm::Coded<Marked>>,
}

/// Rails `Good.select(:sku).first.sku`: the stored text is loaded once.
#[tokio::test]
async fn a_partial_row_loads_a_coded_value_once() {
    for db in worlds("own_bk_coded").await {
        let label = raw_expr::<loco_orm::Coded<Marked>>("sku").read_as(Tagged::label);
        let query = Tagged::query().select_partial((Tagged::sku, label));
        let read = query.order(Tagged::id.asc()).first().on(&db).await;
        let read = read.unwrap().unwrap();
        assert_eq!(read.read(Tagged::sku).unwrap().0, "<saw>");
        assert_eq!(read.read(Tagged::label).unwrap().0, "<saw>");
        db.close().await;
    }
}
