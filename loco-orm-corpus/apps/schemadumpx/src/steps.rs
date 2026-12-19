//! Workload steps. Each returns the JSON `value` the SPEC defines. Loco's dump text is reduced to the same
//! structure as Rails' `schema.rb`: tables, each with columns, indexes, foreign keys and checks.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Map, Value};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("D01", |db| Box::pin(d01(db))),
    ("D02", |db| Box::pin(d02(db))),
    ("D03", |db| Box::pin(d03(db))),
];

type CallChain = (String, Vec<String>, Vec<(String, String)>);
/// `t.string("s").limit(20).default("x")` -> (`string`, [`"s"`], [(`limit`, `20`), (`default`, `"x"`)]).
fn call_chain(line: &str) -> Option<CallChain> {
    let line = line.trim().trim_end_matches(';');
    let rest = line
        .strip_prefix("t.")
        .or_else(|| line.strip_prefix("s."))?;
    let mut calls: Vec<(String, String)> = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut cur = String::new();
    let mut parts: Vec<String> = Vec::new();
    let mut prev = ' ';
    for c in rest.chars() {
        if in_str {
            cur.push(c);
            if c == '"' && prev != '\\' {
                in_str = false;
            }
        } else {
            match c {
                '"' => {
                    in_str = true;
                    cur.push(c);
                }
                '(' | '[' => {
                    depth += 1;
                    cur.push(c);
                }
                ')' | ']' => {
                    depth -= 1;
                    cur.push(c);
                }
                '.' if depth == 0 => {
                    parts.push(std::mem::take(&mut cur));
                }
                _ => cur.push(c),
            }
        }
        prev = c;
    }
    parts.push(cur);
    for p in &parts {
        let open = p.find('(')?;
        let name = p[..open].to_owned();
        let args = p[open + 1..p.rfind(')')?].to_owned();
        calls.push((name, args));
    }
    let (method, args) = calls.remove(0);
    Some((method, split_args(&args), calls))
}

