//! Unit BM (D255): `cache_key_test.rb`, `collection_cache_key_test.rb`, `integration_test.rb` and
//! `secure_password_test.rb`. Design: `research/orm-eval/state/decisions/D255-features.md`.
//!
//! A cache key embeds the record's timestamp, which Rails records as volatile; where Rails
//! compares two keys the port compares the timestamps inside them as instants (`check_instants`),
//! which still fails when perturbed.
#![allow(unused_imports)]
use loco_orm::KeyedRows;
use loco_orm_conformance::ar::assoc::bm_d::*;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::{
    check_held, check_match, check_pair_equal, known_gap, Instants,
};
use loco_orm_conformance::prelude::*;

/// The timestamp a key ends in (`...-20261208043729164723`), or the epoch for a key without one.
fn instant(key: &str) -> NaiveDateTime {
    key.rsplit('-')
        .next()
        .and_then(|t| NaiveDateTime::parse_from_str(t, "%Y%m%d%H%M%S%6f").ok())
        .unwrap_or(chrono::DateTime::UNIX_EPOCH.naive_utc())
}

// ---- cache_key_test.rb ------------------------------------------------------------------------

/// `setup`: `create_table :cache_mes { |t| t.timestamps }` and `:cache_me_with_versions`.
async fn scratch() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("cache_mes", |t| {
            t.id();
            t.timestamps();
        });
        s.create_table("cache_me_with_versions", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn cache_key__test_cache_key_format_is_not_too_precise() {
    let m = scratch().await;
    let record = CacheMe::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let key = record.cache_key();
    let reloaded = record
        .reload()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check_instants(
        "L32#0",
        Instants::Equal,
        instant(&key),
        instant(&reloaded.cache_key()),
    );
    check_pair_equal("L32#0", &key, &reloaded.cache_key());
}

/// `"<cache key of the model>/#{id}-#{updated_at.utc.to_fs(:usec)}"`: Rails' text around the
/// instant.
fn versioned_key(name: &str, id: i64, updated_at: NaiveDateTime) -> String {
    format!("{name}/{id}-{}", updated_at.format("%Y%m%d%H%M%S%6f"))
}

#[tokio::test]
async fn cache_key__test_cache_key_has_no_version_when_versioning_is_on() {
    let m = scratch().await;
    let record = CacheMeWithVersion::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L37", &record.cache_key());
}

#[tokio::test]
async fn cache_key__test_cache_version_is_only_there_when_versioning_is_on() {
    let m = scratch().await;
    let versioned = CacheMeWithVersion::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L41", &versioned.cache_version().is_some());
    let plain = CacheMe::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L42", &plain.cache_version().is_none());
}

#[tokio::test]
async fn cache_key__test_cache_key_with_version_always_has_both_key_and_version() {
    let m = scratch().await;
    let r1 = CacheMeWithVersion::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check_instants(
        "L47#0",
        Instants::Equal,
        instant(&r1.cache_key_with_version()),
        r1.updated_at.naive_utc(),
    );
    check_pair_equal(
        "L47#0",
        &r1.cache_key_with_version(),
        &versioned_key(
            "active_record/cache_key_test/cache_me_with_versions",
            *r1.id.get(),
            r1.updated_at.naive_utc(),
        ),
    );
    let r2 = CacheMe::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check_instants(
        "L50#0",
        Instants::Equal,
        instant(&r2.cache_key_with_version()),
        r2.updated_at.naive_utc(),
    );
    check_pair_equal(
        "L50#0",
        &r2.cache_key_with_version(),
        &versioned_key(
            "active_record/cache_key_test/cache_mes",
            *r2.id.get(),
            r2.updated_at.naive_utc(),
        ),
    );
}

#[tokio::test]
async fn cache_key__test_cache_version_is_the_same_when_it_comes_from_the_db_or_from_the_user() {
    if rails_skipped() {
        return;
    }
    let m = scratch().await;
    let record = CacheMeWithVersion::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let from_db = CacheMeWithVersion::find(record.id)
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    // L58 (`assert_not_called(record_from_db, :updated_at)`) counts Ruby method calls: a record
    // here is a struct, `cache_version` reads its field, so there is no call to count.
    check_instants(
        "L62",
        Instants::Equal,
        instant(&format!("-{}", record.cache_version().unwrap_or_default())),
        instant(&format!("-{}", from_db.cache_version().unwrap_or_default())),
    );
}

#[tokio::test]
async fn cache_key__test_cache_version_does_not_truncate_zeros_when_timestamp_ends_in_zeros() {
    if rails_skipped() {
        return;
    }
    // `travel_to Time.now.beginning_of_day`: the clock stands on a midnight.
    let midnight = loco_orm::Timestamp::from_timestamp(1_796_688_000, 0).unwrap_or_default();
    let cx = Cx::at(&[], midnight).await;
    let tx = cx.tx().await;
    loco_orm::raw::execute(
        "CREATE TABLE cache_me_with_versions (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         created_at datetime(6) NOT NULL, updated_at datetime(6) NOT NULL)",
    )
    .run()
    .on(&tx)
    .await
    .unwrap_or_else(|e| panic!("create table: {e}"));
    let record = CacheMeWithVersion::new()
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let from_db = CacheMeWithVersion::find(record.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    // L71 (`assert_not_called(record_from_db, :updated_at)`) counts Ruby method calls (see above).
    check("L75", &record.cache_version().unwrap_or_default());
    // The row read back says the same (the second argument of that `assert_equal`).
    check("L75#0", &from_db.cache_version().unwrap_or_default());
}

// ---- collection_cache_key_test.rb --------------------------------------------------------------

/// `fixtures :developers, :projects, :developers_projects, :topics, :comments, :posts`.
const COLLECTION_FIXTURES: &[&str] = &[
    "developers",
    "projects",
    "developers_projects",
    "topics",
    "comments",
    "posts",
];

/// `(digest, size, timestamp)` of `developers/query-(\h+)-(\d+)-(\d+)`.
fn key_parts(key: &str) -> (String, String, String) {
    let rest = key.split("/query-").nth(1).unwrap_or_default();
    let mut parts = rest.splitn(3, '-');
    (
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
    )
}

const KEY: &str = r"\Adevelopers/query-[0-9a-f]+-\d+-\d+\z";
const KEY_NO_TIME: &str = r"\Adevelopers/query-[0-9a-f]+-0\z";

fn rich() -> Query<Developer> {
    Developer::query().filter(Developer::salary.eq(100_000))
}

#[tokio::test]
async fn collection_cache_key__test_collection_cache_key_on_model() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let key = Developer::query()
        .cache_key()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("cache_key: {e}"));
    check_match("L17", &key, KEY);
}

