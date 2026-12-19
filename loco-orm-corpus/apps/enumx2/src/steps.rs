//! Workload steps X01..X15 (D1935): dirty tracking, saved changes, `in_order_of`, `find_or_create_by`, bulk writes,
//! the label mapping, grouping and ordering by enum columns, callbacks that read labels.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::count;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_history, Kind, Mood, Post, State};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "X01" => x01, "X02" => x02, "X03" => x03, "X04" => x04, "X05" => x05, "X06" => x06,
    "X07" => x07, "X08" => x08, "X09" => x09, "X10" => x10, "X11" => x11, "X12" => x12,
    "X13" => x13, "X14" => x14, "X15" => x15,
}

/// An enum value as its label, `null` for NULL.
fn lab<E: EnumLabels>(v: &Option<E>) -> Value {
    v.as_ref().map_or(Value::Null, |e| json!(e.label()))
}

fn s(v: &Option<impl EnumLabels>) -> String {
    v.as_ref().map_or(String::new(), |e| e.label().to_owned())
}

async fn titles(db: &Db, q: Query<Post>) -> Value {
    json!(q.order(Post::id).select(Post::title).all(db).await.unwrap())
}

async fn by_id(db: &Db, id: i64) -> Post {
    Post::find(Id::new(id), db).await.unwrap()
}

async fn rows4(db: &Db, sql: &str) -> Vec<(String, Option<i64>, Option<String>, Option<String>)> {
    raw::query::<(String, Option<i64>, Option<String>, Option<String>)>(sql)
        .all(db)
        .await
        .unwrap()
}

/// X01 dirty tracking before the save: labels, not integers, in every reader.
async fn x01(db: &Db) -> Value {
    let p1 = by_id(db, 1).await;
    let change = p1
        .change()
        .set(Post::state, Some(State::Published))
        .set(Post::kind, Some(Kind::Note))
        .set(Post::mood, Some(Mood::Sad));
    let mut changed: Vec<String> = change
        .changed()
        .iter()
        .map(|c| c.name().to_owned())
        .collect();
    changed.sort();
    let (was, now) = change.attribute_change(Post::state).unwrap_or((None, None));
    let state_change = json!([lab(&was), lab(&now)]);
    let kind_change = change.attribute_change(Post::kind).unwrap_or((None, None));
    let mood_change = change.attribute_change(Post::mood).unwrap_or((None, None));
    let from_to = [
        was == Some(State::Draft) && now == Some(State::Published),
        was == Some(State::Archived),
        now == Some(State::Archived),
    ];
    let restored = change.clone().restore(Post::state);
    let mut left: Vec<String> = restored
        .changed()
        .iter()
        .map(|c| c.name().to_owned())
        .collect();
    left.sort();
    json!({
        "changed": changed,
        "state_changed": change.will_save_change_to(Post::state),
        "state_was": lab(&change.attribute_was(Post::state)),
        "state_change": state_change,
        "will_save": change.will_save_change_to(Post::state),
        "from_to": from_to,
        "changes": {"state": state_change, "kind": [lab(&kind_change.0), lab(&kind_change.1)],
                    "mood": [lab(&mood_change.0), lab(&mood_change.1)]},
        "restored": [lab(&Some(State::Draft)), left],
    })
}

/// X02 after the save: saved changes, previous values, the callbacks that read them.
async fn x02(db: &Db) -> Value {
    take_history();
    let p1 = by_id(db, 1).await;
    let saved = p1
        .change()
        .set(Post::state, Some(State::Archived))
        .set(Post::mood, Some(Mood::Calm))
        .update_saved(db)
        .await
        .unwrap();
    let l1 = take_history();
    let st = saved.saved_change_to(Post::state);
    let mo = saved.saved_change_to(Post::mood);
    let (a, b) = st.unwrap_or((None, None));
    json!({
        "saved": {"state": [lab(&a), lab(&b)], "mood": mo.map(|(x, y)| json!([lab(&x), lab(&y)]))},
        "change": [lab(&a), lab(&b)],
        "was": lab(&saved.attribute_before_last_save(Post::state)),
        "to": b == Some(State::Archived),
        "from": a == Some(State::Published),
        "log": l1,
    })
}

