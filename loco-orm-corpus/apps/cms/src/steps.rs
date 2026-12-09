//! Workload steps (SPEC section 6). Each returns the JSON `value` the SPEC defines.

use std::collections::{BTreeMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use chrono::TimeZone;
use loco_orm::prelude::*;
use loco_orm::raw::FromRow;
use loco_orm::raw::{execute, query, RawQuery};
use loco_orm::Primary;
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

use crate::r#gen::{digest, sha_hex};
use crate::schema::{
    Attachment, Author, Comment, Page, PageLineage, PageVersion, Post, RankedPost, Redirect, Tag,
    Tagging,
};
use loco_orm::sql::{count, count_of, row_number, sum, Window};

loco_orm::alias!(Child = Page as "children");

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
    ("cms.31", |db| Box::pin(s31(db))),
    ("cms.32", |db| Box::pin(s32(db))),
    ("cms.33", |db| Box::pin(s33(db))),
    ("cms.34", |db| Box::pin(s34(db))),
    ("cms.35", |db| Box::pin(s35(db))),
    ("cms.36", |db| Box::pin(s36(db))),
    ("cms.37", |db| Box::pin(s37(db))),
    ("cms.38", |db| Box::pin(s38(db))),
    ("cms.39", |db| Box::pin(s39(db))),
    ("cms.40", |db| Box::pin(s40(db))),
    ("cms.41", |db| Box::pin(s41(db))),
    ("cms.42", |db| Box::pin(s42(db))),
    ("cms.43", |db| Box::pin(s43(db))),
    ("cms.44", |db| Box::pin(s44(db))),
    ("cms.45", |db| Box::pin(s45(db))),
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
        let row = Page::filter(
            Page::site_id.eq(1i64)
                & Page::path_digest.eq(digest(&p))
                & Page::status.eq("published"),
        )
        .first(db)
        .await
        .unwrap();
        out.push(match row {
            Some(p) => page_json(*p.id.get(), &p.path, &p.title),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

async fn breadcrumb(db: &Db, id: i64) -> Vec<Value> {
    let lineage = Query::<PageLineage>::recursive_cte(
        Page::filter(Page::id.eq(Id::<Page>::new(id))).select((
            Page::id,
            Page::parent_id,
            Page::path,
            Page::title,
            Page::depth,
        )),
        |line| {
            line.join_on::<Page, _, _>(PageLineage::parent_id.eq(Page::id))
                .select((
                    Page::id,
                    Page::parent_id,
                    Page::path,
                    Page::title,
                    Page::depth,
                ))
        },
    );
    lineage
        .order_by((PageLineage::depth, PageLineage::id))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| page_json(*p.id.get(), &p.path, &p.title))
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
    let page = Page::find(Id::<Page>::new(2), db).await.unwrap();
    let rows = Page::filter(
        Page::site_id.eq(page.site_id) & Page::path.starts_with(format!("{}/", page.path)),
    )
    .order_by((Page::path, Page::id))
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|p| json!({"path": p.path, "depth": p.depth, "status": p.status}))
            .collect(),
    )
}

/// cms.04 navigation_tree: three queries, preloaded level by level.
async fn s04(db: &Db) -> Value {
    let nav = |p: &Page| parse_json(&p.metadata).get("nav") != Some(&Value::Bool(false));
    let live = || Page::site_id.eq(1i64) & Page::status.eq("published");
    let mut levels: Vec<Vec<Page>> = Vec::new();
    let roots = Page::filter(live() & Page::parent_id.is_null())
        .order_by((Page::position, Page::id))
        .all(db)
        .await
        .unwrap();
    levels.push(roots.into_iter().filter(nav).collect());
    for _ in 1..3 {
        let ids: Vec<Id<Page>> = levels.last().unwrap().iter().map(|p| p.id).collect();
        if ids.is_empty() {
            levels.push(Vec::new());
            continue;
        }
        let rows = Page::filter(live() & Page::parent_id.in_list(ids))
            .order_by((Page::position, Page::id))
            .all(db)
            .await
            .unwrap();
        levels.push(rows.into_iter().filter(nav).collect());
    }
    fn build(levels: &[Vec<Page>], depth: usize, parent: Option<Id<Page>>) -> Vec<Value> {
        levels[depth]
            .iter()
            .filter(|p| p.parent_id == parent)
            .map(|p| {
                let children = if depth + 1 < levels.len() {
                    build(levels, depth + 1, Some(p.id))
                } else {
                    Vec::new()
                };
                json!({"title": p.title, "path": p.path, "children": children})
            })
            .collect()
    }
    Value::Array(build(&levels, 0, None))
}

