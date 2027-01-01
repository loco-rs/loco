//! Destroying rows of one owner that also hold each other (replies under replies of one topic): the destroy of the
//! first takes the next one with it, and the owner's goes on, as in Rails.
use loco_orm::{Callbacks, Chain, Op};

use super::*;

#[model(table_name = "own_th_boards")]
pub struct Board {
    pub id: Id<Board>,
    pub replies_count: i64,
}

#[model(table_name = "own_th_topics")]
#[has_many(replies: Reply, foreign_key = topic_id, dependent = delete)]
pub struct Topic {
    pub id: Id<Topic>,
}

#[model(table_name = "own_th_replies", callbacks)]
#[belongs_to(board: Board, counter_cache = replies_count)]
#[belongs_to(topic: Topic)]
#[has_many(answers: Reply, foreign_key = parent_id, dependent = delete)]
pub struct Reply {
    pub id: Id<Reply>,
    pub board_id: Id<Board>,
    pub topic_id: Id<Topic>,
    pub parent_id: Option<Id<Reply>>,
    pub hooks: String,
}

static RAN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn ran(hook: &str, reply: &Reply) {
    let mut ran = RAN.lock().unwrap();
    ran.push(format!("{}:{hook}{}", reply.hooks, reply.id));
}

/// What ran for the replies marked `of`, in order.
fn hooks(of: &str) -> Vec<String> {
    let ran = RAN.lock().unwrap();
    let of = format!("{of}:");
    ran.iter()
        .filter_map(|what| what.strip_prefix(&of).map(ToOwned::to_owned))
        .collect()
}

impl Callbacks for Reply {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_destroy(|reply| {
                ran("after", reply);
                Ok(())
            })
            .after_commit(|reply, op| {
                assert_eq!(op, Op::Delete);
                ran("commit", reply);
            });
    }
}

/// The same replies, whose version is checked.
#[model(table_name = "own_th_replies")]
#[has_many(answers: Versioned, foreign_key = parent_id, dependent = delete)]
pub struct Versioned {
    pub id: Id<Versioned>,
    pub parent_id: Option<Id<Versioned>>,
    #[lock_version]
    pub version: i64,
}

/// One topic with reply 1, reply 2 under it and reply 3 under that, all counted on the board.
async fn threads(name: &str) -> Vec<(Db, String)> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let of = format!("{name}{:?}", db.dialect());
        for sql in [
            "CREATE TABLE own_th_boards (id bigint PRIMARY KEY, replies_count bigint NOT NULL)"
                .to_owned(),
            "CREATE TABLE own_th_topics (id bigint PRIMARY KEY)".to_owned(),
            "CREATE TABLE own_th_replies (id bigint PRIMARY KEY, board_id bigint NOT NULL, \
             topic_id bigint NOT NULL, parent_id bigint, hooks text NOT NULL, \
             version bigint NOT NULL DEFAULT 0)"
                .to_owned(),
            "INSERT INTO own_th_boards VALUES (1, 3)".to_owned(),
            "INSERT INTO own_th_topics VALUES (1)".to_owned(),
            format!(
                "INSERT INTO own_th_replies (id, board_id, topic_id, parent_id, hooks) \
                 VALUES (1, 1, 1, NULL, '{of}'), (2, 1, 1, 1, '{of}'), (3, 1, 1, 2, '{of}')"
            ),
        ] {
            run(&db, &sql).await;
        }
        out.push((db, of));
    }
    out
}

/// Nothing is left, the board counted each reply once, and a commit callback ran once for each row that went.
async fn all_gone(db: &Db, of: &str) {
    assert_eq!(Reply::count().on(db).await.unwrap(), 0);
    let board = Board::find(1).on(db).await.unwrap();
    assert_eq!(board.replies_count, 0);
    let mut commits = hooks(of);
    commits.retain(|what| what.starts_with("commit"));
    commits.sort();
    assert_eq!(commits, ["commit1", "commit2", "commit3"]);
}

/// Rails runs `after_destroy` also for the copies whose row went with an earlier one.
#[tokio::test]
async fn an_owner_goes_with_children_that_hold_each_other() {
    for (db, of) in threads("own_th_owner").await {
        let topic = Topic::find(1).on(&db).await.unwrap();
        topic.destroy().on(&db).await.unwrap();
        assert_eq!(Topic::count().on(&db).await.unwrap(), 0);
        all_gone(&db, &of).await;
        let mut after = hooks(&of);
        after.retain(|what| what.starts_with("after"));
        assert_eq!(after, ["after3", "after2", "after1", "after2", "after3"]);
    }
}

#[tokio::test]
async fn destroy_all_passes_over_rows_an_earlier_one_took() {
    for (db, of) in threads("own_th_all").await {
        let gone = Reply::query().order(Reply::id.asc());
        let gone = gone.destroy_all().on(&db).await.unwrap();
        assert_eq!(gone.len(), 3);
        all_gone(&db, &of).await;
    }
    for (db, of) in threads("own_th_batches").await {
        let gone = Reply::query().in_batches().destroy_all().on(&db).await;
        assert_eq!(gone.unwrap(), 3);
        all_gone(&db, &of).await;
    }
    for (db, of) in threads("own_th_many").await {
        let topic = Topic::find(1).on(&db).await.unwrap();
        let gone = topic
            .related(Topic::replies)
            .destroy_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(gone.len(), 3);
        all_gone(&db, &of).await;
    }
}

/// A record the caller names is another matter: its row has to be there.
#[tokio::test]
async fn a_second_destroy_of_one_record_says_the_row_is_gone() {
    for (db, of) in threads("own_th_second").await {
        let reply = Reply::find(1).on(&db).await.unwrap();
        reply.clone().destroy().on(&db).await.unwrap();
        let again = reply.destroy().on(&db).await;
        assert!(matches!(again, Err(Error::NotFound { .. })), "{again:?}");
        all_gone(&db, &of).await;
    }
}

/// With a lock version Rails raises `StaleObjectError` for the copy whose row went.
#[tokio::test]
async fn a_versioned_row_that_went_is_stale() {
    for (db, _) in threads("own_th_stale").await {
        let all = Versioned::query().order(Versioned::id.asc());
        let all = all.destroy_all().on(&db).await;
        assert!(matches!(all, Err(Error::Stale { .. })), "{all:?}");
    }
}
