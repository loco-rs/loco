//! Workload steps S01..S14.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{count, max, min};
use loco_orm::prelude::*;
use loco_orm::validate;
use serde_json::{json, Value};

use crate::schema::{Grade, Kind, Level, Mood, Post, Review, Stage, State, Tier, Visibility};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "S01" => s01, "S02" => s02, "S03" => s03, "S04" => s04, "S05" => s05, "S06" => s06,
    "S07" => s07, "S08" => s08, "S09" => s09, "S10" => s10, "S11" => s11, "S12" => s12,
    "S13" => s13, "S14" => s14,
}

/// An enum value as its label, `null` for NULL.
fn lab<E: EnumLabels>(v: &Option<E>) -> Value {
    v.as_ref().map_or(Value::Null, |e| json!(e.label()))
}

async fn titles(db: &Db, q: Query<Post>) -> Value {
    json!(q.order(Post::id).select(Post::title).all(db).await.unwrap())
}

/// `select_rows`: every column as JSON.
async fn rows2(db: &Db, sql: &str) -> Value {
    let rows = raw::query::<(i64, Option<i64>)>(sql).all(db).await.unwrap();
    json!(rows.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())
}

async fn find(db: &Db, title: &str) -> Post {
    Post::filter(Post::title.eq(title))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn by_id(db: &Db, id: i64) -> Post {
    Post::find(Id::new(id), db).await.unwrap()
}

/// S01 the attribute default of an integer enum, and what an insert stores.
async fn s01(db: &Db) -> Value {
    let a = Post::new()
        .set(Post::title, "s01a")
        .create(db)
        .await
        .unwrap();
    let b = Post::new()
        .set(Post::title, "s01b")
        .set(Post::state, Some(State::Published))
        .create(db)
        .await
        .unwrap();
    let stored = raw::query::<(String, Option<i64>)>(
        "select title, state from posts where title like 's01%' order by id",
    )
    .all(db)
    .await
    .unwrap();
    json!({"new": lab(&a.state), "created": [lab(&a.state), lab(&b.state)],
           "stored": stored.iter().map(|(t, s)| json!([t, s])).collect::<Vec<_>>()})
}

/// S02 integer backing: assign by label, string, integer.
async fn s02(db: &Db) -> Value {
    by_id(db, 1)
        .await
        .change()
        .set(Post::state, Some(State::Archived))
        .update(db)
        .await
        .unwrap();
    by_id(db, 2)
        .await
        .change()
        .set(Post::state, State::from_label("draft"))
        .update(db)
        .await
        .unwrap();
    by_id(db, 3)
        .await
        .change()
        .set(Post::state, State::from_int(1))
        .update(db)
        .await
        .unwrap();
    let labels = Post::filter(Post::id.in_list([1, 2, 3].map(Id::new)))
        .order(Post::id)
        .all(db)
        .await
        .unwrap();
    json!({"labels": labels.iter().map(|p| lab(&p.state)).collect::<Vec<_>>(),
           "stored": rows2(db, "select id, state from posts where id in (1,2,3) order by id").await})
}

/// S03 string backing: the label is the stored text; nil stays nil.
async fn s03(db: &Db) -> Value {
    by_id(db, 3)
        .await
        .change()
        .set(Post::kind, Some(Kind::Memo))
        .update(db)
        .await
        .unwrap();
    by_id(db, 4)
        .await
        .change()
        .set(Post::kind, None)
        .update(db)
        .await
        .unwrap();
    let posts = Post::filter(Post::id.le(Id::new(6)))
        .order(Post::id)
        .all(db)
        .await
        .unwrap();
    let stored =
        raw::query::<(i64, Option<String>)>("select id, kind from posts where id <= 6 order by id")
            .all(db)
            .await
            .unwrap();
    json!({"kinds": posts.iter().map(|p| lab(&p.kind)).collect::<Vec<_>>(),
           "stored": stored.iter().map(|(i, k)| json!([i, k])).collect::<Vec<_>>()})
}

/// S04 scopes and the `not_` scopes, chained. Rails: `where(state: :draft)` and `where.not(..)`.
async fn s04(db: &Db) -> Value {
    json!({
        "published": titles(db, Post::filter(Post::state.eq(State::Published))).await,
        "not_published": titles(db, Post::filter(Post::state.ne(State::Published))).await,
        "draft": titles(db, Post::filter(Post::state.eq(State::Draft))).await,
        "not_draft": titles(db, Post::filter(Post::state.ne(State::Draft))).await,
        "article": titles(db, Post::filter(Post::kind.eq(Kind::Article))).await,
        "not_note": titles(db, Post::filter(Post::kind.ne(Kind::Note))).await,
        "chain": titles(db, Post::filter(Post::state.ne(State::Draft)).filter(Post::state.ne(State::Archived))).await,
    })
}

/// S05 predicates and bang setters.
async fn s05(db: &Db) -> Value {
    let p = find(db, "beta").await;
    let preds = |p: &Post| {
        [
            p.state == Some(State::Draft),
            p.state == Some(State::Published),
            p.state == Some(State::Archived),
        ]
    };
    let before = preds(&p);
    let p = p
        .change()
        .set(Post::state, Some(State::Archived))
        .update(db)
        .await
        .unwrap();
    let after = (
        preds(&p),
        by_id(db, *p.id.get()).await.state == Some(State::Archived),
    );
    let p = p
        .change()
        .set(Post::state, Some(State::Published))
        .update(db)
        .await
        .unwrap();
    json!({"before": before, "after": [after.0[0], after.0[1], after.0[2], after.1],
           "back": lab(&by_id(db, *p.id.get()).await.state),
           "kind": [p.kind == Some(Kind::Note), p.kind == Some(Kind::Article)]})
}

/// S06 `prefix: true`.
async fn s06(db: &Db) -> Value {
    let p = find(db, "alpha").await;
    let pred = [p.level == Some(Level::Low), p.level == Some(Level::High)];
    let high = titles(db, Post::filter(Post::level.eq(Level::High))).await;
    let not_low = titles(db, Post::filter(Post::level.ne(Level::Low))).await;
    let p = p
        .change()
        .set(Post::level, Some(Level::High))
        .update(db)
        .await
        .unwrap();
    json!({"high": high, "not_low": not_low, "pred": pred,
           "bang": [lab(&by_id(db, *p.id.get()).await.level), p.level == Some(Level::High)]})
}

/// S07 `suffix: true`, a custom prefix and a custom suffix.
async fn s07(db: &Db) -> Value {
    let p = find(db, "gamma").await;
    let pred = [
        p.tier == Some(Tier::Free),
        p.stage == Some(Stage::Early),
        p.grade == Some(Grade::Gold),
    ];
    let queries = json!({
        "free_tier": titles(db, Post::filter(Post::tier.eq(Tier::Free))).await,
        "not_paid_tier": titles(db, Post::filter(Post::tier.ne(Tier::Paid))).await,
        "phase_late": titles(db, Post::filter(Post::stage.eq(Stage::Late))).await,
        "not_phase_early": titles(db, Post::filter(Post::stage.ne(Stage::Early))).await,
        "silver_medal": titles(db, Post::filter(Post::grade.eq(Grade::Silver))).await,
        "not_gold_medal": titles(db, Post::filter(Post::grade.ne(Grade::Gold))).await,
    });
    let p = p
        .change()
        .set(Post::tier, Some(Tier::Paid))
        .set(Post::stage, Some(Stage::Late))
        .set(Post::grade, Some(Grade::Silver))
        .update(db)
        .await
        .unwrap();
    let q = by_id(db, *p.id.get()).await;
    let mut out = queries;
    out["pred"] = json!(pred);
    out["bang"] = json!([lab(&q.tier), lab(&q.stage), lab(&q.grade)]);
    out
}

/// S08 `scopes: false`, `instance_methods: false`: the column still maps and `where` works.
async fn s08(db: &Db) -> Value {
    let p = find(db, "alpha").await;
    let p = p
        .change()
        .set(Post::visibility, Some(Visibility::Priv))
        .update(db)
        .await
        .unwrap();
    json!({"pub": titles(db, Post::filter(Post::visibility.eq(Visibility::Pub))).await,
           "priv": titles(db, Post::filter(Post::visibility.eq(Visibility::Priv))).await,
           "value": lab(&by_id(db, *p.id.get()).await.visibility),
           "stored": rows2(db, "select id, visibility from posts where id <= 6 order by id").await})
}

/// S09 `validate: true`: a bad value is a validation error, not an exception.
async fn s09(db: &Db) -> Value {
    // The input is outside text: `validate::enum_label` is the `validate: true` check.
    let bad = validate::enum_label::<Review>(Some("bogus"));
    let errors: Vec<Value> = match &bad {
        Err(kind) => vec![json!(["review", kind.code()])],
        Ok(_) => vec![],
    };
    // A failed validation saves nothing.
    let saved = match bad {
        Ok(review) => Post::new()
            .set(Post::title, "s09")
            .set(Post::review, review)
            .create(db)
            .await
            .is_ok(),
        Err(_) => false,
    };
    let good = validate::enum_label::<Review>(Some("ok"));
    let good_valid = good.is_ok();
    // Without `validate: true` an invalid label is an `ArgumentError` on assignment.
    let raised = match State::from_label("bogus") {
        Some(_) => Value::Null,
        None => json!({"error": "validation:invalid_enum"}),
    };
    let count = Post::filter(Post::title.in_list(["s09", "s09ok", "s09x"].map(String::from)))
        .count(db)
        .await
        .unwrap();
    json!({"valid": errors.is_empty(), "errors": errors, "saved": saved, "raised": raised,
           "good_valid": good_valid, "count": count})
}

/// S10 `where` with a symbol, a string, an array, nil, and `where.not`.
async fn s10(db: &Db) -> Value {
    let from = |labels: &[&str]| -> Vec<State> {
        labels
            .iter()
            .map(|l| State::from_label(l).unwrap())
            .collect()
    };
    json!({
        "symbol": titles(db, Post::filter(Post::state.eq(State::from_label("published").unwrap()))).await,
        "string": titles(db, Post::filter(Post::state.eq(State::from_label("published").unwrap()))).await,
        "array": titles(db, Post::filter(Post::state.in_list(from(&["draft", "archived"])))).await,
        "mixed": titles(db, Post::filter(Post::state.in_list(from(&["draft", "published"])))).await,
        "nil": titles(db, Post::filter(Post::state.is_null())).await,
        "kind_nil": titles(db, Post::filter(Post::kind.is_null())).await,
        "not": titles(db, Post::filter(Post::state.ne(State::Draft))).await,
        "not_array": titles(db, Post::filter(Post::state.not_in_list(from(&["draft", "published"])))).await,
        "kind": titles(db, Post::filter(Post::kind.in_list([Kind::Note, Kind::Memo]))).await,
        "or_nil": titles(db, Post::filter(Post::kind.eq(Kind::Article)).or(Post::filter(Post::kind.is_null()))).await,
    })
}

/// S11 enum keys in group, pluck, order, distinct, min and max.
async fn s11(db: &Db) -> Value {
    let group = Post::query()
        .group(Post::state)
        .select((Post::state, count()))
        .all(db)
        .await
        .unwrap();
    let mut by_state: Vec<(String, i64)> = group
        .iter()
        .map(|(s, n)| {
            (
                s.as_ref().map_or(String::new(), |s| s.label().to_owned()),
                *n,
            )
        })
        .collect();
    by_state.sort();
    let group_kind = Post::query()
        .group(Post::kind)
        .select((Post::kind, count()))
        .all(db)
        .await
        .unwrap();
    let mut by_kind: Vec<(String, i64)> = group_kind
        .iter()
        .map(|(k, n)| {
            (
                k.as_ref().map_or(String::new(), |k| k.label().to_owned()),
                *n,
            )
        })
        .collect();
    by_kind.sort();
    let obj = |v: Vec<(String, i64)>| {
        // Rails: a NULL group is the key `nil`, printed as the empty key by `to_s`.
        Value::Object(v.into_iter().map(|(k, n)| (k, json!(n))).collect())
    };
    let first6 = Post::filter(Post::id.le(Id::new(6)))
        .order(Post::id)
        .all(db)
        .await
        .unwrap();
    let two = Post::query()
        .order(Post::id)
        .limit(3)
        .select((Post::title, Post::kind))
        .all(db)
        .await
        .unwrap();
    let mut distinct = Post::query()
        .select(Post::state)
        .distinct()
        .all(db)
        .await
        .unwrap();
    distinct.sort_by_key(|s| s.as_ref().map(DbIntEnum::as_int));
    let ordered = Post::filter(Post::state.is_not_null())
        .order(Post::state)
        .order(Post::id)
        .limit(6)
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    let min = Post::query()
        .select(min(Post::state))
        .first(db)
        .await
        .unwrap()
        .flatten();
    let max_level = Post::query()
        .select(max(Post::level))
        .first(db)
        .await
        .unwrap()
        .flatten();
    json!({"group": obj(by_state), "group_kind": obj(by_kind),
           "pluck": first6.iter().map(|p| lab(&p.state)).collect::<Vec<_>>(),
           "pluck_two": two.iter().map(|(t, k)| json!([t, lab(k)])).collect::<Vec<_>>(),
           "distinct": distinct.iter().map(lab).collect::<Vec<_>>(),
           "order": ordered, "min": min.map(|s| s.as_int()), "max_level": max_level.map(|l| l.as_int())})
}

/// S12 an enum on a PostgreSQL enum type (a checked text column on SQLite).
async fn s12(db: &Db) -> Value {
    Post::new()
        .set(Post::title, "s12")
        .set(Post::mood, Some(Mood::Calm))
        .create(db)
        .await
        .unwrap();
    let group = Post::query()
        .group(Post::mood)
        .select((Post::mood, count()))
        .all(db)
        .await
        .unwrap();
    let mut by_mood: Vec<(String, i64)> = group
        .iter()
        .map(|(m, n)| {
            (
                m.as_ref().map_or(String::new(), |m| m.label().to_owned()),
                *n,
            )
        })
        .collect();
    by_mood.sort();
    let stored = raw::query::<(String, Option<String>)>(
        "select title, cast(mood as text) from posts where title in ('alpha','s12','delta') order by id",
    )
    .all(db)
    .await
    .unwrap();
    json!({"happy": titles(db, Post::filter(Post::mood.eq(Mood::Happy))).await,
           "not_sad": titles(db, Post::filter(Post::mood.ne(Mood::Sad))).await,
           "calm": titles(db, Post::filter(Post::mood.eq(Mood::Calm))).await,
           "where": titles(db, Post::filter(Post::mood.in_list([Mood::Sad, Mood::Calm]))).await,
           "nil": titles(db, Post::filter(Post::mood.is_null())).await,
           "group": Value::Object(by_mood.into_iter().map(|(k, n)| (k, json!(n))).collect()),
           "stored": stored.iter().map(|(t, m)| json!([t, m])).collect::<Vec<_>>()})
}

/// S13 `update_all`, `update_columns`, build through a scope.
async fn s13(db: &Db) -> Value {
    let moved = Post::filter(Post::state.eq(State::Published))
        .change()
        .set(Post::state, Some(State::Archived))
        .update_all(db)
        .await
        .unwrap();
    let alpha = find(db, "alpha").await;
    let cols = alpha
        .change()
        .set(Post::kind, Some(Kind::Note))
        .set(Post::level, Some(Level::Low))
        .update(db)
        .await
        .is_ok();
    let stored = raw::query::<(i64, Option<i64>, Option<String>, Option<i64>)>(
        "select id, state, kind, level from posts where id <= 6 order by id",
    )
    .all(db)
    .await
    .unwrap();
    // A scope that pins the state builds with it; `not_` scopes pin nothing, so the default stands.
    let built =
        Post::filter(Post::state.eq(State::Published)).build(Post::new().set(Post::title, "b"));
    let made = Post::filter(Post::state.ne(State::Draft)).build(Post::new().set(Post::title, "m"));
    json!({"moved": moved, "cols": cols,
           "stored": stored.iter().map(|(i, s, k, l)| json!([i, s, k, l])).collect::<Vec<_>>(),
           "built": lab(&built.get(Post::state)), "not_scope_build": lab(&made.get(Post::state))})
}

/// S14 an integer in the table that no label names: Rails reads it as nil.
async fn s14(db: &Db) -> Value {
    raw::execute("insert into posts (title, state, level) values ('s14', 9, 7)")
        .run(db)
        .await
        .unwrap();
    let read = Post::filter(Post::title.eq("s14")).first(db).await;
    let stored = raw::query::<(Option<i64>, Option<i64>)>(
        "select state, level from posts where title = 's14'",
    )
    .all(db)
    .await
    .unwrap();
    let (state, level) = match read {
        Ok(Some(p)) => (lab(&p.state), lab(&p.level)),
        _ => (json!({"error": "decode"}), json!({"error": "decode"})),
    };
    json!({"state": state, "level": level, "stored": stored.iter().map(|(s, l)| json!([s, l])).collect::<Vec<_>>()})
}