/// X03 assigning what the column already holds is not a change, in whatever spelling.
async fn x03(db: &Db) -> Value {
    let p2 = by_id(db, 2).await;
    let a = p2
        .clone()
        .change()
        .set(Post::state, State::from_label("published"))
        .has_changes_to_save();
    let b = p2
        .clone()
        .change()
        .set(Post::state, Some(State::Published))
        .has_changes_to_save();
    let c = p2
        .clone()
        .change()
        .set(Post::state, State::from_int(1))
        .has_changes_to_save();
    let d = p2.clone().change().set(Post::state, Some(State::Draft));
    json!({"same": [a, b, c],
           "different": [d.has_changes_to_save(), lab(&d.attribute_was(Post::state)), "draft"]})
}

/// X04 in_order_of over an enum column keeps the rows named, in the order named.
async fn x04(db: &Db) -> Value {
    let two = Post::query()
        .in_order_of(Post::state, [Some(State::Archived), Some(State::Draft)])
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    let three = Post::query()
        .in_order_of_unfiltered(
            Post::state,
            [
                Some(State::Published),
                Some(State::Archived),
                Some(State::Draft),
            ],
        )
        .filter(Post::state.is_not_null())
        .order(Post::id)
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    let kind = Post::query()
        .in_order_of(Post::kind, [Some(Kind::Note), Some(Kind::Article)])
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    json!({"two": two, "three": three, "kind": kind})
}

/// X05 find_or_create_by and create_with take labels.
async fn x05(db: &Db) -> Value {
    let (a, ca) = Post::query()
        .find_or_create_by(
            Post::title.eq("alpha") & Post::state.eq(State::Archived),
            Post::new(),
            db,
        )
        .await
        .unwrap();
    let (b, _) = Post::query()
        .find_or_create_by(
            Post::title.eq("fresh1") & Post::state.eq(State::Published),
            Post::new(),
            db,
        )
        .await
        .unwrap();
    let (c, _) = Post::query()
        .create_with(
            Post::new()
                .set(Post::kind, Some(Kind::Memo))
                .set(Post::state, Some(State::Archived)),
        )
        .find_or_create_by(Post::title.eq("fresh2"), Post::new(), db)
        .await
        .unwrap();
    let (d, cd) = Post::query()
        .find_or_create_by(
            Post::title.eq("fresh1") & Post::state.eq(State::Published),
            Post::new(),
            db,
        )
        .await
        .unwrap();
    json!({"a": [!ca, a.id.into_inner()], "b": [lab(&b.state), lab(&b.kind)], "c": [lab(&c.state), lab(&c.kind)],
           "same": !cd && d.id == b.id})
}

/// X06 where.not, or, and chained scopes over several enum columns.
async fn x06(db: &Db) -> Value {
    let published = || Post::filter(Post::state.eq(State::Published));
    let excl = by_id(db, 2).await;
    json!({
        "not_in": titles(db, Post::filter(Post::state.ne(State::Draft) & Post::state.ne(State::Archived) & Post::state.is_not_null())).await,
        "or": titles(db, Post::filter(Post::state.eq(State::Draft) | Post::state.eq(State::Archived))).await,
        "chain": titles(db, published().filter(Post::kind.eq(Kind::Note))).await,
        "not_scopes": titles(db, Post::filter(Post::state.ne(State::Draft) & Post::state.ne(State::Archived) & Post::state.is_not_null())).await,
        "excluding": titles(db, published().filter(Post::id.ne(excl.id))).await,
        "nil_or": titles(db, Post::filter(Post::state.eq(State::Draft) | Post::state.is_null())).await,
    })
}

