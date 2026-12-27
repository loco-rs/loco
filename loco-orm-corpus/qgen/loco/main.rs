//! qgen, Loco side: reads one JSON query tree per stdin line, runs it through the typed public API
//! against the database named on the command line, and prints one JSON result per line.
//!
//! The tree names columns by string and the typed API names them by constant, so the match arms
//! below are written once per column by `tables!`. That is the only table of columns in this file.
//! usage: qgen-loco <sqlite-path | postgres-url> < trees.jsonl

use loco_orm::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::BufRead;

#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id, dependent = delete, counter_cache = posts_count)]
#[has_many(comments: Comment, through = posts, source = comments)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub age: Option<i64>,
    pub active: bool,
    pub city: Option<String>,
    #[column(default)]
    pub posts_count: i64,
}

/// The values `posts.status` holds: a closed enum stored as text (qgen/schema.json `enums`).
#[db_enum]
pub enum Status {
    #[stored("draft")]
    Draft,
    #[stored("review")]
    Review,
    #[stored("published")]
    Published,
    #[stored("archived")]
    Archived,
}

#[model(table_name = "posts")]
#[belongs_to(author: Author, foreign_key = author_id, counter_cache = posts_count)]
#[has_many(comments: Comment, foreign_key = post_id, dependent = delete)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub views: i64,
    pub rating: Option<i64>,
    pub status: Status,
    pub published_at: Option<loco_orm::types::Timestamp>,
}

#[model(table_name = "comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
#[has_one(post_author: Author, through = post, source = author)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub likes: i64,
    pub flagged: bool,
}

type Res<T> = Result<T, String>;

