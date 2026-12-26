//! Lists of value objects, the merge of a grouped query, the group without a record, `find_many` on a
//! partial read, and an encrypted column's default and normalizer, on SQLite and PostgreSQL.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::encryption::EncryptionConfig;
use loco_orm::prelude::*;
use loco_orm::{
    raw, AggregateInfo, Composed, Dialect, Encrypted, EncryptedBytes, Encryptor, Partial, Scheme,
};
use std::collections::HashMap;
use std::sync::OnceLock;

fn keys() -> &'static Encryptor {
    static KEYS: OnceLock<Encryptor> = OnceLock::new();
    KEYS.get_or_init(|| {
        let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "salt"
        }))
        .unwrap();
        Encryptor::new(&config).unwrap()
    })
}

pub struct Untitled;
impl Scheme for Untitled {
    const DETERMINISTIC: bool = true;
    const COLUMN_DEFAULT: Option<&'static str> = Some("<untitled>");
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

pub struct Plain;
impl Scheme for Plain {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

fn lower(logo: EncryptedBytes<Plain>) -> Option<EncryptedBytes<Plain>> {
    Some(EncryptedBytes::new(logo.0.to_ascii_lowercase()))
}

#[model(table_name = "lg_firms")]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

#[model(table_name = "lg_accounts")]
#[belongs_to(firm: Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
    pub credit: i64,
    pub limit_cents: Option<i64>,
    #[column(default)]
    pub title: Option<Encrypted<Untitled>>,
    #[column(normalize = lower)]
    pub logo: Option<EncryptedBytes<Plain>>,
}

/// `Account` whose scheme does not name the default of `title`.
#[model(table_name = "lg_accounts")]
pub struct Unnamed {
    pub id: Id<Unnamed>,
    pub title: Option<Encrypted<Plain>>,
}

/// `title` as it is stored.
#[model(table_name = "lg_accounts")]
pub struct Stored {
    pub id: Id<Stored>,
    pub title: Option<String>,
}

/// One column that may be NULL.
struct Limit(Option<i64>);

impl Composed<Account> for Limit {
    fn matches(&self) -> Cond<Account> {
        match self.0 {
            Some(cents) => Account::limit_cents.eq(cents),
            None => Account::limit_cents.is_null(),
        }
    }
    fn blank() -> Cond<Account> {
        Account::limit_cents.is_null()
    }
    fn compose(row: &Account) -> Option<Self> {
        Some(Self(row.limit_cents))
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Account, Self>("limit").map(Account::limit_cents, "cents")
    }
}

/// Two columns.
struct Terms(i64, i64);

impl Composed<Account> for Terms {
    fn matches(&self) -> Cond<Account> {
        Account::credit.eq(self.0) & Account::limit_cents.eq(self.1)
    }
    fn blank() -> Cond<Account> {
        Account::limit_cents.is_null()
    }
    fn compose(row: &Account) -> Option<Self> {
        Some(Self(row.credit, row.limit_cents?))
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Account, Self>("terms")
            .map(Account::credit, "credit")
            .map(Account::limit_cents, "cents")
    }
}

/// Firms 1 and 2; accounts 1..=5: two of firm 1, one of firm 2, one of none, one of a firm that is gone.
async fn seed(db: &Db) -> Result<()> {
    let bytes = match db.dialect() {
        Dialect::Sqlite => "BLOB",
        _ => "bytea",
    };
    for statement in [
        "DROP TABLE IF EXISTS lg_accounts".to_owned(),
        "DROP TABLE IF EXISTS lg_firms".to_owned(),
        "CREATE TABLE lg_firms (id BIGINT PRIMARY KEY, name TEXT NOT NULL)".to_owned(),
        format!(
            "CREATE TABLE lg_accounts (id BIGINT PRIMARY KEY, firm_id BIGINT, credit BIGINT NOT NULL, \
             limit_cents BIGINT, title TEXT DEFAULT '<untitled>', logo {bytes})"
        ),
        "INSERT INTO lg_firms VALUES (1, 'one'), (2, 'two')".to_owned(),
        "INSERT INTO lg_accounts (id, firm_id, credit, limit_cents) VALUES \
         (1, 1, 10, 100), (2, 1, 20, NULL), (3, 2, 30, 300), (4, NULL, 40, 100), (5, 9, 50, 500)"
            .to_owned(),
    ] {
        raw::execute(&statement).run().on(db).await?;
    }
    Ok(())
}

async fn ids(query: Query<Account>, db: &Db) -> Result<Vec<i64>> {
    let rows = query.order(Account::id).all().on(db).await?;
    Ok(rows.iter().map(|a| *a.id.get()).collect())
}

async fn value_lists(db: &Db) -> Result<()> {
    let sql = |cond: Cond<Account>| Account::filter(cond).to_sql_inline(db.dialect()).unwrap();
    let tail = |cond| sql(cond).split(" WHERE ").nth(1).unwrap().to_owned();
    let of = |list: &[Option<i64>]| {
        Limit::matches_any(&list.iter().map(|c| Limit(*c)).collect::<Vec<_>>())
    };
    let column = "\"lg_accounts\".\"limit_cents\"";
    assert_eq!(
        tail(of(&[Some(100), Some(300)])),
        format!("{column} IN (100, 300)")
    );
    assert_eq!(tail(of(&[Some(100)])), format!("{column} = 100"));
    assert_eq!(tail(of(&[None])), format!("{column} IS NULL"));
    assert_eq!(
        ids(Account::filter(of(&[Some(100), Some(300)])), db).await?,
        [1, 3, 4]
    );
    assert_eq!(
        ids(Account::filter(of(&[Some(300), None])), db).await?,
        [2, 3]
    );
    assert_eq!(
        ids(Account::filter(of(&[Some(100), None, Some(300)])), db).await?,
        [1, 2, 3, 4]
    );
    assert_eq!(ids(Account::filter(of(&[])), db).await?, [0; 0]);
    // Across two columns each value is a pair of conditions.
    let terms = [Terms(10, 100), Terms(30, 300), Terms(40, 300)];
    assert_eq!(
        ids(Account::filter(Terms::matches_any(&terms)), db).await?,
        [1, 3]
    );
    Ok(())
}

async fn grouped_merges(db: &Db) -> Result<()> {
    let by_firm = || Account::query().group(Account::firm_id);
    let one = Some(Id::<Firm>::new(1));
    let two = Some(Id::<Firm>::new(2));
    let nine = Some(Id::<Firm>::new(9));
    let all = HashMap::from([(None, 1), (one, 2), (two, 1), (nine, 1)]);
    let merged = by_firm().merge(by_firm());
    assert_eq!(merged.group_values(), ["firm_id"]);
    assert_eq!(merged.count().on(db).await?, all);
    // Conditions, `HAVING` and joins of the other query are taken.
    let rich = by_firm().merge(Account::filter(Account::credit.gt(10)));
    let counts = HashMap::from([(None, 1), (one, 1), (two, 1), (nine, 1)]);
    assert_eq!(rich.count().on(db).await?, counts);
    let several = by_firm().merge(by_firm().having(loco_orm::sql::count().gt(1)));
    assert_eq!(several.count().on(db).await?, HashMap::from([(one, 2)]));
    let named = by_firm().merge(Account::query().joins(Account::firm));
    assert_eq!(
        named.count().on(db).await?,
        HashMap::from([(one, 2), (two, 1)])
    );
    // Another key of the same type, or a plain query that brings its own grouping, would change the key.
    let by_limit = || Account::query().group(Account::limit_cents);
    let by_credit = || {
        Account::query()
            .group(Account::limit_cents)
            .regroup(Account::limit_cents)
    };
    assert!(by_limit().merge(by_credit()).count().on(db).await.is_ok());
    let other = Account::query().group_records(Account::credit);
    let refused = by_limit().merge(other).count().on(db).await.unwrap_err();
    assert!(
        refused.to_string().contains("would change the key"),
        "{refused}"
    );
    let other = Account::query().group_records(Account::credit);
    assert!(by_limit().merge(other).delete_all().on(db).await.is_err());
    assert_eq!(Account::query().count().on(db).await?, 5);
    Ok(())
}

async fn groups_without_a_record(db: &Db) -> Result<()> {
    let counts = Account::query()
        .group_by_relation(Account::firm)
        .on(db)
        .await?;
    let mut counts: Vec<(Option<String>, i64)> = counts
        .into_iter()
        .map(|(f, n)| (f.map(|f| f.name), n))
        .collect();
    counts.sort();
    // The accounts of no firm, and those of the firm that is gone.
    let name = |n: &str| Some(n.to_owned());
    assert_eq!(
        counts,
        [(None, 1), (None, 1), (name("one"), 2), (name("two"), 1)]
    );
    let none = Account::filter(Account::firm_id.is_null()).group_by_relation(Account::firm);
    assert_eq!(none.on(db).await?, [(None, 1)]);
    Ok(())
}

async fn partial_find_many(db: &Db) -> Result<()> {
    let credits = || Account::query().select_partial(Account::credit);
    let read = |rows: Vec<Partial<Account>>| -> Vec<(i64, i64)> {
        rows.iter()
            .map(|a| {
                (
                    *a.get(Account::id).unwrap().get(),
                    a.get(Account::credit).unwrap(),
                )
            })
            .collect()
    };
    let keys = |list: &[i64]| {
        list.iter()
            .map(|id| Id::<Account>::new(*id))
            .collect::<Vec<_>>()
    };
    // The order of the keys, each once; the database's under an order.
    let rows = credits().find_many(keys(&[4, 2, 4, 5])).on(db).await?;
    assert_eq!(rows[0].attribute_names(), ["credit", "id"]);
    assert_eq!(read(rows), [(4, 40), (2, 20), (5, 50)]);
    let rows = credits()
        .order(Account::id)
        .find_many(keys(&[4, 2, 5]))
        .on(db)
        .await?;
    assert_eq!(read(rows), [(2, 20), (4, 40), (5, 50)]);
    let rows = credits()
        .order(Account::id.desc())
        .limit(2)
        .find_many(keys(&[4, 2, 5]))
        .on(db)
        .await?;
    assert_eq!(read(rows), [(5, 50), (4, 40)]);
    // Without an order the window is one of keys.
    let rows = credits()
        .limit(1)
        .offset(1)
        .find_many(keys(&[4, 2, 5]))
        .on(db)
        .await?;
    assert_eq!(read(rows), [(2, 20)]);
    assert!(credits().find_many(keys(&[])).on(db).await?.is_empty());
    for query in [credits(), credits().order(Account::id)] {
        let missing = query.find_many(keys(&[1, 77])).on(db).await.unwrap_err();
        assert!(matches!(missing, Error::NotFound { .. }), "{missing:?}");
    }
    // The key is read once when it was selected already.
    let both = Account::query().select_partial((Account::id, Account::credit));
    let rows = both.find_many(keys(&[3])).on(db).await?;
    assert_eq!(rows[0].attribute_names(), ["id", "credit"]);
    assert_eq!(read(rows), [(3, 30)]);
    Ok(())
}

async fn encrypted_columns(db: &Db) -> Result<()> {
    // The database's default is read as it is; without the name of the default it does not decrypt.
    let first = Account::find(Id::new(1)).on(db).await?;
    assert_eq!(
        first.title.as_ref().map(|t| t.0.as_str()),
        Some("<untitled>")
    );
    assert!(matches!(
        Unnamed::find(Id::new(1)).on(db).await,
        Err(Error::Decode { .. })
    ));
    let titles = Account::filter(Account::id.eq(Id::new(1)))
        .pluck(Account::title)
        .on(db)
        .await?;
    assert_eq!(titles[0].as_ref().map(|t| t.0.as_str()), Some("<untitled>"));
    // Any other clear text is still refused, and a written value is encrypted, the default's too.
    raw::execute("UPDATE lg_accounts SET title = 'clear' WHERE id = 2")
        .run()
        .on(db)
        .await?;
    assert!(Account::find(Id::new(2)).on(db).await.is_err());
    let account = Account::new()
        .set(Account::id, Id::new(6))
        .set(Account::credit, 60)
        .set(Account::title, Some(Encrypted::new("<untitled>")))
        .set(Account::logo, Some(EncryptedBytes::new(*b"Loco")))
        .create()
        .on(db)
        .await?;
    let stored = Stored::find(Id::new(6));
    assert_ne!(stored.on(db).await?.title.as_deref(), Some("<untitled>"));
    let read = account.reload().on(db).await?;
    assert_eq!(
        read.title.as_ref().map(|t| t.0.as_str()),
        Some("<untitled>")
    );
    // The logo is normalized on the write and in a condition.
    assert_eq!(
        read.logo.as_ref().map(|l| l.0.as_slice()),
        Some(&b"loco"[..])
    );
    let by_logo = Account::filter(Account::logo.eq(EncryptedBytes::new(*b"LOCO")));
    assert_eq!(ids(by_logo, db).await?, [6]);
    let by_other = Account::filter(Account::logo.eq(EncryptedBytes::new(*b"other")));
    assert_eq!(ids(by_other, db).await?, [0; 0]);
    Ok(())
}

async fn every_check(db: &Db) -> Result<()> {
    seed(db).await?;
    value_lists(db).await?;
    grouped_merges(db).await?;
    groups_without_a_record(db).await?;
    partial_find_many(db).await?;
    encrypted_columns(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    every_check(&Db::connect("sqlite::memory:").await?).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db).await?;
    for statement in ["DROP TABLE lg_accounts", "DROP TABLE lg_firms"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

#[tokio::test]
async fn an_unknown_adapter_is_named() {
    let text = async |url: &str| Db::connect(url).await.map(|_| ()).unwrap_err().to_string();
    let said = text("my-db://user:secret@host/db").await;
    assert!(
        said.contains("nonexistent 'my_db' adapter. Available adapters are: postgresql, sqlite3."),
        "{said}"
    );
    assert!(!said.contains("secret"), "{said}");
    assert!(text("no scheme")
        .await
        .contains("expected sqlite: or postgres:"));
}
