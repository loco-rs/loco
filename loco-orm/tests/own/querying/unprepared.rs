//! Statements that are not prepared: every value stands in the text of the statement, and is still a value there.
use loco_orm::query_logs::{QueryLogs, Tag, TagName};
use loco_orm::raw;

use super::*;

#[model(table_name = "own_unprepared")]
pub struct Entry {
    pub id: Id<Entry>,
    pub title: String,
    pub rank: i64,
}

/// Texts that would be more than a value where they are read as SQL.
const HOSTILE: [&str; 12] = [
    "*/ OR 1=1 --",
    "*/ OR 1=1 /*",
    "' OR 1=1 --",
    "'' OR ''=''",
    "\\' OR 1=1 --",
    "$1",
    "?",
    "?1 $2",
    "$$ OR 1=1 $$",
    "\" OR 1=1 --",
    "a\n-- b\r\n/* c",
    "é*/✓'",
];

/// Each database, first with prepared statements and then without.
async fn sessions(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for prepared in [true, false] {
        for options in targets(&format!("{name}_{prepared}")).await {
            let options = options.max_connections(1).prepared_statements(prepared);
            let db = Db::connect_with(options).await.unwrap();
            run(
                &db,
                "CREATE TABLE own_unprepared (id bigint PRIMARY KEY, title text NOT NULL, rank bigint NOT NULL)",
            )
            .await;
            run(
                &db,
                "INSERT INTO own_unprepared VALUES (1, 'one', 1), (2, 'two', -2)",
            )
            .await;
            out.push(db);
        }
    }
    out
}

/// The notes a statement may carry: each holds what only means something outside a comment.
fn noted(query: Query<Entry>) -> Vec<Query<Entry>> {
    vec![
        query.clone().annotate("uses index $1"),
        query.clone().annotate("sure? ?1"),
        query.clone().annotate("the editor's list"),
        query.clone().annotate("a \"b"),
        query.clone().annotate("open $$ quote $a$"),
        query.clone().annotate("-- $1 ?"),
        query.clone().optimizer_hints("don't seqscan $1 ?"),
        query.clone().optimizer_hints("$1 ?").annotate("it's $1 ?"),
        query,
    ]
}