fn as_i64(v: &Value) -> Res<i64> {
    v.as_i64().ok_or_else(|| format!("expected int, got {v}"))
}
fn as_status(v: &Value) -> Res<Status> {
    let s = as_str(v)?;
    Status::from_db(&s).ok_or_else(|| format!("no status {s:?}"))
}
fn as_str(v: &Value) -> Res<String> {
    v.as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("expected text, got {v}"))
}
fn as_ts(v: &Value) -> Res<loco_orm::types::Timestamp> {
    let s = as_str(v)?;
    chrono::DateTime::parse_from_rfc3339(&s)
        .map(|t| t.with_timezone(&chrono::Utc))
        .map_err(|e| format!("bad timestamp {s}: {e}"))
}
fn ts_json(t: &loco_orm::types::Timestamp) -> Value {
    json!(t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
}
fn as_bool(v: &Value) -> Res<bool> {
    v.as_bool().ok_or_else(|| format!("expected bool, got {v}"))
}

/// Per column: how to turn a JSON value into the column's Rust value, plus the row field.
/// Applies the tree's join (`inner` or `left`, on one of the model's relations) to `$q` and runs `$body` on it.
macro_rules! with_join {
    ($q:expr, $t:expr, $m:ty, $name:expr, [$($rname:literal : $rel:ident),*], |$jq:ident| $body:expr) => {{
        let rel = $t["join"]["rel"].as_str().ok_or("join needs rel")?;
        let left = $t["join"]["kind"] == "left";
        match (rel, left) {
            $(
            ($rname, false) => { let $jq = $q.joins(<$m>::$rel); $body }
            ($rname, true) => { let $jq = $q.left_joins(<$m>::$rel); $body }
            )*
            (other, _) => Err(format!("{}: no relation {other}", $name)),
        }
    }};
}

macro_rules! tables {
    ($( $model:ident => $modname:ident [$tname:literal] { $( $col:ident : $kind:ident ),* $(,)? } rels [ $( $rname:literal : $rel:ident / $rkind:ident ),* $(,)? ] agg [ $( $aggc:ident : $aggk:ident ),* ] grp [ $( $grpc:ident ),* ] )*) => {
        $(
        #[allow(non_snake_case)]
        mod $modname {
            use super::*;
            pub fn cmp(col: &str, op: &str, v: &Value) -> Res<Cond<super::$model>> {
                match col {
                    $( stringify!($col) => cmp_arm!($model, $col, $kind, op, v), )*
                    other => Err(format!("{}: no column {other}", $tname)),
                }
            }
            pub fn in_list(col: &str, vs: &[Value]) -> Res<Cond<super::$model>> {
                match col {
                    $( stringify!($col) => in_arm!($model, $col, $kind, vs), )*
                    other => Err(format!("{}: no column {other}", $tname)),
                }
            }
            pub fn like(col: &str, pat: &str) -> Res<Cond<super::$model>> {
                match col {
                    $( stringify!($col) => like_arm!($model, $col, $kind, pat), )*
                    other => Err(format!("{}: no column {other}", $tname)),
                }
            }
            pub fn null(col: &str, is: bool) -> Res<Cond<super::$model>> {
                let _ = is;
                match col {
                    $( stringify!($col) => null_arm!($model, $col, $kind, is), )*
                    other => Err(format!("{}: no column {other}", $tname)),
                }
            }
            pub fn order(q: Query<super::$model>, col: &str, desc: bool) -> Res<Query<super::$model>> {
                match col {
                    $( stringify!($col) => Ok(if desc { q.order(super::$model::$col.desc()) } else { q.order(super::$model::$col.asc()) }), )*
                    other => Err(format!("{}: no column {other}", $tname)),
                }
            }
            pub fn filter_of(f: &Value) -> Res<Cond<super::$model>> {
                let obj = f.as_object().ok_or("filter must be an object")?;
                let (k, v) = obj.iter().next().ok_or("empty filter")?;
                let list = |v: &Value| -> Res<Vec<Cond<super::$model>>> {
                    v.as_array().ok_or("and/or take a list")?.iter().map(filter_of).collect()
                };
                match k.as_str() {
                    "and" => Ok(list(v)?.into_iter().reduce(|a, b| a & b).unwrap_or_else(Cond::always)),
                    "or" => Ok(list(v)?.into_iter().reduce(|a, b| a | b).unwrap_or_else(Cond::never)),
                    "not" => Ok(!filter_of(v)?),
                    "cmp" => cmp(as_str(&v["col"])?.as_str(), as_str(&v["op"])?.as_str(), &v["val"]),
                    "in" => in_list(as_str(&v["col"])?.as_str(), v["vals"].as_array().ok_or("vals")?),
                    "like" => like(as_str(&v["col"])?.as_str(), as_str(&v["pat"])?.as_str()),
                    "null" => null(as_str(&v["col"])?.as_str(), as_bool(&v["is"])?),
                    "rel" => <super::$model as SubFilter>::rel(v),
                    "insub" => <super::$model as SubFilter>::insub(v),
                    other => Err(format!("filter kind {other}")),
                }
            }
            pub async fn run(t: &Value, db: &Db) -> Res<Value> {
                let mut q = match t.get("where") {
                    Some(f) if !f.is_null() => super::$model::filter(filter_of(f)?),
                    _ => super::$model::query(),
                };
                for o in t["order"].as_array().into_iter().flatten() {
                    q = order(q, as_str(&o["col"])?.as_str(), o["dir"] == "desc")?;
                }
                if let Some(n) = t["limit"].as_u64() { q = q.limit(n); }
                if let Some(n) = t["offset"].as_u64() { q = q.offset(n); }
                if t["distinct"] == true { q = q.distinct(); }
                let op = t["op"].as_str().unwrap_or("rows");
                if op == "batched" || op == "keyset" {
                    // Walks of the whole filtered table in pages of `size`; the ids come back in walk order.
                    let size = t["size"].as_u64().ok_or("walk needs size")?.max(1);
                    let mk = || -> Res<Query<super::$model, _, _>> { match t.get("where") {
                        Some(f) if !f.is_null() => Ok(super::$model::filter(filter_of(f)?)),
                        _ => Ok(super::$model::query()),
                    } };
                    let mut ids: Vec<i64> = Vec::new();
                    if op == "batched" {
                        let q = mk()?.batch_size(size);
                        q.find_in_batches(|batch: Vec<super::$model>| {
                            ids.extend(batch.iter().map(|r| r.id.into_inner()));
                            async { Ok(()) }
                        }).on(db).await.map_err(|e| e.to_string())?;
                    } else {
                        let ks = if t["dir"] == "desc" { Keyset::by((super::$model::id.desc(),)) } else { Keyset::by((super::$model::id.asc(),)) };
                        let mut after = None;
                        loop {
                            let page = mk()?.keyset(&ks).after(after.clone()).limit(size)
                                .page(|r: &super::$model| (r.id.clone(),)).on(db).await.map_err(|e| e.to_string())?;
                            ids.extend(page.items.iter().map(|r| r.id.into_inner()));
                            match page.next { Some(n) => after = Some(n), None => break }
                        }
                    }
                    return Ok(json!(ids));
                }
                if op == "preload" {
                    let rel = t["rel"].as_str().ok_or("preload needs rel")?;
                    return match rel {
                        $( $rname => preload_arm!(q, db, super::$model, $rel, $rkind), )*
                        other => Err(format!("{}: no relation {other}", $tname)),
                    };
                }
                if (op == "agg" || op == "gagg") && t.get("join").is_some() {
                    return with_join!(q, t, super::$model, $tname, [$( $rname : $rel ),*], |jq| agg_model!(super::$model, jq, db, t, $tname, [$($aggc : $aggk),*], [$($grpc),*]));
                }
                if op == "agg" || op == "gagg" {
                    return agg_model!(super::$model, q, db, t, $tname, [$($aggc : $aggk),*], [$($grpc),*]);
                }
                if op == "group" && t.get("join").is_some() {
                    let col = t["group"].as_str().ok_or("group needs col")?;
                    let min = t["having"].as_i64();
                    return with_join!(q, t, super::$model, $tname, [$( $rname : $rel ),*], |jq| match col {
                        $( stringify!($col) => group_arm!(jq, db, super::$model::$col, $kind, min), )*
                        other => Err(format!("{}: no column {other}", $tname)),
                    });
                }
                if op == "group" {
                    let col = t["group"].as_str().ok_or("group needs col")?;
                    let min = t["having"].as_i64();
                    return match col {
                        $( stringify!($col) => group_arm!(q, db, super::$model::$col, $kind, min), )*
                        other => Err(format!("{}: no column {other}", $tname)),
                    };
                }
                if let Some(j) = t.get("join") {
                    let rel = j["rel"].as_str().ok_or("join needs rel")?;
                    let left = j["kind"] == "left";
                    return match (rel, left) {
                        $(
                        ($rname, false) => exec!(q.joins(super::$model::$rel), op, db),
                        ($rname, true) => exec!(q.left_joins(super::$model::$rel), op, db),
                        )*
                        (other, _) => Err(format!("{}: no relation {other}", $tname)),
                    };
                }
                exec!(q, op, db)
            }
            #[allow(unused_variables)]
            pub async fn create<E>(vals: &Value, made: &HashMap<u64, i64>, db: &E) -> Res<i64>
            where E: loco_orm::exec::Transact {
                let n = super::$model::new();
                $( let n = match vals.get(stringify!($col)) { Some(v) => set_arm!(n, $model, $col, $kind, v, made)?, None => n }; )*
                Ok(n.create().on(db).await.map_err(|e| e.to_string())?.id.into_inner())
            }
            #[allow(unused_variables)]
            pub async fn update<E>(w: &Value, db: &E) -> Res<u64>
            where E: loco_orm::exec::Transact {
                let c = super::$model::filter(filter_of(&w["where"])?).all_rows().change();
                $( let c = match w["set"].get(stringify!($col)) { Some(v) => upd_arm!(c, $model, $col, $kind, v)?, None => c }; )*
                c.update_all().on(db).await.map_err(|e| e.to_string())
            }
            pub async fn delete<E>(w: &Value, db: &E) -> Res<u64>
            where E: loco_orm::exec::Transact {
                super::$model::filter(filter_of(&w["where"])?).all_rows().delete_all().on(db).await.map_err(|e| e.to_string())
            }
            pub async fn destroy<E>(w: &Value, db: &E) -> Res<u64>
            where E: loco_orm::exec::Transact {
                super::$model::filter(filter_of(&w["where"])?).all_rows().destroy_all().on(db).await.map(|v| v.len() as u64).map_err(|e| e.to_string())
            }
            /// For every row matching `where` (by id): how many records its association holds, read
            /// through the association itself so cascades and through paths are observed.
            pub async fn assoc<E: Executor>(w: &Value, db: &E) -> Res<Value> {
                let rel = w["rel"].as_str().unwrap_or("");
                let rows = super::$model::filter(filter_of(&w["where"])?).order(super::$model::id.asc()).all().on(db).await.map_err(|e| e.to_string())?;
                let mut out = Vec::new();
                match rel {
                    $( $rname => { for r in &rows { out.push(r.related(super::$model::$rel).all().on(db).await.map_err(|e| e.to_string())?.len()); } } )*
                    other => return Err(format!("{}: no relation {other}", $tname)),
                }
                Ok(json!(out))
            }
            pub async fn count<E: Executor>(w: &Value, db: &E) -> Res<i64> {
                super::$model::filter(filter_of(&w["where"])?).count().on(db).await.map_err(|e| e.to_string())
            }
            pub async fn dump<E: Executor>(db: &E) -> Res<Value> {
                let rows = super::$model::query().order(super::$model::id.asc()).all().on(db).await.map_err(|e| e.to_string())?;
                Ok(Value::Array(rows.iter().map(row).collect()))
            }
            pub fn row(r: &super::$model) -> Value {
                let mut m = serde_json::Map::new();
                $( m.insert(stringify!($col).to_owned(), row_arm!(r.$col, $kind)); )*
                Value::Object(m)
            }
        }
        )*
    };
}

fn idv(v: &Value, made: &HashMap<u64, i64>) -> Res<i64> {
    match v.get("ref").and_then(Value::as_u64) {
        Some(k) => made
            .get(&k)
            .copied()
            .ok_or_else(|| format!("ref {k} has no row")),
        None => as_i64(v),
    }
}
macro_rules! set_arm {
    ($n:expr, $m:ident, $c:ident, pk, $v:expr, $made:expr) => {
        Ok::<_, String>($n)
    };
    ($n:expr, $m:ident, $c:ident, fk, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, Id::from(idv($v, $made)?)))
    };
    ($n:expr, $m:ident, $c:ident, text, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, as_str($v)?))
    };
    ($n:expr, $m:ident, $c:ident, enm, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, as_status($v)?))
    };
    ($n:expr, $m:ident, $c:ident, int, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, as_i64($v)?))
    };
    ($n:expr, $m:ident, $c:ident, bool, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, as_bool($v)?))
    };
    ($n:expr, $m:ident, $c:ident, intn, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(
            super::$m::$c,
            if $v.is_null() {
                None
            } else {
                Some(as_i64($v)?)
            },
        ))
    };
    ($n:expr, $m:ident, $c:ident, ts, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(super::$m::$c, as_ts($v)?))
    };
    ($n:expr, $m:ident, $c:ident, tsn, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(
            super::$m::$c,
            if $v.is_null() { None } else { Some(as_ts($v)?) },
        ))
    };
    ($n:expr, $m:ident, $c:ident, textn, $v:expr, $made:expr) => {
        Ok::<_, String>($n.set(
            super::$m::$c,
            if $v.is_null() {
                None
            } else {
                Some(as_str($v)?)
            },
        ))
    };
}
macro_rules! upd_arm {
    ($n:expr, $m:ident, $c:ident, pk, $v:expr) => {
        Err::<_, String>(format!("cannot set key {}", stringify!($c)))
    };
    ($n:expr, $m:ident, $c:ident, fk, $v:expr) => {
        Err::<_, String>(format!("cannot set key {}", stringify!($c)))
    };
    ($n:expr, $m:ident, $c:ident, int, $v:expr) => {
        match $v.get("inc") {
            Some(k) => Ok::<_, String>($n.set(super::$m::$c, super::$m::$c + as_i64(k)?)),
            None => Ok($n.set(super::$m::$c, as_i64($v)?)),
        }
    };
    ($n:expr, $m:ident, $c:ident, intn, $v:expr) => {
        match $v.get("inc") {
            Some(k) => Ok::<_, String>($n.set(super::$m::$c, super::$m::$c + as_i64(k)?)),
            None => Ok($n.set(
                super::$m::$c,
                if $v.is_null() {
                    None
                } else {
                    Some(as_i64($v)?)
                },
            )),
        }
    };
    ($n:expr, $m:ident, $c:ident, $k:ident, $v:expr) => {
        set_arm!($n, $m, $c, $k, $v, &HashMap::new())
    };
}
macro_rules! exec {
    ($q:expr, $op:expr, $db:expr) => {{
        let q = $q;
        match $op {
            "rows" => Ok(Value::Array(
                q.all()
                    .on($db)
                    .await
                    .map_err(|e| e.to_string())?
                    .iter()
                    .map(row)
                    .collect(),
            )),
            "ids" => Ok(Value::Array(
                q.all()
                    .on($db)
                    .await
                    .map_err(|e| e.to_string())?
                    .iter()
                    .map(|r| json!(r.id.into_inner()))
                    .collect(),
            )),
            "count" => Ok(json!(q.count().on($db).await.map_err(|e| e.to_string())?)),
            "exists" => Ok(json!(q.exists().on($db).await.map_err(|e| e.to_string())?)),
            other => Err(format!("op {other}")),
        }
    }};
}

