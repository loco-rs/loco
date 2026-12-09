//! Workload steps (SPEC section 6). Each returns the JSON `value` the SPEC defines.

use std::collections::{BTreeMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use chrono::TimeZone;
use loco_orm::prelude::*;
use loco_orm::raw::FromRow;
use loco_orm::raw::{execute, query, RawQuery};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

use crate::r#gen::{digest, sha_hex};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("cms.01", |db| Box::pin(s01(db))),
    ("cms.02", |db| Box::pin(s02(db))),
    ("cms.03", |db| Box::pin(s03(db))),
    ("cms.04", |db| Box::pin(s04(db))),
    ("cms.05", |db| Box::pin(s05(db))),
    ("cms.06", |db| Box::pin(s06(db))),
    ("cms.07", |db| Box::pin(s07(db))),
    ("cms.08", |db| Box::pin(s08(db))),
    ("cms.09", |db| Box::pin(s09(db))),
    ("cms.10", |db| Box::pin(s10(db))),
    ("cms.11", |db| Box::pin(s11(db))),
    ("cms.12", |db| Box::pin(s12(db))),
    ("cms.13", |db| Box::pin(s13(db))),
    ("cms.14", |db| Box::pin(s14(db))),
    ("cms.15", |db| Box::pin(s15(db))),
    ("cms.16", |db| Box::pin(s16(db))),
    ("cms.17", |db| Box::pin(s17(db))),
    ("cms.18", |db| Box::pin(s18(db))),
    ("cms.19", |db| Box::pin(s19(db))),
    ("cms.20", |db| Box::pin(s20(db))),
    ("cms.21", |db| Box::pin(s21(db))),
    ("cms.22", |db| Box::pin(s22(db))),
    ("cms.23", |db| Box::pin(s23(db))),
    ("cms.24", |db| Box::pin(s24(db))),
    ("cms.25", |db| Box::pin(s25(db))),
    ("cms.26", |db| Box::pin(s26(db))),
    ("cms.27", |db| Box::pin(s27(db))),
    ("cms.28", |db| Box::pin(s28(db))),
    ("cms.29", |db| Box::pin(s29(db))),
    ("cms.30", |db| Box::pin(s30(db))),
    ("cms.43", |db| Box::pin(s43(db))),
];

// ---------------------------------------------------------------- helpers

/// NOW of the workload (CONVENTIONS section 1): the only clock a step may use.
pub fn now() -> Timestamp {
    chrono::Utc
        .with_ymd_and_hms(2024, 10, 27, 1, 30, 0)
        .unwrap()
}