/// cms.05 post_index_with_tags.
async fn s05(db: &Db) -> Value {
    let live = || Post::site_id.eq(1i64) & Post::status.eq("published");
    let total = Post::filter(live()).count(db).await.unwrap();
    let posts = Post::filter(live())
        .order_by((Post::published_at.desc(), Post::id.desc()))
        .limit(10)
        .offset(0)
        .all(db)
        .await
        .unwrap();
    let authors = Author::filter(
        Author::id.in_list(
            posts
                .iter()
                .filter_map(|p| p.author_id)
                .map(Id::<Author>::new),
        ),
    )
    .all(db)
    .await
    .unwrap();
    let names: BTreeMap<i64, String> = authors
        .into_iter()
        .map(|a| (*a.id.get(), a.display_name))
        .collect();
    let links = Tagging::filter(
        Tagging::taggable_type.eq("Post")
            & Tagging::context.eq("tags")
            & Tagging::taggable_id.in_list(posts.iter().map(|p| *p.id.get())),
    )
    .all(db)
    .await
    .unwrap();
    let tag_rows = Tag::filter(Tag::id.in_list(links.iter().map(|l| Id::<Tag>::new(l.tag_id))))
        .order_by((Tag::slug, Tag::id))
        .all(db)
        .await
        .unwrap();
    let mut tags: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for t in &tag_rows {
        for l in links.iter().filter(|l| l.tag_id == *t.id.get()) {
            tags.entry(l.taggable_id).or_default().push(t.slug.clone());
        }
    }
    let items: Vec<Value> = posts
        .into_iter()
        .map(|p| {
            json!({
                "slug": p.slug, "title": p.title,
                "author": p.author_id.and_then(|a| names.get(&a).cloned()),
                "published_at": fmt_opt(p.published_at),
                "tags": tags.get(p.id.get()).cloned().unwrap_or_default(),
            })
        })
        .collect();
    json!({"total": total, "items": items})
}

/// cms.06 comment_thread.
async fn s06(db: &Db) -> Value {
    let rows = Comment::filter(
        Comment::commentable_type.eq("Post")
            & Comment::commentable_id.eq(1i64)
            & Comment::status.eq(1i16),
    )
    .order_by((Comment::created_at, Comment::id))
    .all(db)
    .await
    .unwrap();
    fn build(rows: &[Comment], parent: Option<i64>) -> Vec<Value> {
        rows.iter()
            .filter(|c| c.parent_id == parent)
            .map(|c| {
                let id = *c.id.get();
                json!({"id": id, "author_name": c.author_name, "replies": build(rows, Some(id))})
            })
            .collect()
    }
    Value::Array(build(&rows, None))
}

async fn tagged_ids<M: 'static>(db: &Db, tag: i64, ty: &str) -> Vec<Id<M>> {
    Tagging::filter(Tagging::tag_id.eq(tag) & Tagging::taggable_type.eq(ty))
        .select(Tagging::taggable_id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::new)
        .collect()
}

/// cms.07 tagged_items: one query per taggable type.
async fn s07(db: &Db) -> Value {
    let tag = Tag::filter(Tag::site_id.eq(1i64) & Tag::slug.eq("rust"))
        .one(db)
        .await
        .unwrap();
    let tag_id = *tag.id.get();
    let mut out = BTreeMap::new();
    out.insert(
        "posts",
        Post::filter(Post::id.in_list(tagged_ids(db, tag_id, "Post").await))
            .order_by(Post::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.slug)
            .collect::<Vec<_>>(),
    );
    out.insert(
        "pages",
        Page::filter(Page::id.in_list(tagged_ids(db, tag_id, "Page").await))
            .order_by(Page::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.path)
            .collect(),
    );
    out.insert(
        "attachments",
        Attachment::filter(Attachment::id.in_list(tagged_ids(db, tag_id, "Attachment").await))
            .order_by(Attachment::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|a| a.filename)
            .collect(),
    );
    json!(out)
}

