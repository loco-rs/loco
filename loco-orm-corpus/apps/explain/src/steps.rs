//! Workload steps X01..X08. Every step prints the shape of the text `explain` returns: the query
//! headers (clause, SQL without its select list, bound values) and the plan's node lines, without
//! costs or timings.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use loco_orm::prelude::*;
use loco_orm::{explain_collected_with, Dialect, ExplainOptions, ExplainRegistry};
use serde_json::{json, Value};

use crate::schema::{Author, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "X01" => x01, "X02" => x02, "X03" => x03, "X04" => x04, "X05" => x05,
    "X06" => x06, "X07" => x07, "X08" => x08,
}

// ---- the shape of an explain text (the same rules as ruby/run.rb) ----------------------------

fn json_nodes(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Array(items) => items.iter().for_each(|n| json_nodes(n, out)),
        Value::Object(map) => {
            if let Some(kind) = map.get("Node Type").and_then(Value::as_str) {
                let mut parts = vec![kind.to_owned()];
                for key in ["Relation Name", "Index Name"] {
                    if let Some(v) = map.get(key).and_then(Value::as_str) {
                        parts.push(v.to_owned());
                    }
                }
                out.push(parts.join(" "));
            }
            for v in map.values() {
                if v.is_array() || v.is_object() {
                    json_nodes(v, out);
                }
            }
        }
        _ => {}
    }
}

fn dropped(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
        || [
            "Planning Time",
            "Execution Time",
            "Planning:",
            "Buffers:",
            "Sort Method",
            "Heap Fetches",
            "JIT",
            "Storage",
            "Settings:",
        ]
        .iter()
        .any(|p| t.starts_with(p))
}

fn norm_plan(dialect: Dialect, lines: &[String]) -> Vec<String> {
    if dialect == Dialect::Sqlite {
        return lines
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let detail = l.splitn(4, '|').nth(3).unwrap_or("");
                match detail.rfind(" (~") {
                    Some(i) if detail.ends_with(" rows)") => detail[..i].to_owned(),
                    _ => detail.to_owned(),
                }
            })
            .collect();
    }
    let mut lines = lines;
    while lines.last().is_some_and(String::is_empty) {
        lines = &lines[..lines.len() - 1];
    }
    let body: &[String] = if lines.len() >= 3 {
        &lines[2..lines.len() - 1]
    } else {
        &[]
    };
    let text: Vec<String> = body
        .iter()
        .map(|l| l.strip_prefix(' ').unwrap_or(l).to_owned())
        .collect();
    if text.first().is_some_and(|l| l.starts_with('[')) {
        let mut nodes = Vec::new();
        if let Ok(doc) = serde_json::from_str::<Value>(&text.join("\n")) {
            json_nodes(&doc, &mut nodes);
        }
        return nodes;
    }
    text.into_iter()
        .filter(|l| !dropped(l))
        .map(|l| {
            let cut = l.find("(cost=").map_or(l.as_str(), |i| l[..i].trim_end());
            cut.strip_suffix(" (never executed)")
                .map_or_else(|| cut.to_owned(), str::to_owned)
        })
        .collect()
}

fn norm_header(line: &str) -> Value {
    let clause = if line.starts_with("EXPLAIN for:") {
        "EXPLAIN for:".to_owned()
    } else if line.starts_with("EXPLAIN (") {
        line[..=line.find(')').unwrap_or(line.len() - 1)].to_owned()
    } else {
        "EXPLAIN".to_owned()
    };
    let rest = &line[clause.len() + 1..];
    let (sql, values): (&str, Vec<String>) = match rest.rfind(" [[") {
        Some(i) => {
            let inner = &rest[i + 3..rest.len() - 2];
            let values = inner
                .split("], [")
                .map(|pair| pair.split_once(", ").map_or(pair, |(_, v)| v).to_owned())
                .collect();
            (&rest[..i], values)
        }
        None => (rest, Vec::new()),
    };
    let sql = match sql.strip_prefix("SELECT ") {
        Some(after) => {
            let (distinct, after) = after
                .strip_prefix("DISTINCT ")
                .map_or(("", after), |a| ("DISTINCT ", a));
            match after.find(" FROM ") {
                Some(i) => format!("SELECT {distinct}* FROM {}", &after[i + 6..]),
                None => sql.to_owned(),
            }
        }
        None => sql.to_owned(),
    };
    json!({"clause": clause, "sql": sql.replace("LEFT OUTER JOIN", "LEFT JOIN"), "binds": values})
}