#[tokio::test]
async fn a_value_never_leaves_its_place_for_a_comment() {
    for db in sessions("own_qu_note").await {
        for text in HOSTILE {
            for query in noted(Entry::filter(Entry::title.eq(text)).limit(5)) {
                assert!(
                    query.clone().all().on(&db).await.unwrap().is_empty(),
                    "{text}"
                );
                assert_eq!(query.clone().count().on(&db).await.unwrap(), 0, "{text}");
            }
            for query in noted(Entry::filter(Entry::title.eq(text))) {
                assert_eq!(query.delete_all().on(&db).await.unwrap(), 0, "{text}");
            }
            for query in noted(Entry::filter(Entry::title.eq("one")).limit(5)) {
                let ids = query.ids().on(&db).await.unwrap();
                assert_eq!(ids, [Id::new(1)], "{text}");
            }
        }
        assert_eq!(Entry::query().count().on(&db).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn a_value_never_leaves_its_place_for_the_comment_of_the_query_log() {
    const REQUEST: TagName = TagName::new("request_id");
    for db in sessions("own_qu_log").await {
        for prepend in [true, false] {
            for id in [
                "$1 $2", "? ?1", "it's", "\"", "$$", "-- $1", "/* $1", "$1 */",
            ] {
                db.set_query_logs(
                    QueryLogs::new()
                        .prepend(prepend)
                        .tag(Tag::fixed(REQUEST, id)),
                );
                for text in HOSTILE {
                    let query = Entry::filter(Entry::title.eq(text));
                    assert!(
                        query.clone().all().on(&db).await.unwrap().is_empty(),
                        "{id}"
                    );
                    assert_eq!(query.delete_all().on(&db).await.unwrap(), 0, "{id}");
                }
                let query = Entry::filter(Entry::title.eq("two")).limit(1);
                assert_eq!(query.ids().on(&db).await.unwrap(), [Id::new(2)], "{id}");
            }
        }
    }
}

#[tokio::test]
async fn a_hostile_value_is_stored_and_found_as_it_is() {
    for db in sessions("own_qu_kept").await {
        for text in HOSTILE {
            let entry = Entry::find(1).on(&db).await.unwrap();
            let entry = entry
                .change()
                .set(Entry::title, text)
                .update()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(entry.title, text);
            let found = noted(Entry::filter(Entry::title.eq(text)).filter(Entry::rank.eq(1)));
            for query in found {
                let found = query.all().on(&db).await.unwrap();
                assert_eq!(found, std::slice::from_ref(&entry));
            }
        }
    }
}

/// `5 -$1` with -2 is not `5 --2`, which ends the statement.
#[tokio::test]
async fn a_value_does_not_join_what_stands_beside_it() {
    for db in sessions("own_qu_beside").await {
        let postgres = db.dialect() == Dialect::Postgres;
        let one = |n: usize| {
            if postgres {
                format!("${n}")
            } else {
                "?".to_owned()
            }
        };
        let query = |sql: String| raw::query::<(i64,)>(&sql);
        let sql = format!(
            "SELECT id FROM own_unprepared WHERE rank = -4 -{} AND id = {}",
            one(1),
            one(2)
        );
        let found = query(sql)
            .bind(-2_i64)
            .bind(1_i64)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found, [], "{:?}", db.dialect());
        let sql = format!("SELECT CAST(5 -{} AS bigint)", one(1));
        let found = query(sql).bind(-2_i64).all().on(&db).await.unwrap();
        assert_eq!(found, [(7,)]);
    }
}

/// Pieces of SQL that end, open or name something.
const PIECES: [&str; 26] = [
    "'", "''", "\"", "\\", "*/", "/*", "--", "\n", "\r", "$1", "$2", "$$", "$a$", "?", "?1", ":a",
    ";", "%", "_", "!", "E'", "U&'", " OR 1=1 ", ")", "é", "a",
];

struct Texts(u64);

impl Texts {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap()
    }
    fn text(&mut self) -> String {
        let pieces = 1 + self.below(6);
        (0..pieces)
            .map(|_| PIECES[self.below(PIECES.len())])
            .collect()
    }
}

/// A condition, its name, and which titles it takes.
type Case<'a> = (&'static str, Query<Entry>, Box<dyn Fn(&str) -> bool + 'a>);

/// Any text, in any place of a statement that takes a value, beside any comment, is that value.
#[tokio::test]
async fn any_text_in_any_place_is_a_value() {
    const TAG: TagName = TagName::new("request_id");
    for (nth, db) in sessions("own_qu_any").await.into_iter().enumerate() {
        let mut texts = Texts(0x9e37_79b9_7f4a_7c15);
        for round in 0..150 {
            let (text, other, note, hint) =
                (texts.text(), texts.text(), texts.text(), texts.text());
            let what =
                format!("database {nth}, round {round}: {text:?} {other:?} {note:?} {hint:?}");
            db.set_query_logs(
                QueryLogs::new()
                    .prepend(round % 2 == 0)
                    .tag(Tag::fixed(TAG, texts.text())),
            );
            run(&db, "DELETE FROM own_unprepared").await;
            for (id, title) in [(1, &text), (2, &other), (3, &"plain".to_owned())] {
                let new = Entry::new()
                    .set(Entry::id, Id::new(id))
                    .set(Entry::title, title.as_str());
                new.set(Entry::rank, -id)
                    .create()
                    .on(&db)
                    .await
                    .expect(&what);
            }
            let rows = [text.as_str(), other.as_str(), "plain"];
            let fold = |s: &str| s.to_ascii_lowercase();
            let raw_text = "/* ? it's */ title = ? -- isn't it?\n AND rank <> 5 -?";
            let raw_text = raw::condition(raw_text).bind(text.clone()).bind(-9_i64);
            let is = |row: &str| row == text;
            let conditions: Vec<Case<'_>> = vec![
                ("eq", Entry::filter(Entry::title.eq(&text)), Box::new(is)),
                (
                    "ne",
                    Entry::filter(Entry::title.ne(&text)),
                    Box::new(|row| row != text),
                ),
                (
                    "in",
                    Entry::filter(Entry::title.in_list([text.clone(), "plain".to_owned()])),
                    Box::new(|row| row == text || row == "plain"),
                ),
                (
                    "contains",
                    Entry::filter(Entry::title.contains(&text)),
                    Box::new(|row| row.contains(&text)),
                ),
                (
                    "starts",
                    Entry::filter(Entry::title.starts_with(&text)),
                    Box::new(|row| row.starts_with(&text)),
                ),
                (
                    "ends",
                    Entry::filter(Entry::title.ends_with(&text)),
                    Box::new(|row| row.ends_with(&text)),
                ),
                (
                    "ilike",
                    Entry::filter(Entry::title.ilike(loco_orm::LikePattern::literal(&text, '!'))),
                    Box::new(|row| fold(row) == fold(&text)),
                ),
                ("raw", Entry::filter(raw_text), Box::new(is)),
            ];
            let (note, hint): (&'static str, &'static str) = (note.leak(), hint.leak());
            for (name, query, matches) in conditions {
                let want: Vec<i64> = (1..)
                    .zip(rows)
                    .filter(|(_, r)| matches(r))
                    .map(|(id, _)| id)
                    .collect();
                let query = query
                    .annotate(note)
                    .optimizer_hints(hint)
                    .order(Entry::id.asc());
                let found = query.limit(9).pluck(Entry::rank).on(&db).await;
                let found: Vec<i64> = found.expect(&what).into_iter().map(|rank| -rank).collect();
                assert_eq!(found, want, "{name}, {what}");
            }
            let one = Entry::filter(Entry::id.eq(Id::new(3))).annotate(note);
            let set = one
                .change()
                .set(Entry::title, text.as_str())
                .update_all()
                .on(&db)
                .await;
            assert_eq!(set.expect(&what), 1, "{what}");
            let gone = Entry::filter(Entry::title.eq(&text))
                .annotate(note)
                .delete_all()
                .on(&db)
                .await;
            let left = usize::from(other != text);
            assert_eq!(gone.expect(&what), 3 - left as u64, "{what}");
        }
    }
}