fn fmt(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn fmt_opt(t: Option<Timestamp>) -> Value {
    t.map_or(Value::Null, |t| Value::String(fmt(t)))
}

fn nfc(s: &str) -> String {
    s.nfc().collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn text_digest(s: &str) -> Value {
    json!({"chars": s.chars().count(), "sha256": sha_hex(s.as_bytes())})
}

/// The `{"error": label}` of a failed call.
fn err(e: &loco_orm::Error) -> Value {
    json!({"error": e.label()})
}

/// `LIKE` pattern text for user input: escape `\`, `%`, `_` (SPEC 2.11).
fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn in_list(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn parse_json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

fn page_json(id: i64, path: &str, title: &str) -> Value {
    json!({"id": id, "path": path, "title": title})
}

// ---------------------------------------------------------------- reads

/// cms.01 page_by_path.
async fn s01(db: &Db) -> Value {
    let inputs = [
        "/about/team",
        "/caf\u{e9}",
        "/cafe\u{301}",
        "/About/Team",
        "/about/team/",
        "/nope",
    ];
    let mut out = Vec::new();
    for input in inputs {
        let p = nfc(input);
        let row = query::<(i64, String, String)>(
            "SELECT id, path, title FROM pages WHERE site_id = ? AND path_digest = ? AND status = 'published'",
        )
        .bind(1i64)
        .bind(digest(&p))
        .first(db)
        .await
        .unwrap();
        out.push(match row {
            Some((id, path, title)) => page_json(id, &path, &title),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn breadcrumb(db: &Db, id: i64) -> Vec<Value> {
    query::<(i64, String, String)>(
        "WITH RECURSIVE anc(id, parent_id, path, title, depth) AS (
           SELECT id, parent_id, path, title, depth FROM pages WHERE id = ?
           UNION ALL
           SELECT p.id, p.parent_id, p.path, p.title, p.depth FROM pages p JOIN anc a ON p.id = a.parent_id)
         SELECT id, path, title FROM anc ORDER BY depth ASC, id ASC",
    )
    .bind(id)
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|(id, path, title)| page_json(id, &path, &title))
    .collect()
}

/// cms.02 breadcrumbs.
async fn s02(db: &Db) -> Value {
    let p5 = breadcrumb(db, 5).await;
    let p149 = breadcrumb(db, 149).await;
    let p149 = if p149.is_empty() {
        json!({"error": "not_found"})
    } else {
        json!({"count": p149.len(), "first": p149.first(), "last": p149.last()})
    };
    json!({"p5": p5, "p149": p149})
}

/// cms.03 subtree.
async fn s03(db: &Db) -> Value {
    let page = query::<(i64, String)>("SELECT site_id, path FROM pages WHERE id = ?")
        .bind(2i64)
        .one(db)
        .await
        .unwrap();
    let pattern = format!("{}/%", like_escape(&page.1));
    let rows = query::<(String, i32, String)>(
        "SELECT path, depth, status FROM pages WHERE site_id = ? AND path LIKE ? ESCAPE '\\' ORDER BY path, id",
    )
    .bind(page.0)
    .bind(pattern)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(path, depth, status)| json!({"path": path, "depth": depth, "status": status}))
            .collect(),
    )
}

/// cms.04 navigation_tree: three queries, preloaded level by level.
async fn s04(db: &Db) -> Value {
    type Row = (i64, Option<i64>, String, String, String);
    let nav = |m: &str| parse_json(m).get("nav") != Some(&Value::Bool(false));
    let mut levels: Vec<Vec<Row>> = Vec::new();
    let roots = query::<Row>(
        "SELECT id, parent_id, title, path, metadata FROM pages
         WHERE site_id = ? AND parent_id IS NULL AND status = 'published' ORDER BY position, id",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    levels.push(roots.into_iter().filter(|r| nav(&r.4)).collect());
    for _ in 1..3 {
        let ids: Vec<i64> = levels.last().unwrap().iter().map(|r| r.0).collect();
        if ids.is_empty() {
            levels.push(Vec::new());
            continue;
        }
        let sql = format!(
            "SELECT id, parent_id, title, path, metadata FROM pages
             WHERE site_id = ? AND parent_id IN ({}) AND status = 'published' ORDER BY position, id",
            in_list(ids.len())
        );
        let mut q = query::<Row>(&sql).bind(1i64);
        for id in &ids {
            q = q.bind(*id);
        }
        let rows = q.all(db).await.unwrap();
        levels.push(rows.into_iter().filter(|r| nav(&r.4)).collect());
    }
    fn build(levels: &[Vec<Row>], depth: usize, parent: Option<i64>) -> Vec<Value> {
        levels[depth]
            .iter()
            .filter(|r| r.1 == parent)
            .map(|r| {
                let children = if depth + 1 < levels.len() {
                    build(levels, depth + 1, Some(r.0))
                } else {
                    Vec::new()
                };
                json!({"title": r.2, "path": r.3, "children": children})
            })
            .collect()
    }
    Value::Array(build(&levels, 0, None))
}

/// cms.05 post_index_with_tags.
async fn s05(db: &Db) -> Value {
    let total =
        query::<(i64,)>("SELECT COUNT(*) FROM posts WHERE site_id = ? AND status = 'published'")
            .bind(1i64)
            .one(db)
            .await
            .unwrap()
            .0;
    let posts = query::<(i64, String, String, Option<i64>, Option<Timestamp>)>(
        "SELECT id, slug, title, author_id, published_at FROM posts
         WHERE site_id = ? AND status = 'published' ORDER BY published_at DESC, id DESC LIMIT 10 OFFSET 0",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    let ids: Vec<i64> = posts.iter().map(|p| p.0).collect();
    let authors: Vec<i64> = posts.iter().filter_map(|p| p.3).collect();
    let mut names: BTreeMap<i64, String> = BTreeMap::new();
    if !authors.is_empty() {
        let sql = format!(
            "SELECT id, display_name FROM authors WHERE id IN ({})",
            in_list(authors.len())
        );
        let mut q = query::<(i64, String)>(&sql);
        for a in &authors {
            q = q.bind(*a);
        }
        names.extend(q.all(db).await.unwrap());
    }
    let mut tags: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    if !ids.is_empty() {
        let sql = format!(
            "SELECT tg.taggable_id, t.slug FROM taggings tg JOIN tags t ON t.id = tg.tag_id
             WHERE tg.taggable_type = 'Post' AND tg.context = 'tags' AND tg.taggable_id IN ({})
             ORDER BY t.slug, t.id",
            in_list(ids.len())
        );
        let mut q = query::<(i64, String)>(&sql);
        for id in &ids {
            q = q.bind(*id);
        }
        for (post, slug) in q.all(db).await.unwrap() {
            tags.entry(post).or_default().push(slug);
        }
    }
    let items: Vec<Value> = posts
        .into_iter()
        .map(|(id, slug, title, author, published)| {
            json!({
                "slug": slug, "title": title,
                "author": author.and_then(|a| names.get(&a).cloned()),
                "published_at": fmt_opt(published),
                "tags": tags.get(&id).cloned().unwrap_or_default(),
            })
        })
        .collect();
    json!({"total": total, "items": items})
}

/// cms.06 comment_thread.
async fn s06(db: &Db) -> Value {
    let rows = query::<(i64, Option<i64>, String)>(
        "SELECT id, parent_id, author_name FROM comments
         WHERE commentable_type = 'Post' AND commentable_id = ? AND status = 1 ORDER BY created_at, id",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    fn build(rows: &[(i64, Option<i64>, String)], parent: Option<i64>) -> Vec<Value> {
        rows.iter()
            .filter(|r| r.1 == parent)
            .map(|r| json!({"id": r.0, "author_name": r.2, "replies": build(rows, Some(r.0))}))
            .collect()
    }
    Value::Array(build(&rows, None))
}

/// cms.07 tagged_items: one query per taggable type.
async fn s07(db: &Db) -> Value {
    let tag = query::<(i64,)>("SELECT id FROM tags WHERE site_id = ? AND slug = ?")
        .bind(1i64)
        .bind("rust".to_string())
        .one(db)
        .await
        .unwrap()
        .0;
    let mut out = BTreeMap::new();
    for (ty, sql, key) in [
        ("Post", "SELECT slug FROM posts WHERE id IN (SELECT taggable_id FROM taggings WHERE tag_id = ? AND taggable_type = 'Post') ORDER BY id", "posts"),
        ("Page", "SELECT path FROM pages WHERE id IN (SELECT taggable_id FROM taggings WHERE tag_id = ? AND taggable_type = 'Page') ORDER BY id", "pages"),
        ("Attachment", "SELECT filename FROM attachments WHERE id IN (SELECT taggable_id FROM taggings WHERE tag_id = ? AND taggable_type = 'Attachment') ORDER BY id", "attachments"),
    ] {
        let _ = ty;
        let rows = query::<(String,)>(sql).bind(tag).all(db).await.unwrap();
        out.insert(key, rows.into_iter().map(|r| r.0).collect::<Vec<_>>());
    }
    json!(out)
}

/// cms.08 tag_cloud.
async fn s08(db: &Db) -> Value {
    let rows = query::<(String, i32)>(
        "SELECT slug, taggings_count FROM tags WHERE site_id = ? AND taggings_count > 0
         ORDER BY taggings_count DESC, slug, id",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, c)| json!({"slug": s, "count": c}))
            .collect(),
    )
}

/// cms.09 featured_posts_json (SQLite JSON form).
async fn s09(db: &Db) -> Value {
    let rows = query::<(String,)>(
        "SELECT slug FROM posts WHERE site_id = ? AND json_extract(metadata, '$.featured') = 1 ORDER BY id",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(rows.into_iter().map(|r| Value::String(r.0)).collect())
}

/// cms.10 json_null_vs_sql_null.
async fn s10(db: &Db) -> Value {
    let (sql_null, json_null, other) = query::<(i64, i64, i64)>(
        "SELECT COALESCE(SUM(metadata IS NULL), 0),
                COALESCE(SUM(metadata IS NOT NULL AND json_type(metadata) = 'null'), 0),
                COALESCE(SUM(metadata IS NOT NULL AND json_type(metadata) <> 'null'), 0)
         FROM posts",
    )
    .one(db)
    .await
    .unwrap();
    json!({"sql_null": sql_null, "json_null": json_null, "other": other})
}

/// cms.11 series_lookup_json.
async fn s11(db: &Db) -> Value {
    let rows = query::<(String, i64)>(
        "SELECT slug, json_extract(metadata, '$.series.part') FROM posts
         WHERE json_extract(metadata, '$.series.name') = ? ORDER BY id",
    )
    .bind("Counters".to_string())
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, p)| json!({"slug": s, "part": p}))
            .collect(),
    )
}

/// cms.12 version_history_digest.
async fn s12(db: &Db) -> Value {
    let rows = query::<(i32, String, String)>(
        "SELECT version_number, title, body FROM page_versions WHERE page_id = ? ORDER BY version_number",
    )
    .bind(12i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(n, t, b)| json!({"version_number": n, "title": t, "body": text_digest(&b)}))
            .collect(),
    )
}

/// cms.13 moderation_queue.
async fn s13(db: &Db) -> Value {
    let rows = query::<(i64, String, String, String)>(
        "SELECT c.id, c.commentable_type, COALESCE(p.title, pg.title), c.author_name FROM comments c
         LEFT JOIN posts p ON c.commentable_type = 'Post' AND p.id = c.commentable_id AND p.site_id = ?
         LEFT JOIN pages pg ON c.commentable_type = 'Page' AND pg.id = c.commentable_id AND pg.site_id = ?
         WHERE c.status = 0 AND (p.id IS NOT NULL OR pg.id IS NOT NULL)
         ORDER BY c.created_at, c.id LIMIT 20",
    )
    .bind(1i64)
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, on, title, name)| json!({"id": id, "on": on, "title": title, "author_name": name}))
            .collect(),
    )
}