fn shape(dialect: Dialect, text: &str) -> Value {
    let mut entries: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if line.starts_with("EXPLAIN") {
            entries.push((line.to_owned(), Vec::new()));
        } else if let Some(last) = entries.last_mut() {
            last.1.push(line.to_owned());
        }
    }
    json!(entries
        .iter()
        .map(|(h, body)| {
            let mut v = norm_header(h);
            v["plan"] = json!(norm_plan(dialect, body));
            v
        })
        .collect::<Vec<_>>())
}

/// `relation.explain(..)` of a read that runs several statements: collect what it sends, then
/// `EXPLAIN` each (Rails' `collecting_queries_for_explain`).
async fn run_explained(db: &Db, options: &ExplainOptions, run: impl AsyncFnOnce()) -> Value {
    let registry = Arc::new(ExplainRegistry::new());
    db.collect_explainable(&registry);
    registry.set_collect(true);
    run().await;
    registry.set_collect(false);
    let text = explain_collected_with(&registry, db, options)
        .await
        .unwrap();
    shape(db.dialect(), &text)
}

async fn x01(db: &Db) -> Value {
    shape(
        db.dialect(),
        &Author::filter(Author::id.eq(Id::new(1)))
            .explain(db)
            .await
            .unwrap(),
    )
}

async fn x02(db: &Db) -> Value {
    let q = Author::query()
        .join(Author::posts)
        .filter(Post::title.eq("a"))
        .order_by(Author::name)
        .limit(2);
    shape(db.dialect(), &q.explain(db).await.unwrap())
}

async fn x03(db: &Db) -> Value {
    run_explained(db, &ExplainOptions::new(), async || {
        Author::filter(Author::id.eq(Id::new(1)))
            .with(Author::posts)
            .all(db)
            .await
            .unwrap();
    })
    .await
}

async fn x04(db: &Db) -> Value {
    run_explained(db, &ExplainOptions::new(), async || {
        Author::query()
            .with(Author::posts)
            .order_by(Author::id)
            .all(db)
            .await
            .unwrap();
    })
    .await
}

async fn x05(db: &Db) -> Value {
    run_explained(db, &ExplainOptions::new(), async || {
        Author::filter(Author::id.eq(Id::new(1)))
            .eager_load(Author::posts)
            .all(db)
            .await
            .unwrap();
    })
    .await
}

async fn x06(db: &Db) -> Value {
    let none = ExplainOptions::new();
    json!({
        "count": run_explained(db, &none, async || { Post::filter(Post::author_id.eq(Id::new(1))).count(db).await.unwrap(); }).await,
        "pluck": run_explained(db, &none, async || { Post::query().order_by(Post::id).select(Post::title).all(db).await.unwrap(); }).await,
        "first": run_explained(db, &none, async || { Author::query().first(db).await.unwrap(); }).await,
        "sum": run_explained(db, &none, async || { Post::query().sum(Post::likes, db).await.unwrap(); }).await,
        "maximum": run_explained(db, &none, async || {
            Post::filter(Post::author_id.in_list([Id::new(1), Id::new(2)])).maximum(Post::id, db).await.unwrap();
        }).await,
    })
}

async fn x07(db: &Db) -> Value {
    let rel = || Post::filter(Post::author_id.eq(Id::new(1))).order_by(Post::id);
    let go = async |options: ExplainOptions| {
        shape(
            db.dialect(),
            &rel().explain_with(db, &options).await.unwrap(),
        )
    };
    json!({
        "analyze": go(ExplainOptions::new().analyze()).await,
        "verbose": go(ExplainOptions::new().verbose()).await,
        "buffers": go(ExplainOptions::new().analyze().buffers()).await,
        "strings": go(ExplainOptions::new().word("VERBOSE").word("ANALYZE").word("FORMAT JSON")).await,
        "json": go(ExplainOptions::new().json()).await,
        "costs_off": go(ExplainOptions::new().word("COSTS OFF")).await,
    })
}

async fn x08(db: &Db) -> Value {
    run_explained(db, &ExplainOptions::new().analyze(), async || {
        Author::filter(Author::id.eq(Id::new(1)))
            .with(Author::posts)
            .all(db)
            .await
            .unwrap();
    })
    .await
}