macro_rules! preload_arm {
    ($q:expr, $db:expr, $m:ty, $rel:ident, many) => {{
        let rows = $q.includes(<$m>::$rel).all().on($db).await.map_err(|e| e.to_string())?;
        Ok(Value::Array(rows.iter().map(|r| {
            let mut ids: Vec<i64> = r.$rel().iter().map(|c| c.id.into_inner()).collect();
            ids.sort_unstable();
            json!({"id": r.id.into_inner(), "ids": ids})
        }).collect()))
    }};
    ($q:expr, $db:expr, $m:ty, $rel:ident, opt) => {{
        let rows = $q.includes(<$m>::$rel).all().on($db).await.map_err(|e| e.to_string())?;
        Ok(Value::Array(rows.iter().map(|r| {
            let ids: Vec<i64> = r.$rel().map(|a| a.id.into_inner()).into_iter().collect();
            json!({"id": r.id.into_inner(), "ids": ids})
        }).collect()))
    }};
    ($q:expr, $db:expr, $m:ty, $rel:ident, one) => {{
        let rows = $q.includes(<$m>::$rel).all().on($db).await.map_err(|e| e.to_string())?;
        Ok(Value::Array(rows.iter().map(|r| {
            let ids: Vec<i64> = vec![r.$rel().id.into_inner()];
            json!({"id": r.id.into_inner(), "ids": ids})
        }).collect()))
    }};
}