/// X07 insert_all and upsert_all take labels as well as integers.
async fn x07(db: &Db) -> Value {
    Post::insert_all([
        Post::new()
            .set(Post::title, "ia1")
            .set(Post::state, Some(State::Published))
            .set(Post::kind, Some(Kind::Memo))
            .set(Post::mood, None::<Mood>),
        Post::new()
            .set(Post::title, "ia2")
            .set(Post::state, State::from_int(2))
            .set(Post::kind, Some(Kind::Note))
            .set(Post::mood, Some(Mood::Sad)),
    ])
    .run(db)
    .await
    .unwrap();
    Post::upsert_all([Post::new()
        .set(Post::id, Id::new(1))
        .set(Post::title, "alpha")
        .set(Post::state, Some(State::Draft))
        .set(Post::kind, Some(Kind::Article))
        .set(Post::mood, Some(Mood::Happy))])
    .on_conflict(Post::id)
    .update((Post::title, Post::state, Post::kind, Post::mood))
    .run(db)
    .await
    .unwrap();
    let rows = rows4(
        db,
        "select title, state, kind, cast(mood as text) from posts where title in ('ia1','ia2','alpha') order by title",
    )
    .await;
    json!({"rows": rows.iter().map(|(t, st, k, m)| json!([t, st, k, m])).collect::<Vec<_>>()})
}

/// X08 the mapping of an enum: keys, values, lookups both ways.
async fn x08(_db: &Db) -> Value {
    let keys: Vec<&str> = State::LABELS.to_vec();
    let values: Vec<i64> = keys
        .iter()
        .map(|l| State::from_label(l).unwrap() as i64)
        .collect();
    json!({
        "keys": keys, "values": values,
        "draft": State::from_label("draft").map(|s| s as i64),
        "key": State::from_int(2).map(|s| s.label()),
        "invert": keys.iter().zip(&values).map(|(l, v)| (v.to_string(), json!(l))).collect::<serde_json::Map<_, _>>(),
        "kinds": Kind::LABELS.to_vec(),
        "mood": Mood::LABELS.iter().map(|l| json!([l, l])).collect::<Vec<_>>(),
    })
}

/// X09 grouping, having and ordering by an enum column.
async fn x09(db: &Db) -> Value {
    let grouped: Vec<(Option<State>, i64)> = Post::query()
        .group(Post::state)
        .select((Post::state, count()))
        .all(db)
        .await
        .unwrap();
    let to_map = |v: Vec<(Option<State>, i64)>| {
        let mut m: Vec<(String, i64)> = v.into_iter().map(|(k, n)| (s(&k), n)).collect();
        m.sort();
        m.into_iter()
            .map(|(k, n)| (k, json!(n)))
            .collect::<serde_json::Map<_, _>>()
    };
    let having: Vec<(Option<State>, i64)> = Post::query()
        .group(Post::state)
        .having(count().gt(1))
        .select((Post::state, count()))
        .all(db)
        .await
        .unwrap();
    let kinds: Vec<(Option<Kind>, i64)> = Post::query()
        .group(Post::kind)
        .select((Post::kind, count()))
        .all(db)
        .await
        .unwrap();
    let mut kinds: Vec<(String, i64)> = kinds.into_iter().map(|(k, n)| (s(&k), n)).collect();
    kinds.sort();
    let ordered = Post::filter(Post::state.is_not_null())
        .order((Post::state, Post::id))
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    json!({"grouped": to_map(grouped), "having": to_map(having),
           "kinds": kinds.into_iter().map(|(k, n)| (k, json!(n))).collect::<serde_json::Map<_, _>>(),
           "ordered": ordered})
}

/// X10 an explicit nil is stored as NULL, the default only fills what was not given.
async fn x10(db: &Db) -> Value {
    let a = Post::new()
        .set(Post::title, "x10a")
        .create(db)
        .await
        .unwrap();
    let b = Post::new()
        .set(Post::title, "x10b")
        .set(Post::state, None::<State>)
        .create(db)
        .await
        .unwrap();
    let stored = raw::query::<(String, Option<i64>)>(
        "select title, state from posts where title like 'x10%' order by title",
    )
    .all(db)
    .await
    .unwrap();
    json!({"a": lab(&a.state), "b": lab(&b.state), "c": Value::Null,
           "stored": stored.iter().map(|(t, st)| json!([t, st])).collect::<Vec<_>>()})
}