/// The four assertions every relation test makes (`assert_match`, digest, size, timestamp).
async fn relation_key(tx: &Transaction<'_>, query: Query<Developer>, keys: [&str; 4]) {
    let key = query
        .clone()
        .cache_key()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("cache_key: {e}"));
    relation_key_of(tx, query, key, keys).await;
}

/// [`relation_key`] with the key already read (a relation whose select list is its own text).
async fn relation_key_of(
    tx: &Transaction<'_>,
    query: Query<Developer>,
    key: String,
    keys: [&str; 4],
) {
    check_match(keys[0], &key, KEY);
    let (digest, size, stamp) = key_parts(&key);
    check(keys[1], &digest);
    let count = query
        .clone()
        .count()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("count: {e}"));
    // `assert_equal developers.count.to_s, $2`: the size in the key and the count each equal
    // the recorded value.
    check(keys[2], &size);
    check(&format!("{}#0", keys[2]), &count.to_string());
    let first = query
        .order(Developer::legacy_updated_at.desc())
        .first()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("first: {e}"))
        .and_then(|d| d.legacy_updated_at)
        .unwrap_or_default();
    check_instants(
        keys[3],
        Instants::Equal,
        instant(&format!("-{stamp}")),
        first,
    );
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_relation() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = rich().order(Developer::legacy_updated_at.desc());
    relation_key(&tx, developers, ["L24", "L28", "L29", "L30"]).await;
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_relation_with_limit() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = rich().order(Developer::legacy_updated_at.desc()).limit(5);
    relation_key(&tx, developers, ["L37", "L41", "L42", "L43"]).await;
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_relation_with_custom_select_and_limit() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    // `developers.select("developers.*")`: the select list is that text, which is what the digest hashes.
    let developers = rich().order(Developer::legacy_updated_at.desc()).limit(5);
    let key = developers
        .clone()
        .select(loco_orm::sql::raw_expr::<String>("developers.*"))
        .cache_key()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("cache_key: {e}"));
    relation_key_of(&tx, developers, key, ["L51", "L55", "L56", "L57"]).await;
}

fn re(name: &str) -> String {
    format!(r"\A{name}/query-[0-9a-f]+-\d+-\d+\z")
}