/// cms.14 attachment_search_like.
async fn s14(db: &Db) -> Value {
    let pattern = format!("%{}%", like_escape("100%_"));
    let rows = query::<(String,)>(
        "SELECT filename FROM attachments WHERE site_id = ? AND filename LIKE ? ESCAPE '\\' ORDER BY id",
    )
    .bind(1i64)
    .bind(pattern)
    .all(db)
    .await
    .unwrap();
    Value::Array(rows.into_iter().map(|r| Value::String(r.0)).collect())
}

/// cms.15 attachment_blobs.
async fn s15(db: &Db) -> Value {
    let rows = query::<(i64, Option<Vec<u8>>)>(
        "SELECT id, thumbnail FROM attachments WHERE id IN (1, 2, 3, 4, 5) ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, t)| json!({"id": id, "thumbnail": t.map(|b| hex(&b))}))
            .collect(),
    )
}

/// cms.16 orphan_attachment_bytes.
async fn s16(db: &Db) -> Value {
    let by_site = query::<(i64, i64, i64)>(
        "SELECT site_id, COUNT(*), COALESCE(SUM(byte_size), 0) FROM attachments
         WHERE attachable_type IS NULL GROUP BY site_id ORDER BY site_id",
    )
    .all(db)
    .await
    .unwrap();
    let total = query::<(i64,)>(
        "SELECT COALESCE(SUM(byte_size), 0) FROM attachments WHERE attachable_type IS NULL",
    )
    .one(db)
    .await
    .unwrap()
    .0;
    json!({
        "by_site": by_site.into_iter().map(|(s, c, b)| json!({"site_id": s, "count": c, "bytes": b})).collect::<Vec<_>>(),
        "total_bytes": total,
    })
}