/// cms.08 tag_cloud.
async fn s08(db: &Db) -> Value {
    let rows = Tag::filter(Tag::site_id.eq(1i64) & Tag::taggings_count.gt(0))
        .order_by((Tag::taggings_count.desc(), Tag::slug, Tag::id))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|t| json!({"slug": t.slug, "count": t.taggings_count}))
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
    let rows = PageVersion::filter(PageVersion::page_id.eq(12i64))
        .order_by(PageVersion::version_number)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|v| json!({"version_number": v.version_number, "title": v.title, "body": text_digest(&v.body)}))
            .collect(),
    )
}

/// cms.13 moderation_queue.
async fn s13(db: &Db) -> Value {
    // GAPS-PP: cms.13 — a polymorphic belongs_to join (type column picks the table) has no typed form;
    // each side is read typed and the join is made here.
    let comments = Comment::filter(Comment::status.eq(0i16))
        .order_by((Comment::created_at, Comment::id))
        .all(db)
        .await
        .unwrap();
    let ids = |ty: &'static str| -> Vec<i64> {
        comments
            .iter()
            .filter(|c| c.commentable_type == ty)
            .map(|c| c.commentable_id)
            .collect()
    };
    let posts: BTreeMap<i64, String> = Post::filter(
        Post::site_id.eq(1i64) & Post::id.in_list(ids("Post").into_iter().map(Id::<Post>::new)),
    )
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|p| (*p.id.get(), p.title))
    .collect();
    let pages: BTreeMap<i64, String> = Page::filter(
        Page::site_id.eq(1i64) & Page::id.in_list(ids("Page").into_iter().map(Id::<Page>::new)),
    )
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|p| (*p.id.get(), p.title))
    .collect();
    Value::Array(
        comments
            .iter()
            .filter_map(|c| {
                let title = match c.commentable_type.as_str() {
                    "Post" => posts.get(&c.commentable_id),
                    _ => pages.get(&c.commentable_id),
                }?;
                Some(json!({"id": *c.id.get(), "on": c.commentable_type, "title": title, "author_name": c.author_name}))
            })
            .take(20)
            .collect(),
    )
}

/// cms.14 attachment_search_like.
async fn s14(db: &Db) -> Value {
    let rows =
        Attachment::filter(Attachment::site_id.eq(1i64) & Attachment::filename.contains("100%_"))
            .order_by(Attachment::id)
            .all(db)
            .await
            .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|a| Value::String(a.filename))
            .collect(),
    )
}

/// cms.15 attachment_blobs.
async fn s15(db: &Db) -> Value {
    let rows = Attachment::filter(Attachment::id.in_list([1i64, 2, 3, 4, 5].map(Id::new)))
        .order_by(Attachment::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|a| json!({"id": *a.id.get(), "thumbnail": a.thumbnail.map(|b| hex(&b))}))
            .collect(),
    )
}

/// cms.16 orphan_attachment_bytes.
async fn s16(db: &Db) -> Value {
    let orphans = || Attachment::filter(Attachment::attachable_type.is_null());
    let by_site = orphans()
        .order_by(Attachment::site_id)
        .group_by(Attachment::site_id)
        .select((Attachment::site_id, count(), sum(Attachment::byte_size)))
        .all(db)
        .await
        .unwrap();
    let total = orphans()
        .sum(Attachment::byte_size, db)
        .await
        .unwrap()
        .unwrap_or(0);
    json!({
        "by_site": by_site.into_iter().map(|(s, c, b)| json!({"site_id": s, "count": c, "bytes": b.unwrap_or(0)})).collect::<Vec<_>>(),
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
            let hit = Redirect::filter(
                Redirect::site_id.eq(1i64) & Redirect::from_path_digest.eq(digest(&path)),
            )
            .first(db)
            .await
            .unwrap();
            let Some(hit) = hit else {
                if codes.is_empty() {
                    result = Some(json!({"error": "not_found"}));
                }
                break;
            };
            codes.push(i64::from(hit.status_code));
            path = nfc(&hit.to_path);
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
    let ranked = Query::<RankedPost>::cte(
        Post::filter(
            Post::site_id.eq(1i64) & Post::status.eq("published") & Post::author_id.is_not_null(),
        )
        .select((
            Post::id,
            Post::author_id,
            Post::slug,
            Post::view_count,
            row_number().over(
                Window::new()
                    .partition_by(Post::author_id)
                    .order_by((Post::view_count.desc(), Post::id)),
            ),
        )),
    );
    let rows = ranked
        .filter(RankedPost::rn.le(2i64))
        .order_by((RankedPost::author_id, RankedPost::rn))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"author_id": r.author_id.unwrap_or_default(), "slug": r.slug, "view_count": r.view_count, "rank": r.rn}))
            .collect(),
    )
}