macro_rules! conv {
    (pk, $v:expr) => {
        Id::from(as_i64($v)?)
    };
    (fk, $v:expr) => {
        Id::from(as_i64($v)?)
    };
    (int, $v:expr) => {
        as_i64($v)?
    };
    (intn, $v:expr) => {
        as_i64($v)?
    };
    (text, $v:expr) => {
        as_str($v)?
    };
    (enm, $v:expr) => {
        as_status($v)?
    };
    (textn, $v:expr) => {
        as_str($v)?
    };
    (ts, $v:expr) => {
        as_ts($v)?
    };
    (tsn, $v:expr) => {
        as_ts($v)?
    };
    (bool, $v:expr) => {
        as_bool($v)?
    };
}

macro_rules! cmp_arm {
    ($m:ident, $c:ident, $k:ident, $op:expr, $v:expr) => {{
        let v = conv!($k, $v);
        let c = super::$m::$c;
        Ok(match $op {
            "eq" => c.eq(v),
            "ne" => c.ne(v),
            "lt" => c.lt(v),
            "le" => c.le(v),
            "gt" => c.gt(v),
            "ge" => c.ge(v),
            other => return Err(format!("op {other}")),
        })
    }};
}
macro_rules! in_arm {
    ($m:ident, $c:ident, $k:ident, $vs:expr) => {{
        let mut out = Vec::new();
        for v in $vs {
            out.push(conv!($k, v));
        }
        Ok(super::$m::$c.in_list(out))
    }};
}
macro_rules! like_arm {
    ($m:ident, $c:ident, text, $p:expr) => {
        Ok(super::$m::$c.like($p))
    };
    ($m:ident, $c:ident, textn, $p:expr) => {
        Ok(super::$m::$c.like($p))
    };
    ($m:ident, $c:ident, $k:ident, $p:expr) => {
        Err(format!("like on non-text column {}", stringify!($c)))
    };
}
macro_rules! null_arm {
    ($m:ident, $c:ident, intn, $is:expr) => {
        Ok(if $is {
            super::$m::$c.is_null()
        } else {
            super::$m::$c.is_not_null()
        })
    };
    ($m:ident, $c:ident, tsn, $is:expr) => {
        Ok(if $is {
            super::$m::$c.is_null()
        } else {
            super::$m::$c.is_not_null()
        })
    };
    ($m:ident, $c:ident, textn, $is:expr) => {
        Ok(if $is {
            super::$m::$c.is_null()
        } else {
            super::$m::$c.is_not_null()
        })
    };
    ($m:ident, $c:ident, $k:ident, $is:expr) => {
        Err(format!("null test on NOT NULL column {}", stringify!($c)))
    };
}
macro_rules! row_arm {
    ($e:expr, pk) => {
        json!($e.into_inner())
    };
    ($e:expr, fk) => {
        json!($e.into_inner())
    };
    ($e:expr, ts) => {
        ts_json(&$e)
    };
    ($e:expr, tsn) => {
        $e.as_ref().map_or(Value::Null, ts_json)
    };
    ($e:expr, enm) => {
        json!($e.as_db())
    };
    ($e:expr, $k:ident) => {
        json!($e)
    };
}