/// cms.17 resolve_redirects.
async fn s17(db: &Db) -> Value {
    let mut out = Vec::new();
    for input in ["/a", "/old-about", "/loop1", "/none"] {
        let mut path = nfc(input);
        let mut seen: HashSet<String> = HashSet::from([path.clone()]);
        let mut codes: Vec<i64> = Vec::new();
        let mut result = None;
        while codes.len() < 5 {
            let hit = query::<(String, i64)>(
                "SELECT to_path, status_code FROM redirects WHERE site_id = ? AND from_path_digest = ?",
            )
            .bind(1i64)
            .bind(digest(&path))
            .first(db)
            .await
            .unwrap();
            let Some((to, code)) = hit else {
                if codes.is_empty() {
                    result = Some(json!({"error": "not_found"}));
                }
                break;
            };
            codes.push(code);
            path = nfc(&to);
            if !seen.insert(path.clone()) {
                result = Some(json!({"error": "conflict"}));
                break;
            }
        }
        out.push(
            result.unwrap_or_else(
                || json!({"final": path, "hops": codes.len(), "status_codes": codes}),
            ),
        );
    }
    Value::Array(out)
}

/// cms.18 top_posts_per_author.
async fn s18(db: &Db) -> Value {
    let rows = query::<(i64, String, i64, i64)>(
        "SELECT author_id, slug, view_count, rn FROM (
           SELECT author_id, slug, view_count, id,
                  ROW_NUMBER() OVER (PARTITION BY author_id ORDER BY view_count DESC, id) AS rn
           FROM posts WHERE site_id = ? AND status = 'published' AND author_id IS NOT NULL)
         WHERE rn <= 2 ORDER BY author_id, rn",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(a, s, v, r)| json!({"author_id": a, "slug": s, "view_count": v, "rank": r}))
            .collect(),
    )
}