/// cms.19 due_for_publishing.
async fn s19(db: &Db) -> Value {
    let pages = Page::filter(Page::status.eq("scheduled") & Page::publish_at.le(now()))
        .order_by((Page::publish_at, Page::id))
        .all(db)
        .await
        .unwrap();
    let posts = Post::filter(Post::status.eq("scheduled") & Post::publish_at.le(now()))
        .order_by((Post::publish_at, Post::id))
        .all(db)
        .await
        .unwrap();
    json!({
        "pages": pages.iter().map(|p| *p.id.get()).collect::<Vec<_>>(),
        "posts": posts.iter().map(|p| *p.id.get()).collect::<Vec<_>>(),
    })
}

/// cms.20 page_children_counts.
async fn s20(db: &Db) -> Value {
    let children = count_of(Child::col(Page::id));
    let rows = Page::filter(Page::site_id.eq(1i64))
        .left_join_as::<Child, _, _>(Child::col(Page::parent_id).eq(Page::id))
        .order_by((children.clone().desc(), Page::path, Page::id))
        .group_by((Page::id, Page::path))
        .having(children.clone().gt(0i64))
        .select((Page::path, children))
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
    tx: &(impl Executor + Primary),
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

/// cms.32 schedule_local_time: Berlin local times to UTC (ambiguous: earlier; gap: shifted forward).
async fn s32(db: &Db) -> Value {
    use chrono::{Duration, LocalResult, NaiveDateTime, Utc};
    let tz = chrono_tz::Europe::Berlin;
    let mut out = Vec::new();
    for local in [
        "2024-10-27T02:30:00",
        "2025-03-30T02:30:00",
        "2024-12-24T18:00:00",
    ] {
        let naive = NaiveDateTime::parse_from_str(local, "%Y-%m-%dT%H:%M:%S").unwrap();
        let utc = match tz.from_local_datetime(&naive) {
            LocalResult::Single(t) => t,
            LocalResult::Ambiguous(first, _) => first,
            LocalResult::None => tz
                .from_local_datetime(&(naive + Duration::hours(1)))
                .unwrap(),
        }
        .with_timezone(&Utc);
        let r = execute(
            "UPDATE posts SET status = 'scheduled', publish_at = ?, updated_at = ? WHERE id = 3",
        )
        .bind(utc)
        .bind(now())
        .run(db)
        .await;
        if let Err(e) = r {
            return err(&e);
        }
        let (p,) = query::<(Timestamp,)>("SELECT publish_at FROM posts WHERE id = 3")
            .one(db)
            .await
            .unwrap();
        out.push(Value::String(fmt(p)));
    }
    Value::Array(out)
}

/// cms.33 approve_comment.
async fn s33(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            execute("UPDATE comments SET status = 1, updated_at = ? WHERE id = 5")
                .bind(now())
                .run(tx)
                .await?;
            execute("UPDATE posts SET comments_count = comments_count + 1 WHERE id = (SELECT commentable_id FROM comments WHERE id = 5 AND commentable_type = 'Post')")
                .run(tx)
                .await?;
            let (status, count) = query::<(i64, i64)>(
                "SELECT c.status, p.comments_count FROM comments c JOIN posts p ON p.id = c.commentable_id WHERE c.id = 5",
            )
            .one(tx)
            .await?;
            Ok(json!({"status": status, "comments_count": count}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.34 mark_spam_bulk.
async fn s34(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let per_post = query::<(i64, i64)>(
                "SELECT commentable_id, COUNT(*) FROM comments
                 WHERE ip_address = '203.0.113.7' AND status = 1 AND commentable_type = 'Post'
                 GROUP BY commentable_id ORDER BY commentable_id",
            )
            .all(tx)
            .await?;
            let updated = execute(
                "UPDATE comments SET status = 2, updated_at = ? WHERE ip_address = '203.0.113.7' AND status IN (0, 1)",
            )
            .bind(now())
            .run(tx)
            .await?;
            for (post, n) in &per_post {
                execute("UPDATE posts SET comments_count = comments_count - ? WHERE id = ?")
                    .bind(*n)
                    .bind(*post)
                    .run(tx)
                    .await?;
            }
            Ok(json!({"updated": updated, "posts_touched": per_post.len()}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.35 delete_comment_thread.
async fn s35(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let (post,) = query::<(i64,)>("SELECT commentable_id FROM comments WHERE id = 1").one(tx).await?;
            let (n,) = query::<(i64,)>(
                "WITH RECURSIVE t(id) AS (SELECT id FROM comments WHERE id = 1
                   UNION ALL SELECT c.id FROM comments c JOIN t ON c.parent_id = t.id)
                 SELECT COUNT(*) FROM t",
            )
            .one(tx)
            .await?;
            execute("DELETE FROM comments WHERE id = 1").run(tx).await?;
            execute("UPDATE posts SET comments_count = (SELECT COUNT(*) FROM comments WHERE commentable_type = 'Post' AND commentable_id = ? AND status = 1) WHERE id = ?")
                .bind(post)
                .bind(post)
                .run(tx)
                .await?;
            let (cc,) = query::<(i64,)>("SELECT comments_count FROM posts WHERE id = ?").bind(post).one(tx).await?;
            Ok(json!({"deleted": n, "comments_count": cc}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// Tag slug per SPEC 2.11: NFC, Unicode lowercase, trim, whitespace runs to `-`.
fn tag_slug(name: &str) -> String {
    nfc(&nfc(name).to_lowercase())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

/// Attach tag `tag` to a taggable unless present (taggings_count + 1).
async fn attach_tag(tx: &(impl Executor + Primary), tag: i64, ty: &str, id: i64) -> Result<(), E> {
    let have = query::<(i64,)>(
        "SELECT id FROM taggings WHERE tag_id = ? AND taggable_type = ? AND taggable_id = ? AND context = 'tags'",
    )
    .bind(tag)
    .bind(ty.to_string())
    .bind(id)
    .first(tx)
    .await?;
    if have.is_none() {
        execute("INSERT INTO taggings (tag_id, taggable_type, taggable_id, context, created_at) VALUES (?,?,?,'tags',?)")
            .bind(tag)
            .bind(ty.to_string())
            .bind(id)
            .bind(now())
            .run(tx)
            .await?;
        execute("UPDATE tags SET taggings_count = taggings_count + 1 WHERE id = ?")
            .bind(tag)
            .run(tx)
            .await?;
    }
    Ok(())
}

/// cms.36 tag_find_or_create.
async fn s36(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let mut out = Vec::new();
            for name in ["Rust", "STRASSE", "Straße", "  New   Tag ", "🦀", "İstanbul"] {
                let slug = tag_slug(name);
                let found = query::<(i64,)>("SELECT id FROM tags WHERE site_id = 1 AND slug = ?")
                    .bind(slug.clone())
                    .first(tx)
                    .await?;
                let (id, created) = match found {
                    Some((id,)) => (id, false),
                    None => {
                        let (id,) = query::<(i64,)>(
                            "INSERT INTO tags (site_id, name, slug, taggings_count, created_at, updated_at)
                             VALUES (1,?,?,0,?,?) RETURNING id",
                        )
                        .bind(nfc(name))
                        .bind(slug.clone())
                        .bind(now())
                        .bind(now())
                        .one(tx)
                        .await?;
                        (id, true)
                    }
                };
                attach_tag(tx, id, "Post", 3).await?;
                out.push(json!({"slug": slug, "created": created}));
            }
            Ok(Value::Array(out))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.38 upload_attachments.
async fn s38(db: &Db) -> Value {
    let empty_sum = sha_hex(b"");
    let uploads: [(&str, &str, Option<Vec<u8>>, i64); 3] = [
        (
            "a.png",
            "image/png",
            Some(crate::r#gen::PNG_1X1.to_vec()),
            1,
        ),
        ("empty.txt", "text/plain", Some(vec![]), 0),
        ("none.txt", "text/plain", None, 0),
    ];
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let mut out = Vec::new();
            for (name, ct, thumb, size) in uploads.iter() {
                let q = query::<(i64,)>(
                    "INSERT INTO attachments (site_id, attachable_type, attachable_id, filename, content_type, byte_size,
                                              checksum, thumbnail, alt_text, created_at, updated_at)
                     VALUES (1,'Post',2,?,?,?,?,?,NULL,?,?) RETURNING id",
                )
                .bind(name.to_string())
                .bind(ct.to_string())
                .bind(*size)
                .bind(empty_sum.clone());
                let q = match thumb {
                    Some(b) => q.bind(b.clone()),
                    None => q.bind_null::<Vec<u8>>(),
                };
                let (id,) = q.bind(now()).bind(now()).one(tx).await?;
                let (t,) = query::<(Option<Vec<u8>>,)>("SELECT thumbnail FROM attachments WHERE id = ?")
                    .bind(id)
                    .one(tx)
                    .await?;
                out.push(json!({"id": id, "thumbnail": t.map(|b| hex(&b))}));
            }
            Ok(Value::Array(out))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.39 update_json_metadata.
async fn s39(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let (text,) = query::<(String,)>("SELECT metadata FROM pages WHERE id = 1")
                .one(tx)
                .await?;
            let mut doc: Value = serde_json::from_str(&text).unwrap();
            {
                let obj = doc.as_object_mut().unwrap();
                obj.entry("seo").or_insert_with(|| json!({}));
                obj.get_mut("seo")
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .insert("description".into(), json!("Café & more"));
                obj.insert("big".into(), json!(9007199254740993i64));
                obj.remove("nav");
            }
            execute("UPDATE pages SET metadata = ?, updated_at = ? WHERE id = 1")
                .bind(serde_json::to_string(&doc).unwrap())
                .bind(now())
                .run(tx)
                .await?;
            let (back,) = query::<(String,)>("SELECT metadata FROM pages WHERE id = 1")
                .one(tx)
                .await?;
            Ok(json!({"metadata": parse_json(&back)}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.40 savepoint_import_pages.
async fn s40(db: &Db) -> Value {
    let long = "x".repeat(300);
    let items: [(&str, String); 5] = [
        ("intro", "Intro".into()),
        ("setup", "Setup".into()),
        ("intro", "Intro again".into()),
        ("x", long),
        ("faq", "FAQ".into()),
    ];
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let mut created = Vec::new();
            let mut errors = Vec::new();
            tx.transaction(async |outer| {
                for (i, (slug, title)) in items.iter().enumerate() {
                    let res = outer
                        .transaction(async |sp| {
                            if title.chars().count() > 255 {
                                return Err(E::App("validation"));
                            }
                            create_page(sp, 2, Some(11), slug, title, "imported\n", 4).await
                        })
                        .await;
                    match res {
                        Ok(_) => created.push(json!(slug)),
                        Err(e) => errors.push(json!({"index": i, "error": eval(e)["error"]})),
                    }
                }
                Ok::<_, E>(())
            })
            .await?;
            Ok(json!({"created": created, "errors": errors}))
        })
        .await;
    r.unwrap_or_else(eval)
}

async fn sp_tag(e: &(impl Executor + Primary), k: i64) -> Result<(), E> {
    let name = format!("sp-{k}");
    execute("INSERT INTO tags (site_id, name, slug, taggings_count, created_at, updated_at) VALUES (1,?,?,0,?,?)")
        .bind(name.clone())
        .bind(name)
        .bind(now())
        .bind(now())
        .run(e)
        .await?;
    Ok(())
}

/// cms.41 deep_savepoints.
async fn s41(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let s1 = tx.begin_savepoint().await?;
            sp_tag(&s1, 1).await?;
            let s2 = s1.begin_savepoint().await?;
            sp_tag(&s2, 2).await?;
            let s3 = s2.begin_savepoint().await?;
            sp_tag(&s3, 3).await?;
            let s4 = s3.begin_savepoint().await?;
            sp_tag(&s4, 4).await?;
            let s5 = s4.begin_savepoint().await?;
            sp_tag(&s5, 5).await?;
            s5.rollback().await?;
            s4.release().await?;
            s3.rollback().await?;
            s2.release().await?;
            s1.release().await?;
            let tags = query::<(String,)>(
                "SELECT slug FROM tags WHERE slug LIKE 'sp-%' ESCAPE '\\' ORDER BY slug",
            )
            .all(tx)
            .await?;
            Ok(json!({"tags": tags.into_iter().map(|t| t.0).collect::<Vec<_>>()}))
        })
        .await;
    r.unwrap_or_else(eval)
}

/// cms.44 purge_old_versions.
async fn s44(db: &Db) -> Value {
    let mut lo = 0i64;
    let mut batches = 0u64;
    let mut deleted = 0u64;
    loop {
        let ids = query::<(i64,)>("SELECT id FROM pages WHERE id > ? ORDER BY id LIMIT 500")
            .bind(lo)
            .all(db)
            .await
            .unwrap();
        let Some(hi) = ids.last().map(|r| r.0) else {
            break;
        };
        let r: Result<u64, E> = db
            .transaction(async |tx| {
                Ok(execute(
                    "DELETE FROM page_versions WHERE page_id > ? AND page_id <= ?
                       AND version_number <= (SELECT MAX(v.version_number) FROM page_versions v WHERE v.page_id = page_versions.page_id) - 2
                       AND id NOT IN (SELECT current_version_id FROM pages WHERE current_version_id IS NOT NULL)",
                )
                .bind(lo)
                .bind(hi)
                .run(tx)
                .await?)
            })
            .await;
        match r {
            Ok(n) => deleted += n,
            Err(e) => return eval(e),
        }
        batches += 1;
        lo = hi;
    }
    json!({"batches": batches, "deleted": deleted})
}

/// cms.45 export_posts_stream.
async fn s45(db: &Db) -> Value {
    let mut last = 0i64;
    let mut rows = 0u64;
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let batch = query::<(i64, String, String)>(
            "SELECT id, slug, body FROM posts WHERE id > ? ORDER BY id LIMIT 500",
        )
        .bind(last)
        .all(db)
        .await
        .unwrap();
        let Some(l) = batch.last().map(|r| r.0) else {
            break;
        };
        for (id, slug, body) in &batch {
            buf.extend_from_slice(
                format!("{id}\t{slug}\t{}\n", sha_hex(body.as_bytes())).as_bytes(),
            );
            rows += 1;
        }
        last = l;
    }
    json!({"rows": rows, "sha256": sha_hex(&buf)})
}

// ---------------------------------------------------------------- concurrency (CONVENTIONS section 9)

/// D903: SQLite has no `BEGIN IMMEDIATE` in `TxOptions`, so a deferred transaction that reads
/// then writes loses its snapshot (`SQLITE_BUSY_SNAPSHOT`, a `lock_timeout` label here) while
/// another writer commits. The unit is re-run from its start; `lock_timeout` counts as `busy`.
const RETRIES: u32 = 200;

fn retryable(e: &E) -> bool {
    matches!(e, E::Db(e) if matches!(e.label(), "deadlock" | "serialization_failure" | "busy" | "lock_timeout"))
}

async fn retrying<T>(unit: impl AsyncFn() -> Result<T, E>) -> Result<T, E> {
    let mut attempt = 0u32;
    loop {
        match unit().await {
            Err(e) if retryable(&e) && attempt < RETRIES => {
                attempt += 1;
                tokio::time::sleep(std::time::Duration::from_millis(2 + u64::from(attempt % 7)))
                    .await;
            }
            other => return other,
        }
    }
}

/// Run `n` units together, released by one barrier; each unit takes its own connection.
async fn together<T>(n: usize, unit: impl AsyncFn(usize) -> Result<T, E>) -> Vec<Result<T, E>> {
    let barrier = tokio::sync::Barrier::new(n);
    let unit = &unit;
    let barrier = &barrier;
    futures::future::join_all((0..n).map(|i| async move {
        barrier.wait().await;
        unit(i).await
    }))
    .await
}

/// cms.31 concurrent_publish_due.
async fn s31(db: &Db) -> Value {
    let results = together(8, async |_| retrying(async || publish_due(db).await).await).await;
    let (mut pages, mut posts) = (0usize, 0usize);
    for r in results {
        match r {
            Ok((a, b)) => {
                pages += a.len();
                posts += b.len();
            }
            Err(e) => return eval(e),
        }
    }
    json!({"published_pages": pages, "published_posts": posts})
}

/// cms.37 concurrent_tag_create.
async fn s37(db: &Db) -> Value {
    let targets: [(&str, i64); 8] = [
        ("Post", 1),
        ("Post", 2),
        ("Post", 3),
        ("Post", 4),
        ("Post", 5),
        ("Post", 6),
        ("Post", 8),
        ("Page", 1),
    ];
    let results = together(8, async |i| {
        let (ty, id) = targets[i];
        retrying(async || {
            db.transaction(async |tx| {
                let find = async || -> Result<Option<(i64,)>, E> {
                    Ok(query::<(i64,)>("SELECT id FROM tags WHERE site_id = 1 AND slug = 'concurrency'").first(tx).await?)
                };
                let tag = match find().await? {
                    Some((t,)) => t,
                    None => {
                        let ins: Result<(i64,), E> = tx
                            .transaction(async |sp| {
                                Ok(query::<(i64,)>(
                                    "INSERT INTO tags (site_id, name, slug, taggings_count, created_at, updated_at)
                                     VALUES (1,'Concurrency','concurrency',0,?,?) RETURNING id",
                                )
                                .bind(now())
                                .bind(now())
                                .one(sp)
                                .await?)
                            })
                            .await;
                        match ins {
                            Ok((t,)) => t,
                            Err(E::Db(e)) if e.label() == "unique_violation" => find().await?.ok_or(E::App("conflict"))?.0,
                            Err(e) => return Err(e),
                        }
                    }
                };
                attach_tag(tx, tag, ty, id).await?;
                Ok::<_, E>(())
            })
            .await
        })
        .await
    })
    .await;
    for r in results {
        if let Err(e) = r {
            return eval(e);
        }
    }
    let (tags,) =
        query::<(i64,)>("SELECT COUNT(*) FROM tags WHERE site_id = 1 AND slug = 'concurrency'")
            .one(db)
            .await
            .unwrap();
    let (taggings,) = query::<(i64,)>(
        "SELECT COUNT(*) FROM taggings WHERE tag_id IN (SELECT id FROM tags WHERE site_id = 1 AND slug = 'concurrency')",
    )
    .one(db)
    .await
    .unwrap();
    let (count,) = query::<(i64,)>(
        "SELECT taggings_count FROM tags WHERE site_id = 1 AND slug = 'concurrency'",
    )
    .one(db)
    .await
    .unwrap();
    json!({"tags_with_slug": tags, "taggings": taggings, "taggings_count": count})
}

/// cms.42 concurrent_redirect_hits.
async fn s42(db: &Db) -> Value {
    let results = together(32, async |_| {
        for _ in 0..10 {
            retrying(async || {
                Ok(
                    execute("UPDATE redirects SET hits = hits + 1, last_hit_at = ? WHERE id = 7")
                        .bind(now())
                        .run(db)
                        .await?,
                )
            })
            .await?;
        }
        Ok::<_, E>(())
    })
    .await;
    for r in results {
        if let Err(e) = r {
            return eval(e);
        }
    }
    let (hits,) = query::<(i64,)>("SELECT hits FROM redirects WHERE id = 7")
        .one(db)
        .await
        .unwrap();
    json!({"hits": hits})
}