fn split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut cur = String::new();
    for c in args.chars() {
        match c {
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            '[' | '(' if !in_str => {
                depth += 1;
                cur.push(c);
            }
            ']' | ')' if !in_str => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 && !in_str => out.push(std::mem::take(&mut cur).trim().to_owned()),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

fn unq(s: &str) -> String {
    s.trim().trim_matches('"').to_owned()
}

/// A default as a comparable text: numbers by value, booleans, strings without quotes.
fn norm_default(raw: &str) -> Value {
    let t = unq(raw);
    let t = t.trim_matches('\'');
    match t.parse::<f64>() {
        Ok(n) => json!(n),
        Err(_) => json!(t),
    }
}

fn norm_type(m: &str) -> &'static str {
    match m {
        "string" => "string",
        "text" => "text",
        "integer" => "integer",
        "bigint" | "big_integer" => "bigint",
        "small_integer" => "smallint",
        "float" | "double" => "float",
        "decimal" => "decimal",
        "boolean" => "boolean",
        "date" => "date",
        "datetime" | "timestamp" => "datetime",
        "time" => "time",
        "binary" => "binary",
        "json" | "jsonb" => "json",
        _ => "other",
    }
}

struct Parsed {
    columns: Vec<Value>,
    indexes: Vec<Value>,
    checks: Vec<Value>,
    fks: Vec<Value>,
}

fn parse(text: &str) -> Map<String, Value> {
    let mut tables: Map<String, Value> = Map::new();
    let mut current: Option<(String, Parsed)> = None;
    let finish = |tables: &mut Map<String, Value>, cur: Option<(String, Parsed)>| {
        if let Some((name, p)) = cur {
            tables.insert(
                name,
                json!({"columns": p.columns, "indexes": p.indexes, "checks": p.checks, "fks": p.fks}),
            );
        }
    };
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("s.create_table(") {
            finish(&mut tables, current.take());
            let name = unq(l
                .trim_start_matches("s.create_table(")
                .split(',')
                .next()
                .unwrap_or(""));
            current = Some((
                name,
                Parsed {
                    columns: vec![],
                    indexes: vec![],
                    checks: vec![],
                    fks: vec![],
                },
            ));
            continue;
        }
        if l.starts_with("s.add_foreign_key(") {
            finish(&mut tables, current.take());
            if let Some((_, args, chain)) = call_chain(l) {
                let mut fk = Map::new();
                fk.insert("table".into(), json!(unq(&args[0])));
                fk.insert("to".into(), json!(unq(&args[1])));
                for (n, a) in chain {
                    if n == "column" {
                        fk.insert("column".into(), json!(unq(&a)));
                    }
                    if n == "on_delete" {
                        fk.insert(
                            "on_delete".into(),
                            json!(a.trim_start_matches("OnDelete::").to_lowercase()),
                        );
                    }
                }
                finish_fk(&mut tables, fk);
            }
            continue;
        }
        let Some((_, parsed)) = current.as_mut() else {
            continue;
        };
        let Some((method, args, chain)) = call_chain(l) else {
            continue;
        };
        match method.as_str() {
            "id" => parsed
                .columns
                .push(json!({"name": "id", "type": "bigint", "pk": true})),
            "index" => {
                let cols: Vec<String> = args[0]
                    .trim_matches(['[', ']'])
                    .split(',')
                    .map(unq)
                    .collect();
                let mut ix = Map::new();
                ix.insert("columns".into(), json!(cols));
                ix.insert("unique".into(), json!(false));
                for (n, a) in chain {
                    match n.as_str() {
                        "name" => {
                            ix.insert("name".into(), json!(unq(&a)));
                        }
                        "unique" => {
                            ix.insert("unique".into(), json!(true));
                        }
                        "where_" => {
                            ix.insert(
                                "where".into(),
                                json!(unq(&a).to_lowercase().replace(' ', "")),
                            );
                        }
                        _ => {}
                    }
                }
                parsed.indexes.push(Value::Object(ix));
            }
            "check_constraint" => {
                parsed
                    .checks
                    .push(json!({"name": unq(&args[0]), "expr": unq(&args[1]).replace(' ', "")}));
            }
            m => {
                let mut col = Map::new();
                col.insert("name".into(), json!(unq(&args[0])));
                col.insert("type".into(), json!(norm_type(m)));
                col.insert("null".into(), json!(false));
                if m == "decimal" && args.len() == 3 {
                    col.insert(
                        "precision".into(),
                        json!(args[1].parse::<i64>().unwrap_or(0)),
                    );
                    col.insert("scale".into(), json!(args[2].parse::<i64>().unwrap_or(0)));
                }
                for (n, a) in chain {
                    match n.as_str() {
                        "null" => {
                            col.insert("null".into(), json!(true));
                        }
                        "limit" => {
                            col.insert("limit".into(), json!(a.parse::<i64>().unwrap_or(0)));
                        }
                        "precision" => {
                            col.insert("precision".into(), json!(a.parse::<i64>().unwrap_or(0)));
                        }
                        "scale" => {
                            col.insert("scale".into(), json!(a.parse::<i64>().unwrap_or(0)));
                        }
                        "default" | "default_sql" => {
                            col.insert("default".into(), norm_default(&a));
                        }
                        "comment" => {
                            col.insert("comment".into(), json!(unq(&a)));
                        }
                        _ => {}
                    }
                }
                parsed.columns.push(Value::Object(col));
            }
        }
    }
    finish(&mut tables, current.take());
    tables
}

fn finish_fk(tables: &mut Map<String, Value>, fk: Map<String, Value>) {
    let table = fk
        .get("table")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if let Some(t) = tables.get_mut(&table).and_then(Value::as_object_mut) {
        let mut entry = fk.clone();
        entry.remove("table");
        if let Some(a) = t.get_mut("fks").and_then(Value::as_array_mut) {
            a.push(Value::Object(entry));
        }
    }
}

async fn tables(db: &Db) -> Map<String, Value> {
    let dump = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .unwrap();
    parse(&dump.render())
}

async fn section(db: &Db, key: &str) -> Value {
    let all = tables(db).await;
    let out: Map<String, Value> = all
        .into_iter()
        .map(|(name, t)| (name, t.get(key).cloned().unwrap_or(Value::Null)))
        .collect();
    Value::Object(out)
}

async fn d01(db: &Db) -> Value {
    section(db, "columns").await
}
async fn d02(db: &Db) -> Value {
    section(db, "indexes").await
}
async fn d03(db: &Db) -> Value {
    let all = tables(db).await;
    let out: Map<String, Value> = all
        .into_iter()
        .map(|(name, t)| (name, json!({"fks": t["fks"], "checks": t["checks"]})))
        .collect();
    Value::Object(out)
}