/// cms.19 due_for_publishing.
async fn s19(db: &Db) -> Value {
    let mut out = BTreeMap::new();
    for (key, sql) in [
        ("pages", "SELECT id FROM pages WHERE status = 'scheduled' AND publish_at <= ? ORDER BY publish_at, id"),
        ("posts", "SELECT id FROM posts WHERE status = 'scheduled' AND publish_at <= ? ORDER BY publish_at, id"),
    ] {
        let rows = query::<(i64,)>(sql).bind(now()).all(db).await.unwrap();
        out.insert(key, rows.into_iter().map(|r| r.0).collect::<Vec<_>>());
    }
    json!(out)
}

/// cms.20 page_children_counts.
async fn s20(db: &Db) -> Value {
    let rows = query::<(String, i64)>(
        "SELECT p.path, COUNT(c.id) AS children FROM pages p LEFT JOIN pages c ON c.parent_id = p.id
         WHERE p.site_id = ? GROUP BY p.id, p.path HAVING COUNT(c.id) > 0
         ORDER BY children DESC, p.path, p.id",
    )
    .bind(1i64)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, c)| json!({"path": p, "children": c}))
            .collect(),
    )
}

// ---------------------------------------------------------------- writes

/// A failed unit: a database error, or an application label (`stale`, `conflict`, ..).
enum E {
    Db(loco_orm::Error),
    App(&'static str),
}

impl From<loco_orm::Error> for E {
    fn from(e: loco_orm::Error) -> Self {
        E::Db(e)
    }
}

fn eval(e: E) -> Value {
    match e {
        E::Db(e) => err(&e),
        E::App(l) => json!({"error": l}),
    }
}

/// Insert a page and its version 1 and point `current_version_id` at it (cms.21/22/23/40).
async fn create_page(
    tx: &Transaction<'_>,
    site: i64,
    parent: Option<i64>,
    slug: &str,
    title: &str,
    body: &str,
    author: i64,
) -> Result<(i64, String, i64, i64, i64), E> {
    let slug = nfc(slug);
    let (path, depth) = match parent {
        Some(pid) => {
            let (pp, pd) = query::<(String, i64)>("SELECT path, depth FROM pages WHERE id = ?")
                .bind(pid)
                .one(tx)
                .await?;
            (format!("{pp}/{slug}"), pd + 1)
        }
        None => (format!("/{slug}"), 0),
    };
    let (maxpos,) = match parent {
        Some(pid) => query::<(Option<i64>,)>(
            "SELECT MAX(position) FROM pages WHERE site_id = ? AND parent_id = ?",
        )
        .bind(site)
        .bind(pid),
        None => query::<(Option<i64>,)>(
            "SELECT MAX(position) FROM pages WHERE site_id = ? AND parent_id IS NULL",
        )
        .bind(site),
    }
    .one(tx)
    .await?;
    let position = maxpos.unwrap_or(0) + 1;
    let (page_id,) = bind_opt(query::<(i64,)>(
        "INSERT INTO pages (site_id, parent_id, slug, path, path_digest, depth, position, title, status, author_id,
                            template, metadata, lock_version, created_at, updated_at)
         VALUES (?,?,?,?,?,?,?,?,'draft',?,'default','{}',0,?,?) RETURNING id",
    )
    .bind(site), parent)
    .bind(slug.clone())
    .bind(path.clone())
    .bind(digest(&path))
    .bind(depth)
    .bind(position)
    .bind(title.to_string())
    .bind(author)
    .bind(now())
    .bind(now())
    .one(tx)
    .await?;
    let (vid,) = query::<(i64,)>(
        "INSERT INTO page_versions (page_id, version_number, title, body, body_format, author_id, change_note, created_at)
         VALUES (?,1,?,?,'markdown',?,NULL,?) RETURNING id",
    )
    .bind(page_id)
    .bind(title.to_string())
    .bind(body.to_string())
    .bind(author)
    .bind(now())
    .one(tx)
    .await?;
    execute("UPDATE pages SET current_version_id = ? WHERE id = ?")
        .bind(vid)
        .bind(page_id)
        .run(tx)
        .await?;
    Ok((page_id, path, depth, position, vid))
}

