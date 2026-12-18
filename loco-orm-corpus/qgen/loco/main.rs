//! qgen, Loco side: reads one JSON query tree per stdin line, runs it through the typed public API
//! against the database named on the command line, and prints one JSON result per line.
//!
//! The tree names columns by string and the typed API names them by constant, so the match arms
//! below are written once per column by `tables!`. That is the only table of columns in this file.
//! usage: qgen-loco <sqlite-path | postgres-url> < trees.jsonl

use loco_orm::prelude::*;
use serde_json::{json, Value};
use std::io::BufRead;

#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub age: Option<i64>,
    pub active: bool,
    pub city: Option<String>,
}

#[model(table_name = "posts")]
#[belongs_to(author: Author, foreign_key = author_id)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub views: i64,
    pub rating: Option<i64>,
    pub status: String,
    pub published_at: Option<String>,
}

#[model(table_name = "comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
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
fn as_str(v: &Value) -> Res<String> {
    v.as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("expected text, got {v}"))
}
fn as_bool(v: &Value) -> Res<bool> {
    v.as_bool().ok_or_else(|| format!("expected bool, got {v}"))
}

/// Per column: how to turn a JSON value into the column's Rust value, plus the row field.
macro_rules! tables {
    ($( $model:ident => $modname:ident [$tname:literal] { $( $col:ident : $kind:ident ),* $(,)? } rels [ $( $rname:literal : $rel:ident / $rkind:ident ),* $(,)? ] )*) => {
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
                if op == "preload" {
                    let rel = t["rel"].as_str().ok_or("preload needs rel")?;
                    return match rel {
                        $( $rname => preload_arm!(q, db, super::$model, $rel, $rkind), )*
                        other => Err(format!("{}: no relation {other}", $tname)),
                    };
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
            pub fn row(r: &super::$model) -> Value {
                let mut m = serde_json::Map::new();
                $( m.insert(stringify!($col).to_owned(), row_arm!(r.$col, $kind)); )*
                Value::Object(m)
            }
        }
        )*
    };
}

macro_rules! exec {
    ($q:expr, $op:expr, $db:expr) => {{
        let q = $q;
        match $op {
            "rows" => Ok(Value::Array(
                q.all($db)
                    .await
                    .map_err(|e| e.to_string())?
                    .iter()
                    .map(row)
                    .collect(),
            )),
            "ids" => Ok(Value::Array(
                q.all($db)
                    .await
                    .map_err(|e| e.to_string())?
                    .iter()
                    .map(|r| json!(r.id.into_inner()))
                    .collect(),
            )),
            "count" => Ok(json!(q.count($db).await.map_err(|e| e.to_string())?)),
            "exists" => Ok(json!(q.exists($db).await.map_err(|e| e.to_string())?)),
            other => Err(format!("op {other}")),
        }
    }};
}

macro_rules! preload_arm {
    ($q:expr, $db:expr, $m:ty, $rel:ident, many) => {{
        let rows = $q.includes(<$m>::$rel).all($db).await.map_err(|e| e.to_string())?;
        Ok(Value::Array(rows.iter().map(|r| {
            let mut ids: Vec<i64> = r.$rel().iter().map(|c| c.id.into_inner()).collect();
            ids.sort_unstable();
            json!({"id": r.id.into_inner(), "ids": ids})
        }).collect()))
    }};
    ($q:expr, $db:expr, $m:ty, $rel:ident, one) => {{
        let rows = $q.includes(<$m>::$rel).all($db).await.map_err(|e| e.to_string())?;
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
    (textn, $v:expr) => {
        as_str($v)?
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
    ($e:expr, $k:ident) => {
        json!($e)
    };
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
            Some(n) => g.having(loco_orm::expr::count().ge(n)).count($db).await,
            None => g.count($db).await,
        }
        .map_err(|e| e.to_string())?;
        let mut v: Vec<Value> = counts.into_iter().map(|(k, n)| json!([k, n])).collect();
        v.sort_by_key(|x| x.to_string());
        Ok(Value::Array(v))
    }};
}

tables! {
    Author => authors["authors"] { id: pk, name: text, age: intn, active: bool, city: textn } rels ["posts": posts / many]
    Post => posts["posts"] { id: pk, author_id: fk, title: text, views: int, rating: intn, status: text } rels ["author": author / one, "comments": comments / many]
    Comment => comments["comments"] { id: pk, post_id: fk, body: text, likes: int, flagged: bool } rels ["post": post / one]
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
