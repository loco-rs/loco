//! Record equality and hashing rows (D3604): `Unsaved` is `Eq + Hash` the way Rails' `==`, `eql?`
//! and `hash` treat new records (equal and hashed by model and key once the key is set, by
//! identity before), and `ByKey` gives a stored record the same (`[Topic.find(1)] & [..]`).
use std::collections::HashSet;
use std::hash::{BuildHasher, Hash};

use loco_orm::write::Unsaved;
use loco_orm::{ByKey, Model as _, NewRow};
use loco_orm_conformance::ar::assoc::t3::Topic as StiTopic;
use loco_orm_conformance::models::{CpkBook, Developer, Post};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// One hasher for every value of a test, so two hashes compare.
struct Hashes(std::collections::hash_map::RandomState);
impl Hashes {
    fn new() -> Self {
        Self(std::collections::hash_map::RandomState::new())
    }
    fn of<T: Hash>(&self, value: &T) -> u64 {
        self.0.hash_one(value)
    }
}

/// `Cpk::Book.new(..)` (`id: [1, 2]` is author 1, id 2): a new record from whatever the shape
/// sets (`PartialRow::new_record`), the key parts left out included.
async fn book(
    db: &impl Executor,
    author_id: Option<i32>,
    id: Option<i32>,
    title: Option<&str>,
) -> Unsaved<CpkBook> {
    let title = title.map(str::to_owned);
    let made = match (author_id, id) {
        (Some(a), Some(i)) => {
            CpkBook::new()
                .set(CpkBook::author_id, a)
                .set(CpkBook::id, i)
                .set(CpkBook::title, title)
                .new_record(db)
                .await
        }
        (Some(a), None) => {
            CpkBook::new()
                .set(CpkBook::author_id, a)
                .set(CpkBook::title, title)
                .new_record(db)
                .await
        }
        (None, Some(i)) => {
            CpkBook::new()
                .set(CpkBook::id, i)
                .set(CpkBook::title, title)
                .new_record(db)
                .await
        }
        (None, None) => {
            CpkBook::new()
                .set(CpkBook::title, title)
                .new_record(db)
                .await
        }
    };
    made.unwrap()
}

#[tokio::test]
async fn core__test_composite_pk_models_added_to_a_set() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut library = HashSet::new();
    // with primary key present
    library.insert(book(&tx, Some(1), Some(2), None).await);
    // duplicate
    library.insert(book(&tx, Some(1), Some(3), None).await);
    library.insert(book(&tx, Some(1), Some(3), None).await);
    // without primary key being set
    library.insert(book(&tx, None, None, Some("Book A")).await);
    library.insert(book(&tx, None, None, Some("Book B")).await);
    check("L272", &library.len());
}

#[tokio::test]
async fn core__test_composite_pk_models_equality() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b = |a, i, t| book(&tx, a, i, t);
    check(
        "L276",
        &(b(Some(1), Some(2), None).await == b(Some(1), Some(2), None).await),
    );
    check(
        "L278",
        &(b(Some(1), Some(2), None).await == b(Some(1), Some(3), None).await),
    );
    check(
        "L279",
        &(b(None, None, None).await == b(None, None, None).await),
    );
    check(
        "L280",
        &(b(None, None, Some("Book A")).await == b(None, None, Some("Book B")).await),
    );
    check(
        "L281",
        &(b(Some(1), None, None).await == b(Some(1), None, None).await),
    );
    check(
        "L282",
        &(b(Some(1), None, Some("Same title")).await == b(Some(1), None, Some("Same title")).await),
    );
}

#[tokio::test]
async fn core__test_composite_pk_models_hash() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let h = Hashes::new();
    let b = |a, i, t| book(&tx, a, i, t);
    let same = h.of(&b(Some(1), Some(2), None).await) == h.of(&b(Some(1), Some(2), None).await);
    check_held("L286", &["assert_equal"], same);
    let pairs = [
        ("L288", (Some(1), Some(2), None), (Some(1), Some(3), None)),
        ("L289", (None, None, None), (None, None, None)),
        (
            "L290",
            (None, None, Some("Book A")),
            (None, None, Some("Book B")),
        ),
        ("L291", (Some(1), None, None), (Some(1), None, None)),
        (
            "L292",
            (Some(1), None, Some("Same title")),
            (Some(1), None, Some("Same title")),
        ),
    ];
    for (key, (a1, i1, t1), (a2, i2, t2)) in pairs {
        let differ = h.of(&b(a1, i1, t1).await) != h.of(&b(a2, i2, t2).await);
        check_held(key, &["refute_equal"], differ);
    }
}

#[tokio::test]
async fn base__test_records_without_an_id_have_unique_hashes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let h = Hashes::new();
    let a = Post::new().new_record(&tx).await.unwrap();
    let b = Post::new().new_record(&tx).await.unwrap();
    check_held("L1779", &["refute_equal"], h.of(&a) != h.of(&b));
}

#[tokio::test]
async fn base__test_records_of_different_classes_have_different_hashes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let h = Hashes::new();
    let post = Post::new()
        .set(Post::id, Id::new(1))
        .new_record(&tx)
        .await
        .unwrap();
    let developer = Developer::new()
        .set(Developer::id, Id::new(1))
        .new_record(&tx)
        .await
        .unwrap();
    check_held("L1783", &["refute_equal"], h.of(&post) != h.of(&developer));
}

#[tokio::test]
async fn base__test_hashing() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `[Topic.find(1)] & [Topic.find(2).topic]`: Topic 2's `topic` is its parent row. The t3 `Topic`
    // reads `content` as Rails' YAML scalar.
    let second = StiTopic::find(Id::new(2)).on(&tx).await.unwrap();
    let parent = StiTopic::find(second.parent_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    let theirs: HashSet<ByKey<StiTopic>> = std::iter::once(ByKey(parent)).collect();
    let ours = [StiTopic::find(Id::new(1)).on(&tx).await.unwrap()];
    let both: Vec<StiTopic> = ours
        .into_iter()
        .filter(|t| theirs.contains(&ByKey(t.clone())))
        .collect();
    check("L660", &both);
}

/// `Topic.find(1)` puts one statement in the cache, and `Topic.find_by(id: 1)` finds it there: the prepared statements of
/// the connection, counted before and after.
#[tokio::test]
async fn core__test_find_by_cache_does_not_duplicate_entries() {
    use loco_orm_conformance::models::Topic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.initialize_find_by_cache`
    cx.db().clear_statement_cache().await;
    let size = || i64::try_from(cx.db().prepared_statements().len()).unwrap();
    let before = size();
    Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let after = size();
    check("L251", &(after - before));
    let found = Topic::find_by(Topic::id.eq(Id::new(1)))
        .on(&tx)
        .await
        .unwrap();
    // A lookup that found nothing would count as a difference.
    check("L254", &if found.is_some() { size() - after } else { -1 });
}