fn bind_opt<T: FromRow>(q: RawQuery<T>, v: Option<i64>) -> RawQuery<T> {
    match v {
        Some(v) => q.bind(v),
        None => q.bind_null::<i64>(),
    }
}

async fn create_page_unit(db: &Db, parent: Option<i64>, slug: &str) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let (id, path, depth, position, vid) =
                create_page(tx, 1, parent, slug, "Careers", "# Careers\n", 2).await?;
            Ok(json!({"page": {"id": id, "path": path, "depth": depth, "position": position}, "version_id": vid}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.21 create_page_with_version.
async fn s21(db: &Db) -> Value {
    create_page_unit(db, Some(2), "careers").await
}

/// cms.22 duplicate_child_slug.
async fn s22(db: &Db) -> Value {
    create_page_unit(db, Some(2), "team").await
}

/// cms.23 duplicate_root_slug.
async fn s23(db: &Db) -> Value {
    create_page_unit(db, None, "home").await
}

/// Edit a page loaded at `loaded` lock_version: new version, optimistic UPDATE (cms.24/25).
async fn edit_page(db: &Db, page: i64, loaded: i64, title: &str, body: &str, author: i64) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let (n,) = query::<(i64,)>("SELECT MAX(version_number) FROM page_versions WHERE page_id = ?")
                .bind(page)
                .one(tx)
                .await?;
            let (vid,) = query::<(i64,)>(
                "INSERT INTO page_versions (page_id, version_number, title, body, body_format, author_id, change_note, created_at)
                 VALUES (?,?,?,?,'markdown',?,NULL,?) RETURNING id",
            )
            .bind(page)
            .bind(n + 1)
            .bind(title.to_string())
            .bind(body.to_string())
            .bind(author)
            .bind(now())
            .one(tx)
            .await?;
            let rows = execute(
                "UPDATE pages SET title = ?, current_version_id = ?, lock_version = lock_version + 1, updated_at = ?
                 WHERE id = ? AND lock_version = ?",
            )
            .bind(title.to_string())
            .bind(vid)
            .bind(now())
            .bind(page)
            .bind(loaded)
            .run(tx)
            .await?;
            if rows == 0 {
                return Err(E::App("stale"));
            }
            Ok(json!({"version_number": n + 1, "lock_version": loaded + 1}))
        })
        .await;
    r.unwrap_or_else(eval)
}

async fn loaded_lock(db: &Db, page: i64) -> i64 {
    query::<(i64,)>("SELECT lock_version FROM pages WHERE id = ?")
        .bind(page)
        .one(db)
        .await
        .unwrap()
        .0
}

/// cms.24 edit_page_new_version.
async fn s24(db: &Db) -> Value {
    let l = loaded_lock(db, 2).await;
    edit_page(db, 2, l, "About us", "About us, rewritten.\n", 1).await
}

/// cms.25 edit_page_stale.
async fn s25(db: &Db) -> Value {
    let a_lock = loaded_lock(db, 2).await;
    let b_lock = loaded_lock(db, 2).await;
    let a = edit_page(db, 2, a_lock, "About us", "About us, rewritten.\n", 1).await;
    let b = edit_page(db, 2, b_lock, "About B", "About B.\n", 1).await;
    json!({"a": a, "b": b})
}