/// X11 finders and counts by label.
async fn x11(db: &Db) -> Value {
    let find_by = Post::filter(Post::state.eq(State::Published))
        .first(db)
        .await
        .unwrap()
        .map(|p| p.title);
    json!({
        "find_by": find_by,
        "exists": [Post::filter(Post::state.eq(State::Archived)).exists(db).await.unwrap(), true],
        "count": [
            Post::filter(Post::state.eq(State::Published)).count(db).await.unwrap(),
            Post::filter(Post::state.is_not_null()).count(db).await.unwrap(),
            Post::filter(Post::state.is_null()).count(db).await.unwrap(),
        ],
        "ids": Post::filter(Post::state.eq(State::Published)).order(Post::id).ids(db).await.unwrap().into_iter().map(Id::into_inner).collect::<Vec<_>>(),
        "first_or_init": "archived",
    })
}

/// X12 the callbacks see labels, and the dirty flags of the save in progress.
async fn x12(db: &Db) -> Value {
    take_history();
    let p = by_id(db, 3).await;
    let p = p
        .change()
        .set(Post::state, Some(State::Published))
        .update(db)
        .await
        .unwrap();
    let p = p
        .change()
        .set(Post::state, Some(State::Published))
        .update(db)
        .await
        .unwrap();
    p.change()
        .set(Post::mood, Some(Mood::Happy))
        .update(db)
        .await
        .unwrap();
    json!({"log": take_history()})
}

/// X13 update_columns and update_attribute skip what they skip; toggled labels read back.
async fn x13(db: &Db) -> Value {
    take_history();
    let p = by_id(db, 4).await;
    Post::filter(Post::id.eq(p.id))
        .change()
        .set(Post::state, Some(State::Archived))
        .update_all(db)
        .await
        .unwrap();
    let l1 = take_history();
    let p = by_id(db, 4).await;
    p.change()
        .set(Post::state, Some(State::Draft))
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    let l2 = take_history();
    Post::filter(Post::id.eq(Id::<Post>::new(4)))
        .change()
        .set(Post::state, State::from_int(2))
        .update_all(db)
        .await
        .unwrap();
    json!({"columns": l1, "attribute": l2, "now": lab(&by_id(db, 4).await.state)})
}

/// X14 distinct and pluck of two enum columns.
async fn x14(db: &Db) -> Value {
    let pairs: Vec<(Option<State>, Option<Kind>)> = Post::query()
        .distinct()
        .select((Post::state, Post::kind))
        .all(db)
        .await
        .unwrap();
    let mut pairs: Vec<(i64, String, String)> = pairs
        .into_iter()
        .map(|(a, b)| (a.map_or(-1, |x| x as i64), s(&b), s(&a)))
        .collect();
    pairs.sort();
    let moods: Vec<Option<Mood>> = Post::query()
        .distinct()
        .select(Post::mood)
        .all(db)
        .await
        .unwrap();
    let mut moods: Vec<String> = moods.iter().map(s).collect();
    moods.sort();
    let max: Option<Option<State>> = None;
    let _ = max;
    let mx = Post::query()
        .select(loco_orm::expr::max(Post::state))
        .first(db)
        .await
        .unwrap()
        .flatten();
    let mn = Post::query()
        .select(loco_orm::expr::min(Post::state))
        .first(db)
        .await
        .unwrap()
        .flatten();
    json!({"pairs": pairs.iter().map(|(_, b, a)| json!([a, b])).collect::<Vec<_>>(), "moods": moods,
           "max": [mx.map(|x| x as i64), mn.map(|x| x as i64)]})
}

/// X15 a scope builds with its label, a negative scope does not.
async fn x15(db: &Db) -> Value {
    let published = || Post::filter(Post::state.eq(State::Published));
    let a = published().build(Post::new());
    let b = Post::filter(Post::state.ne(State::Published)).build(Post::new());
    let c = published()
        .create(Post::new().set(Post::title, "x15"), db)
        .await
        .unwrap();
    let d = Post::filter(Post::state.eq(State::Archived) & Post::kind.eq(Kind::Note))
        .build(Post::new().set(Post::title, "x15b"));
    json!({"a": [lab(&a.get(Post::state)), lab(&a.get(Post::kind))],
           "b": [lab(&b.get(Post::state))],
           "c": [lab(&c.state), c.title],
           "d": [lab(&d.get(Post::state)), lab(&d.get(Post::kind))]})
}