/// Rounds an average to six places: sqlite and postgres agree to far more than that.
fn r6(x: f64) -> Value {
    // 6 places is 16 significant digits at ~1e9, past what an f64 holds: round to 14 significant digits first
    // (the same step as `avg6` in ar.rb) so both sides agree on the last place.
    let x: f64 = format!("{x:.13e}").parse().unwrap_or(x);
    json!((x * 1e6).round() / 1e6)
}
/// A group key on the wire: stored text for an enum, the plain value otherwise.
trait KeyJ {
    fn kj(&self) -> Value;
}
macro_rules! keyj_plain {
    ($($t:ty),*) => { $( impl KeyJ for $t { fn kj(&self) -> Value { json!(self) } } )* };
}
keyj_plain!(i64, bool, String);
impl KeyJ for loco_orm::types::Timestamp {
    fn kj(&self) -> Value {
        ts_json(self)
    }
}
impl KeyJ for Status {
    fn kj(&self) -> Value {
        json!(self.as_db())
    }
}
impl<T: KeyJ> KeyJ for Option<T> {
    fn kj(&self) -> Value {
        self.as_ref().map_or(Value::Null, KeyJ::kj)
    }
}
fn kj<T: KeyJ>(k: &T) -> Value {
    k.kj()
}
trait Flat {
    fn flat(self) -> Option<i64>;
}
impl Flat for Option<i64> {
    fn flat(self) -> Option<i64> {
        self
    }
}
impl Flat for Option<Option<i64>> {
    fn flat(self) -> Option<i64> {
        self.flatten()
    }
}