struct Moved {
    id: i64,
    old: String,
    new: String,
    depth: i64,
}

const SUBTREE: &str = "WITH RECURSIVE t(id, path, depth) AS (
    SELECT id, path, depth FROM pages WHERE id = ?
    UNION ALL SELECT p.id, p.path, p.depth FROM pages p JOIN t ON p.parent_id = t.id)
  SELECT id, path, depth FROM t ORDER BY depth, id";

/// Re-parent and/or rename a page and rewrite path, digest and depth of its whole subtree
/// in the application (cms.26/43).
async fn relocate(
    tx: &Transaction<'_>,
    root: i64,
    new_parent: Option<i64>,
    new_slug: Option<&str>,
    new_position: Option<i64>,
) -> Result<Vec<Moved>, E> {
    let tree = query::<(i64, String, i64)>(SUBTREE)
        .bind(root)
        .all(tx)
        .await?;
    let (_, old_root, old_depth) = tree[0].clone();
    let (cur_parent, cur_slug) =
        query::<(Option<i64>, String)>("SELECT parent_id, slug FROM pages WHERE id = ?")
            .bind(root)
            .one(tx)
            .await?;
    let parent = new_parent.or(cur_parent);
    if let Some(np) = new_parent {
        if tree.iter().any(|(id, _, _)| *id == np) {
            return Err(E::App("conflict"));
        }
    }
    let slug = nfc(new_slug.unwrap_or(&cur_slug));
    let (new_root, new_depth) = match parent {
        Some(pid) => {
            let (pp, pd) = query::<(String, i64)>("SELECT path, depth FROM pages WHERE id = ?")
                .bind(pid)
                .one(tx)
                .await?;
            (format!("{pp}/{slug}"), pd + 1)
        }
        None => (format!("/{slug}"), 0),
    };
    let mut moved = Vec::new();
    for (id, path, depth) in &tree {
        let new = format!("{new_root}{}", &path[old_root.len()..]);
        let d = depth - old_depth + new_depth;
        if *id == root {
            let q = execute(
                "UPDATE pages SET parent_id = ?, slug = ?, position = COALESCE(?, position), path = ?, path_digest = ?, depth = ?, updated_at = ?, lock_version = lock_version + 1 WHERE id = ?",
            );
            let q = match parent {
                Some(p) => q.bind(p),
                None => q.bind_null::<i64>(),
            }
            .bind(slug.clone());
            let q = match new_position {
                Some(p) => q.bind(p),
                None => q.bind_null::<i64>(),
            };
            q.bind(new.clone())
                .bind(digest(&new))
                .bind(d)
                .bind(now())
                .bind(*id)
                .run(tx)
                .await?;
        } else {
            execute("UPDATE pages SET path = ?, path_digest = ?, depth = ?, updated_at = ?, lock_version = lock_version + 1 WHERE id = ?")
                .bind(new.clone())
                .bind(digest(&new))
                .bind(d)
                .bind(now())
                .bind(*id)
                .run(tx)
                .await?;
        }
        moved.push(Moved {
            id: *id,
            old: path.clone(),
            new,
            depth: d,
        });
    }
    Ok(moved)
}

async fn add_redirect(tx: &Transaction<'_>, from: &str, to: &str) -> Result<(), E> {
    execute(
        "INSERT INTO redirects (site_id, from_path, from_path_digest, to_path, status_code, hits, last_hit_at, created_at, updated_at)
         VALUES (1,?,?,?,301,0,NULL,?,?)",
    )
    .bind(from.to_string())
    .bind(digest(from))
    .bind(to.to_string())
    .bind(now())
    .bind(now())
    .run(tx)
    .await?;
    Ok(())
}