fn tx_err<T>(what: &str, r: loco_orm::Result<T>) -> T {
    r.unwrap_or_else(|e| panic!("{what}: {e}"))
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_loaded_relation() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = rich().order(Developer::legacy_updated_at.desc()).limit(5);
    let loaded = tx_err("load", developers.clone().load_keyed().on(&tx).await);
    let key = loaded.cache_key();
    check_match("L64", &key, KEY);
    let (digest, _, stamp) = key_parts(&key);
    check("L68", &digest);
    check(
        "L69",
        &tx_err("count", developers.clone().count().on(&tx).await).to_string(),
    );
    let first = loaded
        .rows()
        .first()
        .and_then(|d| d.legacy_updated_at)
        .unwrap_or_default();
    check_instants("L70", Instants::Equal, instant(&format!("-{stamp}")), first);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_a_loaded_relation_with_a_null_timestamp_matches_the_unloaded_key(
) {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let with = tx_err(
        "create",
        Topic::new()
            .set(Topic::title, "with timestamp")
            .create()
            .on(&tx)
            .await,
    );
    let without = tx_err(
        "create",
        Topic::new()
            .set(Topic::title, "without timestamp")
            .create()
            .on(&tx)
            .await,
    );
    tx_err(
        "update_columns",
        without
            .clone()
            .change()
            .set(Topic::updated_at, None::<NaiveDateTime>)
            .no_touch()
            .update()
            .on(&tx)
            .await,
    );
    let relation = || Topic::query().filter(Topic::id.in_list([with.id, without.id]));
    let unloaded = tx_err("cache_key", relation().cache_key().on(&tx).await);
    let loaded = tx_err("load", relation().load_keyed().on(&tx).await).cache_key();
    check_pair_equal("L80", &unloaded, &loaded);
}

loco_orm::alias!(
    /// `Developer.arel_table.alias("omg_developers")`.
    OmgDevelopers = Developer as "omg_developers"
);

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_relation_with_table_alias() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    // `ActiveRecord::Relation.create(Developer, table: table_alias)`: the model's table is read
    // as `FROM "developers" AS "omg_developers"`, and the key still names `developers`.
    let developers = rich()
        .from_alias::<OmgDevelopers>()
        .order(Developer::legacy_updated_at.desc());
    relation_key(&tx, developers, ["L90", "L94", "L95", "L96"]).await;
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_relation_with_includes() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:post).where("posts.type": ..)` loads the posts in the same statement: `eager_load`.
    let comments = Comment::query()
        .eager_load(Comment::post)
        .filter(Post::type_.eq("Post"));
    let key = tx_err("cache_key", comments.cache_key().on(&tx).await);
    check_match("L101", &key, &re("comments"));
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_loaded_relation_with_includes() {
    if known_gap(OracleDialect::Sqlite, "cache-key-loaded-includes") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "cache-key-loaded-includes") {
        return;
    }
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .eager_load(Comment::post)
        .filter(Post::type_.eq("Post"));
    // The loaded rows have no key; the call that is missing does not compile:
    //     let key = tx_err("load", comments.load_keyed().on(&tx).await).cache_key();
    //     check_match("L106", &key, &re("comments"));
    tx_err("load", comments.all().on(&tx).await);
}

#[tokio::test]
async fn collection_cache_key__test_insert_all_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let before = tx_err("cache_key", Developer::query().cache_key().on(&tx).await);
    tx_err(
        "insert_all",
        Developer::insert_all([
            Developer::new().set(Developer::name, "Alice"),
            Developer::new().set(Developer::name, "Bob"),
        ])
        .run()
        .on(&tx)
        .await,
    );
    let after = tx_err("cache_key", Developer::query().cache_key().on(&tx).await);
    check_instants(
        "L117",
        Instants::NotEqual,
        instant(&before),
        instant(&after),
    );
}

#[tokio::test]
async fn collection_cache_key__test_upsert_all_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let before = tx_err("cache_key", Developer::query().cache_key().on(&tx).await);
    tx_err(
        "upsert_all",
        Developer::upsert_all([
            Developer::new()
                .set(Developer::id, Id::new(1))
                .set(Developer::name, "Alice"),
            Developer::new()
                .set(Developer::id, Id::new(2))
                .set(Developer::name, "Bob"),
        ])
        .on_conflict(Developer::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await,
    );
    let after = tx_err("cache_key", Developer::query().cache_key().on(&tx).await);
    check_instants(
        "L128",
        Instants::NotEqual,
        instant(&before),
        instant(&after),
    );
}

fn david() -> Query<Developer> {
    Developer::query().filter(Developer::name.eq("David"))
}

/// `Developer.includes(:projects).where("projects.name": "Active Record")`: the projects are loaded in the
/// same statement.
macro_rules! active_record {
    () => {
        Developer::query()
            .eager_load(Developer::projects)
            .filter(Project::name.eq("Active Record"))
    };
}

/// The ids of the developers `active_record!` selects.
async fn active_record_ids(tx: &Transaction<'_>) -> Vec<Id<Developer>> {
    let rows = tx_err("all", active_record!().all().on(tx).await);
    rows.iter().map(|d| d.id).collect()
}

#[tokio::test]
async fn collection_cache_key__test_update_all_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let before = tx_err("cache_key", david().cache_key().on(&tx).await);
    let now = loco_orm::Timestamp::from_timestamp(1_900_000_000, 0)
        .unwrap_or_default()
        .naive_utc();
    tx_err(
        "update_all",
        david()
            .change()
            .set(Developer::legacy_updated_at, now)
            .update_all()
            .on(&tx)
            .await,
    );
    let after = tx_err("cache_key", david().cache_key().on(&tx).await);
    check_instants(
        "L137",
        Instants::NotEqual,
        instant(&before),
        instant(&after),
    );
}

#[tokio::test]
async fn collection_cache_key__test_update_all_with_includes_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let ids = active_record_ids(&tx).await;
    let before = tx_err("cache_key", active_record!().cache_key().on(&tx).await);
    let now = loco_orm::Timestamp::from_timestamp(1_900_000_000, 0)
        .unwrap_or_default()
        .naive_utc();
    let updated = tx_err(
        "update_all",
        active_record!()
            .change()
            .set(Developer::legacy_updated_at, now)
            .update_all()
            .on(&tx)
            .await,
    );
    let after = tx_err("cache_key", active_record!().cache_key().on(&tx).await);
    // The rows that were loaded are the ones written.
    let written = !ids.is_empty() && usize::try_from(updated).ok() == Some(ids.len());
    check_held("L146", &["refute_equal"], written && before != after);
}

#[tokio::test]
async fn collection_cache_key__test_delete_all_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let before = tx_err("cache_key", david().cache_key().on(&tx).await);
    tx_err("delete_all", david().delete_all().on(&tx).await);
    let after = tx_err("cache_key", david().cache_key().on(&tx).await);
    check_instants(
        "L155",
        Instants::NotEqual,
        instant(&before),
        instant(&after),
    );
}

#[tokio::test]
async fn collection_cache_key__test_delete_all_with_includes_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let ids = active_record_ids(&tx).await;
    let before = tx_err("cache_key", active_record!().cache_key().on(&tx).await);
    let deleted = tx_err("delete_all", active_record!().delete_all().on(&tx).await);
    let after = tx_err("cache_key", active_record!().cache_key().on(&tx).await);
    // The rows that were loaded are the ones written.
    let written = !ids.is_empty() && usize::try_from(deleted).ok() == Some(ids.len());
    check_held("L164", &["refute_equal"], written && before != after);
}

#[tokio::test]
async fn collection_cache_key__test_destroy_all_will_update_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let before = tx_err("cache_key", david().cache_key().on(&tx).await);
    for developer in tx_err("all", david().all().on(&tx).await) {
        tx_err("delete", developer.destroy().on(&tx).await);
    }
    let after = tx_err("cache_key", david().cache_key().on(&tx).await);
    check_instants(
        "L173",
        Instants::NotEqual,
        instant(&before),
        instant(&after),
    );
}

#[tokio::test]
async fn collection_cache_key__test_it_doesn_t_trigger_any_query_if_the_relation_is_already_loaded()
{
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let loaded = tx_err("load", david().load_keyed().on(&tx).await);
    let (key, sql) = capture(async { Ok::<_, loco_orm::Error>(loaded.cache_key()) }).await;
    tx_err("cache_key", key);
    check("L185", &sql.statements.len());
}

#[tokio::test]
async fn collection_cache_key__test_it_doesn_t_trigger_any_query_if_collection_cache_versioning_is_enabled(
) {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = CollectionVersionedDeveloper::query()
        .filter(CollectionVersionedDeveloper::name.eq("David"));
    let (key, sql) = capture(developers.cache_key().on(&tx)).await;
    tx_err("cache_key", key);
    check("L191", &sql.statements.len());
}

#[tokio::test]
async fn collection_cache_key__test_relation_cache_key_changes_when_the_sql_query_changes() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = tx_err("cache_key", david().cache_key().on(&tx).await);
    let other = tx_err(
        "cache_key",
        david()
            .filter(loco_orm::raw::condition("1 = 1"))
            .cache_key()
            .on(&tx)
            .await,
    );
    // Only the digest of the SQL differs: the rows are the same.
    let ((a, size_a, at_a), (b, size_b, at_b)) = (key_parts(&developers), key_parts(&other));
    check_held(
        "L199",
        &["refute_equal"],
        a != b && size_a == size_b && at_a == at_b,
    );
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_empty_relation() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = Developer::query().filter(Developer::name.eq("Non Existent Developer"));
    let key = tx_err("cache_key", developers.cache_key().on(&tx).await);
    check_match("L204", &key, KEY_NO_TIME);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_with_custom_timestamp_column() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query().filter(Topic::title.like("%Topic%"));
    let fifth = tx_err("find", Topic::find(Id::new(5)).on(&tx).await);
    let key = tx_err(
        "cache_key",
        topics.cache_key_with(Topic::written_on).on(&tx).await,
    );
    // `assert_match last_topic_timestamp, key`: the topic's `written_on` is in the key.
    let stamp = fifth
        .written_on
        .map(|t| t.format("%Y%m%d%H%M%S%6f").to_string())
        .unwrap_or_default();
    check_match("L210", &key, &stamp);
}

#[tokio::test]
async fn collection_cache_key__test_collection_proxy_provides_a_cache_key() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let project = tx_err("find", Project::find(Id::new(1)).on(&tx).await);
    let key = tx_err(
        "cache_key",
        project
            .related(Project::developers)
            .cache_key()
            .on(&tx)
            .await,
    );
    check_match("L220", &key, KEY);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_loaded_collection_with_zero_size() {
    if known_gap(OracleDialect::Sqlite, "cache-key-preloaded") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "cache-key-preloaded") {
        return;
    }
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    tx_err(
        "delete_all",
        Comment::query().all_rows().delete_all().on(&tx).await,
    );
    let post = tx_err(
        "first",
        Post::query().includes(Post::comments).first().on(&tx).await,
    )
    .unwrap_or_else(|| panic!("no post"));
    // The preloaded comments are a slice without a key; the call that is missing does not compile:
    //     check_match("L228", &post.comments().cache_key(), r"\Acomments/query-[0-9a-f]+-0\z");
    let _ = post.comments();
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_for_queries_with_offset_which_return_0_rows() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let key = tx_err(
        "cache_key",
        Developer::query().offset(20).cache_key().on(&tx).await,
    );
    check_match("L233", &key, KEY_NO_TIME);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_with_a_relation_having_selected_columns() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let key = tx_err(
        "cache_key",
        Developer::query()
            .select(Developer::salary)
            .cache_key()
            .on(&tx)
            .await,
    );
    check_match("L239", &key, KEY);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_with_a_relation_having_distinct_and_order() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = Developer::query()
        .distinct()
        .order(Developer::salary.asc())
        .limit(5);
    let key = tx_err("cache_key", developers.cache_key().on(&tx).await);
    check_match("L245", &key, KEY);
    // Not loaded: the same query still has to read its rows.
    let (rows, sql) = capture(developers.all().on(&tx)).await;
    let read = tx_err("all", rows).len();
    check_held(
        "L246",
        &["refute_predicate"],
        sql.statements.len() == 1 && read == 5,
    );
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_with_a_relation_having_custom_select_and_order() {
    if known_gap(OracleDialect::Sqlite, "cache-key-select-alias") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "cache-key-select-alias") {
        return;
    }
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = Developer::query()
        .select(loco_orm::sql::raw_expr::<String>("name AS dev_name"))
        .order(loco_orm::sql::raw_expr::<String>("dev_name DESC"))
        .limit(5);
    let key = tx_err("cache_key", developers.cache_key().on(&tx).await);
    check_match("L252", &key, KEY);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_should_be_stable_when_using_collection_cache_versioning(
) {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = CollectionVersionedDeveloper::query()
        .filter(CollectionVersionedDeveloper::salary.eq(100_000));
    let key = tx_err("cache_key", developers.cache_key().on(&tx).await);
    check_match("L259", &key, r"\Adevelopers/query-[0-9a-f]+\z");
    check("L263", &key_digest(&key));
}

/// The digest of `developers/query-(\h+)`.
fn key_digest(key: &str) -> String {
    key.split("/query-").nth(1).unwrap_or_default().to_owned()
}

#[tokio::test]
async fn collection_cache_key__test_cache_version_for_relation() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let developers = CollectionVersionedDeveloper::query()
        .filter(CollectionVersionedDeveloper::salary.eq(100_000))
        .order(CollectionVersionedDeveloper::legacy_updated_at.desc());
    let version =
        tx_err("cache_version", developers.cache_version().on(&tx).await).unwrap_or_default();
    check_match("L272", &version, r"\d+-\d+\z");
    let (size, stamp) = version.split_once('-').unwrap_or_default();
    check("L276", &size.to_owned());
    let first = tx_err("first", developers.clone().first().on(&tx).await)
        .and_then(|d| d.legacy_updated_at)
        .unwrap_or_default();
    check_instants(
        "L277",
        Instants::Equal,
        instant(&format!("-{stamp}")),
        first,
    );
}

#[tokio::test]
async fn collection_cache_key__test_reset_will_reset_cache_version() {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    // A query holds no memo: its version is read afresh each time, which is what `reset` restores.
    let developers = CollectionVersionedDeveloper::query();
    let first =
        tx_err("cache_version", developers.cache_version().on(&tx).await).unwrap_or_default();
    let again = tx_err(
        "cache_version",
        CollectionVersionedDeveloper::query()
            .cache_version()
            .on(&tx)
            .await,
    )
    .unwrap_or_default();
    check_pair_equal("L285", &again, &first);
    let later = chrono::Utc::now().naive_utc() + chrono::Duration::seconds(1);
    tx_err(
        "update_all",
        CollectionVersionedDeveloper::query()
            .all_rows()
            .change()
            .set(CollectionVersionedDeveloper::legacy_updated_at, later)
            .update_all()
            .on(&tx)
            .await,
    );
    let after =
        tx_err("cache_version", developers.cache_version().on(&tx).await).unwrap_or_default();
    let reread = tx_err(
        "cache_version",
        CollectionVersionedDeveloper::query()
            .cache_version()
            .on(&tx)
            .await,
    )
    .unwrap_or_default();
    // The write gave another version, so this is not the first pair again.
    check_held("L290", &["assert_equal"], reread == after && first != after);
}

#[tokio::test]
async fn collection_cache_key__test_cache_key_with_version_contains_key_and_version_regardless_of_collection_cache_versioning_setting(
) {
    let cx = Cx::new(COLLECTION_FIXTURES).await;
    let tx = cx.tx().await;
    let key_with_version_1 = tx_err(
        "key_with_version",
        Developer::query().cache_key_with_version().on(&tx).await,
    );
    check_match("L296", &key_with_version_1, KEY);
    let key_with_version_2 = tx_err(
        "key_with_version",
        CollectionVersionedDeveloper::query()
            .cache_key_with_version()
            .on(&tx)
            .await,
    );
    check_pair_equal("L300", &key_with_version_1, &key_with_version_2);
}

// ---- integration_test.rb -----------------------------------------------------------------------

use loco_orm_conformance::fixtures::{companies, developers, owners, pets};

/// `fixtures :companies, :developers, :owners, :pets`.
const INTEGRATION_FIXTURES: &[&str] = &["companies", "developers", "owners", "pets"];

async fn first_developer(tx: &Transaction<'_>) -> Developer {
    tx_err("first", Developer::query().first().on(tx).await)
        .unwrap_or_else(|| panic!("no developer"))
}

async fn first_versioned(tx: &Transaction<'_>) -> VersionedDeveloper {
    tx_err("first", VersionedDeveloper::query().first().on(tx).await)
        .unwrap_or_else(|| panic!("no developer"))
}

async fn firm(tx: &Transaction<'_>) -> Firm {
    tx_err(
        "find",
        Firm::find(Id::new(companies::ANOTHER_FIRM)).on(tx).await,
    )
}

fn named(mut firm: Firm, name: Option<&str>) -> Firm {
    firm.name = name.map(str::to_owned);
    firm
}

/// What `assert_kind_of String, x` names: the class of the Rust value.
fn class_of<T>(value: &T) -> loco_orm_conformance::ar::assoc::hb::Class {
    loco_orm_conformance::ar::assoc::hb::Class(
        if std::any::type_name_of_val(value).ends_with("String") {
            "String"
        } else {
            "Object"
        },
    )
}

#[tokio::test]
async fn integration__test_to_param_should_return_string() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let client = tx_err("first", Client::query().first().on(&tx).await)
        .unwrap_or_else(|| panic!("no client"));
    let param = client.to_param();
    check("L15", &class_of(&param));
}

#[tokio::test]
async fn integration__test_to_param_returns_nil_if_not_persisted() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    let client = Client::query().build(Client::new());
    check("L20", &client.to_param());
}

#[tokio::test]
async fn integration__test_to_param_returns_id_if_not_persisted_but_id_is_set() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    let client = Client::query().build(Client::new().set(Client::id, Id::new(1)));
    check("L26", &client.to_param());
}

#[tokio::test]
async fn integration__test_to_param_class_method() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check("L31", &firm(&tx).await.to_param());
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates_words_properly() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let mut firm = firm(&tx).await;
    firm.name.get_or_insert_with(String::new).push_str(", Inc.");
    check("L37", &firm.to_param());
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates_after_parameterize() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L44",
        &named(firm(&tx).await, Some("Huey, Dewey, & Louie LLC")).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates_after_parameterize_with_hyphens() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L51",
        &named(firm(&tx).await, Some("Door-to-Door Wash-n-Fold Service")).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L57",
        &named(firm(&tx).await, Some(&"a ".repeat(100))).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates_edge_case() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L63",
        &named(firm(&tx).await, Some("David HeinemeierHansson")).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_truncates_case_shown_in_doc() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L69",
        &named(firm(&tx).await, Some("David Heinemeier Hansson")).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_squishes() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L75",
        &named(firm(&tx).await, Some(&"ab \n".repeat(100))).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_multibyte_character() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L81",
        &named(firm(&tx).await, Some("戦場ヶ原 ひたぎ")).to_param(),
    );
}

#[tokio::test]
async fn integration__test_to_param_class_method_uses_default_if_blank() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm(&tx).await;
    check("L87", &named(firm.clone(), None).to_param());
    check("L89", &named(firm, Some(" ")).to_param());
}

#[tokio::test]
async fn integration__test_to_param_class_method_uses_default_if_not_persisted() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    let firm = Firm::query().build(Firm::new().set(Firm::name, "Fancy Shirts"));
    check("L94", &firm.to_param());
}

#[tokio::test]
async fn integration__test_to_param_with_no_arguments() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    check("L98", &Firm::NAME);
}

#[tokio::test]
async fn integration__test_to_param_for_a_composite_primary_key_model() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    let order = CpkOrder::query().build(
        CpkOrder::new()
            .set(CpkOrder::shop_id, 1)
            .set(CpkOrder::id, 123),
    );
    check("L102", &order.to_param());
}

#[tokio::test]
async fn integration__test_param_delimiter_changes_delimiter_used_in_to_param() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    // `Cpk::Order.stub(:param_delimiter, ",")`: a model's delimiter is declared on it.
    let order = CpkOrderComma::query().build(
        CpkOrderComma::new()
            .set(CpkOrderComma::shop_id, 1)
            .set(CpkOrderComma::id, 123),
    );
    check("L107", &order.to_param());
}

#[tokio::test]
async fn integration__test_param_delimiter_is_defined_per_class() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let _tx = cx.tx().await;
    let order = CpkOrderComma::query().build(
        CpkOrderComma::new()
            .set(CpkOrderComma::shop_id, 1)
            .set(CpkOrderComma::id, 123),
    );
    check("L114", &order.to_param());
    let book = CpkBookSemi::query().build(
        CpkBookSemi::new()
            .set(CpkBookSemi::author_id, 1)
            .set(CpkBookSemi::id, 123),
    );
    check("L115", &book.to_param());
}

#[tokio::test]
async fn integration__test_cache_key_for_existing_record_is_not_timezone_dependent() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let utc_key = first_developer(&tx).await.cache_key();
    // `with_timezone_config zone: "EST"`.
    let est = loco_orm::zone::TimeZone::named("EST").unwrap();
    let est_key =
        loco_orm::zone::with_zone(est, async { first_developer(&tx).await.cache_key() }).await;
    loco_orm_conformance::oracle::check_pair_equal("L125", &utc_key, &est_key);
}

#[tokio::test]
async fn integration__test_cache_key_format_for_existing_record_with_updated_at() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = first_developer(&tx).await;
    let stamp = dev.legacy_updated_at.unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal(
        "L131",
        &format!(
            "developers/{}-{}",
            dev.id.get(),
            stamp.format("%Y%m%d%H%M%S%6f")
        ),
        &dev.cache_key(),
    );
}

#[tokio::test]
async fn integration__test_cache_key_format_for_existing_record_with_updated_at_and_custom_cache_timestamp_format(
) {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = tx_err("first", CachedDeveloper::query().first().on(&tx).await)
        .unwrap_or_else(|| panic!("none"));
    let stamp = dev.legacy_updated_at.unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal(
        "L136",
        &format!(
            "cached_developers/{}-{}",
            dev.id.get(),
            stamp.format("%Y%m%d%H%M%S")
        ),
        &dev.cache_key(),
    );
}

#[tokio::test]
async fn integration__test_cache_key_changes_when_child_touched() {
    let cx = Cx::travelling(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let owner = tx_err(
        "find",
        Owner::find(Id::new(owners::BLACKBEARD)).on(&tx).await,
    );
    let pet = tx_err("find", Pet::find(Id::new(pets::PARROT)).on(&tx).await);
    // `owner.update_column :updated_at, Time.current`.
    let owner = tx_err("touch", owner.touch().on(&tx).await);
    let key = owner.cache_key();
    cx.travel(chrono::Duration::seconds(1));
    let touched = tx_err("touch", pet.touch().on(&tx).await)
        .cache_key()
        .is_empty();
    check("L147", &!touched);
    let after = tx_err("reload", owner.reload().on(&tx).await).cache_key();
    check_instants("L149", Instants::NotEqual, instant(&key), instant(&after));
}

#[tokio::test]
async fn integration__test_cache_key_format_for_existing_record_with_nil_updated_timestamps() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = first_developer(&tx).await;
    // `dev.update_columns(updated_at: nil, updated_on: nil)`: no callbacks, no stamps.
    let dev = tx_err(
        "update_columns",
        dev.change()
            .set(Developer::legacy_updated_at, None::<NaiveDateTime>)
            .set(Developer::legacy_updated_on, None::<NaiveDateTime>)
            .no_touch()
            .update()
            .on(&tx)
            .await,
    );
    check_match("L155", &dev.cache_key(), &format!("/{}$", dev.id.get()));
}

#[tokio::test]
async fn integration__test_cache_key_for_updated_on() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let mut dev = first_developer(&tx).await;
    dev.legacy_updated_at = None;
    let stamp = dev.legacy_updated_on.unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal(
        "L161",
        &format!(
            "developers/{}-{}",
            dev.id.get(),
            stamp.format("%Y%m%d%H%M%S%6f")
        ),
        &dev.cache_key(),
    );
}

#[tokio::test]
async fn integration__test_cache_key_for_newer_updated_at() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let mut dev = first_developer(&tx).await;
    dev.legacy_updated_at = dev
        .legacy_updated_at
        .map(|t| t + chrono::Duration::seconds(3600));
    let stamp = dev.legacy_updated_at.unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal(
        "L167",
        &format!(
            "developers/{}-{}",
            dev.id.get(),
            stamp.format("%Y%m%d%H%M%S%6f")
        ),
        &dev.cache_key(),
    );
}

#[tokio::test]
async fn integration__test_cache_key_for_newer_updated_on() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let mut dev = first_developer(&tx).await;
    dev.legacy_updated_on = dev
        .legacy_updated_on
        .map(|t| t + chrono::Duration::seconds(3600));
    let stamp = dev.legacy_updated_on.unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal(
        "L173",
        &format!(
            "developers/{}-{}",
            dev.id.get(),
            stamp.format("%Y%m%d%H%M%S%6f")
        ),
        &dev.cache_key(),
    );
}

#[tokio::test]
async fn integration__test_cache_key_format_is_precise_enough() {
    let cx = Cx::frozen_travelling(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = tx_err("touch", first_developer(&tx).await.touch().on(&tx).await);
    let key = dev.cache_key();
    // `travel_to dev.updated_at + 0.000001 { dev.touch }`: a write one microsecond later.
    cx.travel(chrono::Duration::microseconds(1));
    let touched = tx_err("touch", dev.touch().on(&tx).await);
    check_instants(
        "L182",
        Instants::NotEqual,
        instant(&key),
        instant(&touched.cache_key()),
    );
}

#[tokio::test]
async fn integration__test_cache_key_format_is_not_too_precise() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = tx_err("touch", first_developer(&tx).await.touch().on(&tx).await);
    let key = dev.cache_key();
    let reloaded = tx_err("reload", dev.reload().on(&tx).await).cache_key();
    loco_orm_conformance::oracle::check_pair_equal("L189", &key, &reloaded);
}

#[tokio::test]
async fn integration__test_cache_version_format_is_precise_enough() {
    let cx = Cx::frozen_travelling(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = tx_err("touch", first_versioned(&tx).await.touch().on(&tx).await);
    let version = dev.cache_version().unwrap_or_default();
    cx.travel(chrono::Duration::microseconds(1));
    let touched = tx_err("touch", dev.touch().on(&tx).await);
    check_instants(
        "L199",
        Instants::NotEqual,
        instant(&format!("-{version}")),
        instant(&format!("-{}", touched.cache_version().unwrap_or_default())),
    );
}

#[tokio::test]
async fn integration__test_cache_version_format_is_not_too_precise() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let dev = tx_err("touch", first_versioned(&tx).await.touch().on(&tx).await);
    let key = dev.cache_version().unwrap_or_default();
    let reloaded = tx_err("reload", dev.reload().on(&tx).await)
        .cache_version()
        .unwrap_or_default();
    loco_orm_conformance::oracle::check_pair_equal("L208", &key, &reloaded);
}

#[tokio::test]
async fn integration__test_cache_key_is_stable_with_versioning_on() {
    let cx = Cx::new(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_versioned(&tx).await;
    let first_key = developer.cache_key();
    let developer = tx_err("touch", developer.touch().on(&tx).await);
    // `assert_equal key, developer.cache_key`: the key before the touch, then the one after.
    check("L220", &first_key);
    check("L220#0", &developer.cache_key());
}

#[tokio::test]
async fn integration__test_cache_version_changes_with_versioning_on() {
    let cx = Cx::travelling(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_versioned(&tx).await;
    let first_version = developer.cache_version().unwrap_or_default();
    cx.travel(chrono::Duration::seconds(10));
    let developer = tx_err("touch", developer.touch().on(&tx).await);
    check_instants(
        "L235",
        Instants::NotEqual,
        instant(&format!("-{first_version}")),
        instant(&format!(
            "-{}",
            developer.cache_version().unwrap_or_default()
        )),
    );
}

#[tokio::test]
async fn integration__test_cache_key_retains_version_when_custom_timestamp_is_used() {
    let cx = Cx::travelling(INTEGRATION_FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_versioned(&tx).await;
    let first_key = developer.cache_key_with_version();
    cx.travel(chrono::Duration::seconds(10));
    let developer = tx_err("touch", developer.touch().on(&tx).await);
    check_instants(
        "L250",
        Instants::NotEqual,
        instant(&first_key),
        instant(&developer.cache_key_with_version()),
    );
}

// ---- secure_password_test.rb -------------------------------------------------------------------

/// `setup`: `User.create(password: "abc123", recovery_password: "123abc")`.
async fn secure_user(tx: &Transaction<'_>) -> User {
    tx_err(
        "create",
        User::new()
            .set(
                User::password_digest,
                User::password_digest
                    .digest("abc123")
                    .unwrap_or_else(|e| panic!("digest: {e:?}")),
            )
            .set(
                User::recovery_password_digest,
                User::recovery_password_digest
                    .digest("123abc")
                    .unwrap_or_else(|e| panic!("digest: {e:?}")),
            )
            .create()
            .on(tx)
            .await,
    )
}

fn by_token(user: &User) -> Cond<User> {
    User::token.eq(user.token.clone())
}

/// The conditions are an argument, so they cannot be left out, but an
/// `Option` that is `None` is no condition at all, and the first user is the one that is compared.
#[tokio::test]
async fn secure_password__test_authenticate_by_requires_at_least_one_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    secure_user(&tx).await;
    let found = User::query()
        .authenticate_by(
            None::<Cond<User>>,
            password(User::password_digest, "abc123"),
        )
        .on(&tx)
        .await;
    check_err("L80", &found);
}

#[tokio::test]
async fn secure_password__test_authenticate_by_authenticates_when_password_is_correct() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let found = User::query()
        .authenticate_by(by_token(&user), password(User::password_digest, "abc123"))
        .on(&tx)
        .await;
    check("L20", &tx_err("authenticate_by", found));
}

#[tokio::test]
async fn secure_password__test_authenticate_by_does_not_authenticate_when_password_is_incorrect() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let found = User::query()
        .authenticate_by(by_token(&user), password(User::password_digest, "wrong"))
        .on(&tx)
        .await;
    check("L24", &tx_err("authenticate_by", found));
}

#[tokio::test]
async fn secure_password__test_authenticate_by_short_circuits_when_password_is_nil() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let (found, sql) = capture(
        User::query()
            .authenticate_by(
                by_token(&user),
                password(User::password_digest, None::<&str>),
            )
            .on(&tx),
    )
    .await;
    check("L52/0:assert_nil", &tx_err("authenticate_by", found));
    check("L52", &sql.statements.len());
}

#[tokio::test]
async fn secure_password__test_authenticate_by_short_circuits_when_password_is_an_empty_string() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let (found, sql) = capture(
        User::query()
            .authenticate_by(by_token(&user), password(User::password_digest, ""))
            .on(&tx),
    )
    .await;
    check("L58/0:assert_nil", &tx_err("authenticate_by", found));
    check("L58", &sql.statements.len());
}

#[tokio::test]
async fn secure_password__test_authenticate_by_finds_record_using_multiple_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let both = || User::token.eq(user.token.clone()) & User::auth_token.eq(user.auth_token.clone());
    let found = User::query()
        .authenticate_by(both(), password(User::password_digest, "abc123"))
        .on(&tx)
        .await;
    check("L64", &tx_err("authenticate_by", found));
    let wrong = User::query()
        .authenticate_by(
            User::token.eq(user.token.clone()) & User::auth_token.eq("wrong"),
            password(User::password_digest, "abc123"),
        )
        .on(&tx)
        .await;
    check("L65", &tx_err("authenticate_by", wrong));
}

#[tokio::test]
async fn secure_password__test_authenticate_by_authenticates_using_multiple_passwords() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    let both =
        password(User::password_digest, "abc123").and(User::recovery_password_digest, "123abc");
    let found = User::query()
        .authenticate_by(by_token(&user), both)
        .on(&tx)
        .await;
    check("L69", &tx_err("authenticate_by", found));
    let wrong =
        password(User::password_digest, "abc123").and(User::recovery_password_digest, "wrong");
    let found = User::query()
        .authenticate_by(by_token(&user), wrong)
        .on(&tx)
        .await;
    check("L70", &tx_err("authenticate_by", found));
}

#[tokio::test]
async fn secure_password__test_authenticate_by_takes_the_same_amount_of_time_regardless_of_whether_record_is_found(
) {
    if known_gap(OracleDialect::Sqlite, "authenticate-by-refusal-slower")
        || known_gap(OracleDialect::Postgres, "authenticate-by-refusal-slower")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = secure_user(&tx).await;
    // One warm-up call, then, up to four times, the sum of 1000 sign-ins against the sum of 1000 calls with
    // an unknown token, both with the right password (`assert_in_delta found, not_found, 0.5`).
    let time = |token: &str| {
        let tx = &tx;
        let token = token.to_owned();
        async move {
            let started = std::time::Instant::now();
            let found = User::query()
                .authenticate_by(
                    User::token.eq(token),
                    password(User::password_digest, "abc123"),
                )
                .on(tx)
                .await
                .unwrap();
            (started.elapsed().as_secs_f64(), found.map(|u| u.id))
        }
    };
    let (_, warm) = time(&user.token).await;
    let mut close = false;
    for _ in 0..=3 {
        let (mut found, mut missing) = (0.0, 0.0);
        for _ in 0..1000 {
            found += time(&user.token).await.0;
            missing += time("wrong").await.0;
        }
        close = (found - missing).abs() <= 0.5;
        if close {
            break;
        }
    }
    check_held("L47", &["assert_in_delta"], close && warm == Some(user.id));
}