/// One aggregate over one int column: `fn` is sum, min, max or avg; `$g` is None or a grouped query.
macro_rules! agg_plain {
    ($q:expr, $db:expr, $c:expr, $f:expr) => {{
        let e = |e: loco_orm::Error| e.to_string();
        match $f {
            "sum" => Ok(json!($q.sum($c).on($db).await.map_err(e)?)),
            "min" => Ok(json!(Flat::flat($q.minimum($c).on($db).await.map_err(e)?))),
            "max" => Ok(json!(Flat::flat($q.maximum($c).on($db).await.map_err(e)?))),
            "avg" => Ok($q
                .average($c)
                .on($db)
                .await
                .map_err(e)?
                .map_or(Value::Null, r6)),
            other => Err(format!("agg fn {other}")),
        }
    }};
}
macro_rules! agg_grouped {
    ($g:expr, $db:expr, $c:expr, $f:expr) => {{
        let e = |e: loco_orm::Error| e.to_string();
        let mut v: Vec<Value> = match $f {
            "sum" => $g
                .sum($c)
                .on($db)
                .await
                .map_err(e)?
                .into_iter()
                .map(|(k, n)| json!([kj(&k), n]))
                .collect(),
            "min" => $g
                .minimum($c)
                .on($db)
                .await
                .map_err(e)?
                .into_iter()
                .map(|(k, n)| json!([kj(&k), Flat::flat(n)]))
                .collect(),
            "max" => $g
                .maximum($c)
                .on($db)
                .await
                .map_err(e)?
                .into_iter()
                .map(|(k, n)| json!([kj(&k), Flat::flat(n)]))
                .collect(),
            "avg" => $g
                .average($c)
                .on($db)
                .await
                .map_err(e)?
                .into_iter()
                .map(|(k, n)| json!([kj(&k), n.map_or(Value::Null, r6)]))
                .collect(),
            other => return Err(format!("agg fn {other}")),
        };
        v.sort_by_key(|x| x.to_string());
        Ok(Value::Array(v))
    }};
}
/// Picks the aggregated column from `$aggs` (`[name: kind, ..]`) and runs the plain or grouped form.
macro_rules! agg_col {
    ($q:expr, $db:expr, $m:ty, $t:expr, $name:expr, [$($a:ident : $ak:ident),*], $grp:tt) => {{
        let f = $t["fn"].as_str().ok_or("agg needs fn")?;
        match $t["col"].as_str().ok_or("agg needs col")? {
            $( stringify!($a) => agg_col!(@go $q, $db, <$m>::$a, f, $grp), )*
            other => Err(format!("{}: no aggregate column {other}", $name)),
        }
    }};
    (@go $q:expr, $db:expr, $c:expr, $f:expr, none) => { agg_plain!($q, $db, $c, $f) };
    (@go $q:expr, $db:expr, $c:expr, $f:expr, $g:ident) => { agg_grouped!($g, $db, $c, $f) };
}

macro_rules! agg_model {
    ($m:ty, $q:expr, $db:expr, $t:expr, $name:expr, $aggs:tt, [$($g:ident),*]) => {{
        if $t["op"] == "agg" {
            agg_col!($q, $db, $m, $t, $name, $aggs, none)
        } else {
            let having = $t["having"].as_i64();
            match $t["group"].as_str().ok_or("gagg needs group")? {
                $( stringify!($g) => {
                    let gq = $q.group(<$m>::$g);
                    let gq = match having {
                        Some(n) => gq.having(loco_orm::expr::count().ge(n)),
                        None => gq,
                    };
                    agg_col!(gq, $db, $m, $t, $name, $aggs, gq)
                } )*
                other => Err(format!("{}: no group column {other}", $name)),
            }
        }
    }};
}
macro_rules! group_arm {
    ($q:expr, $db:expr, $c:expr, pk, $m:expr) => {
        Err("group by key".to_owned())
    };
    ($q:expr, $db:expr, $c:expr, fk, $m:expr) => {
        Err("group by key".to_owned())
    };
    ($q:expr, $db:expr, $c:expr, $k:ident, $m:expr) => {{
        let g = $q.group($c);
        let counts = match $m {
            Some(n) => {
                g.having(loco_orm::expr::count().ge(n))
                    .count()
                    .on($db)
                    .await
            }
            None => g.count().on($db).await,
        }
        .map_err(|e| e.to_string())?;
        let mut v: Vec<Value> = counts
            .into_iter()
            .map(|(k, n)| json!([kj(&k), n]))
            .collect();
        v.sort_by_key(|x| x.to_string());
        Ok(Value::Array(v))
    }};
}