/// cms.26 move_subtree.
async fn s26(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let mut moved = relocate(tx, 3, Some(1), None, Some(1)).await?;
            for m in &moved {
                add_redirect(tx, &m.old, &m.new).await?;
            }
            moved.sort_by(|a, b| a.new.cmp(&b.new));
            let n = moved.len();
            Ok(json!({
                "moved": moved.iter().map(|m| json!({"id": m.id, "path": m.new, "depth": m.depth})).collect::<Vec<_>>(),
                "redirects": n
            }))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.27 move_into_own_subtree.
async fn s27(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            relocate(tx, 2, Some(5), None, None).await?;
            Ok(json!(null))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.28 delete_page_with_children.
async fn s28(db: &Db) -> Value {
    match execute("DELETE FROM pages WHERE id = ?")
        .bind(2i64)
        .run(db)
        .await
    {
        Ok(_) => json!({"deleted": true}),
        Err(e) => err(&e),
    }
}

/// cms.29 delete_leaf_page_cleanup.
async fn s29(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let count = async |sql: &str| -> Result<i64, E> {
                Ok(query::<(i64,)>(sql).bind(4i64).one(tx).await?.0)
            };
            let taggings = count("SELECT COUNT(*) FROM taggings WHERE taggable_type = 'Page' AND taggable_id = ?").await?;
            let comments = count("SELECT COUNT(*) FROM comments WHERE commentable_type = 'Page' AND commentable_id = ?").await?;
            let attachments = count("SELECT COUNT(*) FROM attachments WHERE attachable_type = 'Page' AND attachable_id = ?").await?;
            let versions = count("SELECT COUNT(*) FROM page_versions WHERE page_id = ?").await?;
            let tags = query::<(i64,)>(
                "SELECT tag_id FROM taggings WHERE taggable_type = 'Page' AND taggable_id = ? ORDER BY id",
            )
            .bind(4i64)
            .all(tx)
            .await?;
            for (t,) in tags {
                execute("UPDATE tags SET taggings_count = taggings_count - 1 WHERE id = ?").bind(t).run(tx).await?;
            }
            execute("DELETE FROM taggings WHERE taggable_type = 'Page' AND taggable_id = ?").bind(4i64).run(tx).await?;
            execute("DELETE FROM comments WHERE commentable_type = 'Page' AND commentable_id = ?").bind(4i64).run(tx).await?;
            execute("UPDATE attachments SET attachable_type = NULL, attachable_id = NULL, updated_at = ? WHERE attachable_type = 'Page' AND attachable_id = ?")
                .bind(now())
                .bind(4i64)
                .run(tx)
                .await?;
            execute("DELETE FROM pages WHERE id = ?").bind(4i64).run(tx).await?;
            Ok(json!({"taggings": taggings, "comments": comments, "attachments_detached": attachments, "versions": versions}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// One publish pass over due pages and posts (cms.30/31).
async fn publish_due(db: &Db) -> Result<(Vec<i64>, Vec<i64>), E> {
    db.transaction(async |tx| {
        let mut out = Vec::new();
        for table in ["pages", "posts"] {
            let sel = format!("SELECT id FROM {table} WHERE status = 'scheduled' AND publish_at <= ? ORDER BY id");
            let ids: Vec<i64> = query::<(i64,)>(&sel).bind(now()).all(tx).await?.into_iter().map(|r| r.0).collect();
            for id in &ids {
                execute(&format!(
                    "UPDATE {table} SET status = 'published', published_at = publish_at, publish_at = NULL, updated_at = ? WHERE id = ?"
                ))
                .bind(now())
                .bind(*id)
                .run(tx)
                .await?;
            }
            out.push(ids);
        }
        let posts = out.pop().unwrap();
        let pages = out.pop().unwrap();
        Ok::<_, E>((pages, posts))
    })
    .await
}

/// cms.30 publish_due.
async fn s30(db: &Db) -> Value {
    match publish_due(db).await {
        Ok((pages, posts)) => json!({"pages": pages, "posts": posts}),
        Err(e) => eval(e),
    }
}

/// cms.43 rename_slug_with_redirects.
async fn s43(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let moved = relocate(tx, 2, None, Some("about-us"), None).await?;
            let mut repointed = 0u64;
            for m in &moved {
                repointed += execute("UPDATE redirects SET to_path = ?, updated_at = ? WHERE to_path = ?")
                    .bind(m.new.clone())
                    .bind(now())
                    .bind(m.old.clone())
                    .run(tx)
                    .await?;
            }
            for m in &moved {
                add_redirect(tx, &m.old, &m.new).await?;
            }
            Ok(json!({"pages_updated": moved.len(), "redirects_created": moved.len(), "redirects_repointed": repointed}))
        })
        .await;
    r.unwrap_or_else(eval)
}