/// Filters that reach another table: a related row exists, is missing, or matches; a key is in a select.
trait SubFilter: Sized {
    fn rel(v: &Value) -> Res<Cond<Self>>;
    fn insub(v: &Value) -> Res<Cond<Self>>;
}
macro_rules! rel_cond {
    ($v:expr, $rel:expr, $tm:ident) => {{
        let r = $rel;
        match $v["kind"].as_str() {
            Some("exists") => Ok(r.exists()),
            Some("missing") => Ok(r.missing()),
            Some("any") => Ok(r.any($tm::filter_of(&$v["where"])?)),
            other => Err(format!("rel kind {other:?}")),
        }
    }};
}
macro_rules! in_sub {
    ($v:expr, $col:expr, $tm:ident, $tmodel:ident, $tcol:expr) => {{
        let c = $col;
        let q = $tmodel::filter($tm::filter_of(&$v["where"])?).select($tcol);
        if $v["neg"] == true {
            Ok(c.not_in_query(q))
        } else {
            Ok(c.in_query(q))
        }
    }};
}
impl SubFilter for Author {
    fn rel(v: &Value) -> Res<Cond<Self>> {
        match v["rel"].as_str() {
            Some("posts") => rel_cond!(v, Author::posts, posts),
            other => Err(format!("no relation {other:?}")),
        }
    }
    fn insub(v: &Value) -> Res<Cond<Self>> {
        in_sub!(v, Author::id, posts, Post, Post::author_id)
    }
}
impl SubFilter for Post {
    fn rel(v: &Value) -> Res<Cond<Self>> {
        match v["rel"].as_str() {
            Some("author") => rel_cond!(v, Post::author, authors),
            Some("comments") => rel_cond!(v, Post::comments, comments),
            other => Err(format!("no relation {other:?}")),
        }
    }
    fn insub(v: &Value) -> Res<Cond<Self>> {
        match v["via"].as_str() {
            Some("author_id") => in_sub!(v, Post::author_id, authors, Author, Author::id),
            _ => in_sub!(v, Post::id, comments, Comment, Comment::post_id),
        }
    }
}
impl SubFilter for Comment {
    fn rel(v: &Value) -> Res<Cond<Self>> {
        match v["rel"].as_str() {
            Some("post") => rel_cond!(v, Comment::post, posts),
            other => Err(format!("no relation {other:?}")),
        }
    }
    fn insub(v: &Value) -> Res<Cond<Self>> {
        in_sub!(v, Comment::post_id, posts, Post, Post::id)
    }
}

tables! {
    Author => authors["authors"] { id: pk, name: text, age: intn, active: bool, city: textn, posts_count: int } rels ["posts": posts / many, "comments": comments / many] agg [age: intn, posts_count: int] grp [name, age, active, city, posts_count]
    Post => posts["posts"] { id: pk, author_id: fk, title: text, views: int, rating: intn, status: enm, published_at: tsn } rels ["author": author / one, "comments": comments / many] agg [views: int, rating: intn] grp [title, views, rating, status]
    Comment => comments["comments"] { id: pk, post_id: fk, body: text, likes: int, flagged: bool } rels ["post": post / one, "post_author": post_author / opt] agg [likes: int] grp [body, likes, flagged]
}

/// `reassign`: each post matching `where`, in id order, is moved to another author through its own
/// update (not `update_all`), so the counter caches on both authors are maintained.
async fn reassign<E>(s: &Value, made: &HashMap<u64, i64>, db: &E) -> Res<u64>
where
    E: loco_orm::exec::Transact,
{
    let to = idv(&s["to"], made)?;
    let rows = Post::filter(posts::filter_of(&s["where"])?)
        .order(Post::id.asc())
        .all()
        .on(db)
        .await
        .map_err(|e| e.to_string())?;
    for r in &rows {
        r.change()
            .set(Post::author_id, Id::<Author>::from(to))
            .update()
            .on(db)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(rows.len() as u64)
}

/// One step of a write sequence. `made` maps a create step's `as` label to the id it got.
async fn do_step<E>(s: &Value, made: &mut HashMap<u64, i64>, db: &E) -> Res<Value>
where
    E: loco_orm::exec::Transact,
{
    let table = s["table"].as_str().unwrap_or("");
    match s["w"].as_str().unwrap_or("") {
        "create" => {
            let r = match table {
                "authors" => authors::create(&s["vals"], made, db).await,
                "posts" => posts::create(&s["vals"], made, db).await,
                "comments" => comments::create(&s["vals"], made, db).await,
                other => Err(format!("table {other}")),
            };
            if let (Ok(id), Some(k)) = (&r, s["as"].as_u64()) {
                made.insert(k, *id);
            }
            r.map(|_| json!("created"))
        }
        "update" => Ok(json!(match table {
            "authors" => authors::update(s, db).await?,
            "posts" => posts::update(s, db).await?,
            "comments" => comments::update(s, db).await?,
            other => return Err(format!("table {other}")),
        })),
        "delete" => Ok(json!(match table {
            "authors" => authors::delete(s, db).await?,
            "posts" => posts::delete(s, db).await?,
            "comments" => comments::delete(s, db).await?,
            other => return Err(format!("table {other}")),
        })),
        "destroy" => Ok(json!(match table {
            "authors" => authors::destroy(s, db).await?,
            "posts" => posts::destroy(s, db).await?,
            "comments" => comments::destroy(s, db).await?,
            other => return Err(format!("table {other}")),
        })),
        "reassign" => Ok(json!(reassign(s, made, db).await?)),
        "assoc" => match table {
            "authors" => authors::assoc(s, db).await,
            "posts" => posts::assoc(s, db).await,
            "comments" => comments::assoc(s, db).await,
            other => Err(format!("table {other}")),
        },
        "count" => Ok(json!(match table {
            "authors" => authors::count(s, db).await?,
            "posts" => posts::count(s, db).await?,
            "comments" => comments::count(s, db).await?,
            other => return Err(format!("table {other}")),
        })),
        other => Err(format!("step {other}")),
    }
}

/// A write sequence runs inside one transaction that is rolled back at the end. Every top-level
/// step is its own savepoint: a step that fails undoes itself and the sequence goes on. A `tx`
/// block is a savepoint that ends in commit or rollback; a failing sub-step rolls it back.
async fn run_seq(t: &Value, db: &Db) -> Res<Value> {
    let tx = db.begin().await.map_err(|e| e.to_string())?;
    let mut made = HashMap::new();
    let mut out = Vec::new();
    for s in t["seq"].as_array().ok_or("seq must be a list")? {
        let sp = tx.begin_savepoint().await.map_err(|e| e.to_string())?;
        if s["w"] == "tx" {
            let mut res = Vec::new();
            let mut failed = false;
            for sub in s["steps"].as_array().into_iter().flatten() {
                match do_step(sub, &mut made, &sp).await {
                    Ok(v) => res.push(v),
                    Err(e) => {
                        res.push(json!({"err": e}));
                        failed = true;
                        break;
                    }
                }
            }
            if failed || s["end"] == "rollback" {
                sp.rollback().await.map_err(|e| e.to_string())?;
            } else {
                sp.commit().await.map_err(|e| e.to_string())?;
            }
            out.push(json!({"tx": res, "failed": failed}));
        } else {
            match do_step(s, &mut made, &sp).await {
                Ok(v) => {
                    sp.commit().await.map_err(|e| e.to_string())?;
                    out.push(v);
                }
                Err(e) => {
                    sp.rollback().await.map_err(|e| e.to_string())?;
                    out.push(json!({"err": e}));
                }
            }
        }
    }
    let dump = json!({
        "authors": authors::dump(&tx).await?,
        "posts": posts::dump(&tx).await?,
        "comments": comments::dump(&tx).await?,
    });
    tx.rollback().await.map_err(|e| e.to_string())?;
    Ok(json!({"steps": out, "dump": dump}))
}

#[tokio::main]
async fn main() {
    let target = std::env::args()
        .nth(1)
        .expect("usage: qgen-loco <sqlite-path|postgres-url>");
    let url = if target.starts_with("postgres") {
        target
    } else {
        format!("sqlite:{target}")
    };
    let db = Db::connect(&url).await.expect("connect");
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("stdin");
        if line.trim().is_empty() {
            continue;
        }
        let t: Value = serde_json::from_str(&line).expect("tree json");
        let r = match t["table"].as_str().unwrap_or("") {
            _ if t.get("seq").is_some() => run_seq(&t, &db).await,
            "authors" => authors::run(&t, &db).await,
            "posts" => posts::run(&t, &db).await,
            "comments" => comments::run(&t, &db).await,
            other => Err(format!("table {other}")),
        };
        println!(
            "{}",
            match r {
                Ok(v) => json!({"ok": v}),
                Err(e) => json!({"err": e}),
            }
        );
    }
}
