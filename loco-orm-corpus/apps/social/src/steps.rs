//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::lower;
use serde_json::{json, Value};

use crate::schema::User;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("01", |db| Box::pin(s01(db))),
    ("02", |db| Box::pin(s02(db))),
    ("03", |db| Box::pin(s03(db))),
    ("04", |db| Box::pin(s04(db))),
    ("05", |db| Box::pin(s05(db))),
    ("06", |db| Box::pin(s06(db))),
    ("07", |db| Box::pin(s07(db))),
    ("08", |db| Box::pin(s08(db))),
    ("09", |db| Box::pin(s09(db))),
    ("10", |db| Box::pin(s10(db))),
    ("11", |db| Box::pin(s11(db))),
    ("12", |db| Box::pin(s12(db))),
    ("13", |db| Box::pin(s13(db))),
    ("14", |db| Box::pin(s14(db))),
    ("15", |db| Box::pin(s15(db))),
    ("16", |db| Box::pin(s16(db))),
    ("17", |db| Box::pin(s17(db))),
    ("18", |db| Box::pin(s18(db))),
    ("19", |db| Box::pin(s19(db))),
    ("20", |db| Box::pin(s20(db))),
    ("21", |db| Box::pin(s21(db))),
];

/// NOW (SPEC section 1) in the stored text form.
const NOW: &str = "2025-07-01 00:00:00.000000";
const ISO: &str = "replace(p.created_at, ' ', 'T') || 'Z'";

/// Visibility rule V (SPEC 2.12) for post alias `p` and a viewer id.
fn vis(p: &str, v: i64) -> String {
    format!(
        "({p}.deleted_at IS NULL \
         AND NOT EXISTS (SELECT 1 FROM users a WHERE a.id = {p}.author_id AND a.suspended_at IS NOT NULL) \
         AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = {v} AND b.blocked_id = {p}.author_id) \
                         OR (b.blocker_id = {p}.author_id AND b.blocked_id = {v})) \
         AND (({p}.visibility = 0 AND NOT EXISTS (SELECT 1 FROM users a WHERE a.id = {p}.author_id AND a.private = 1)) \
              OR {p}.author_id = {v} \
              OR ({p}.visibility IN (0, 1) AND EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = {v} \
                    AND f.followee_id = {p}.author_id AND f.status = 'accepted')) \
              OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = {p}.id AND m.user_id = {v})))"
    )
}

/// V plus the repost rule: the reposted post must be visible too.
fn vis_full(p: &str, v: i64) -> String {
    format!(
        "({} AND ({p}.repost_of_id IS NULL OR EXISTS (SELECT 1 FROM posts rq WHERE rq.id = {p}.repost_of_id AND {})))",
        vis(p, v),
        vis("rq", v)
    )
}

fn not_muted(p: &str, v: i64) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM mutes mu WHERE mu.user_id = {v} AND mu.muted_user_id = {p}.author_id \
         AND (mu.expires_at IS NULL OR mu.expires_at > '{NOW}'))"
    )
}

type PostRow = (i64, String, Option<String>, String);

fn post_json(r: PostRow) -> Value {
    json!({"id": r.0, "author": r.1, "body": r.2, "created_at": r.3})
}

async fn post_by_id(db: &Db, id: i64) -> Value {
    let sql = format!(
        "SELECT p.id, u.username, p.body, {ISO} FROM posts p JOIN users u ON u.id = p.author_id WHERE p.id = ?"
    );
    match raw::query::<PostRow>(&sql)
        .bind(id)
        .first(db)
        .await
        .unwrap()
    {
        Some(r) => post_json(r),
        None => Value::Null,
    }
}

async fn opt_post(db: &Db, id: Option<i64>) -> Value {
    match id {
        Some(i) => post_by_id(db, i).await,
        None => Value::Null,
    }
}

type ItemRow = (
    i64,
    String,
    Option<String>,
    String,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
);

/// One home-timeline page (SPEC 02): filters folded into SQL, keyset cursor `(created_at, post_id)`
/// in stored text form. Returns the items and the next cursor when more rows exist.
async fn home_page(
    db: &Db,
    v: i64,
    limit: i64,
    cursor: Option<(String, i64)>,
) -> (Vec<Value>, Vec<i64>, Option<(String, i64)>) {
    let cur = if cursor.is_some() {
        " AND (t.created_at < ? OR (t.created_at = ? AND t.post_id < ?))"
    } else {
        ""
    };
    let sql = format!(
        "SELECT p.id, u.username, p.body, {ISO}, p.repost_of_id, p.quote_of_id, p.likes_count, \
                (EXISTS (SELECT 1 FROM likes l WHERE l.user_id = {v} AND l.post_id = p.id)) \
                + 2 * (EXISTS (SELECT 1 FROM posts rp WHERE rp.author_id = {v} AND rp.repost_of_id = p.id AND rp.deleted_at IS NULL)) \
         FROM timeline_entries t JOIN posts p ON p.id = t.post_id JOIN users u ON u.id = p.author_id \
         WHERE t.user_id = {v} AND {} AND {}{cur} \
         ORDER BY t.created_at DESC, t.post_id DESC LIMIT {}",
        not_muted("p", v),
        vis_full("p", v),
        limit + 1
    );
    let mut q = raw::query::<ItemRow>(&sql);
    if let Some((c, id)) = &cursor {
        q = q.bind(c.clone()).bind(c.clone()).bind(*id);
    }
    let mut rows = q.all(db).await.unwrap();
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let mut items = Vec::new();
    let mut ids = Vec::new();
    for r in &rows {
        ids.push(r.0);
        items.push(json!({
            "post": post_json((r.0, r.1.clone(), r.2.clone(), r.3.clone())),
            "repost_of": opt_post(db, r.4).await,
            "quote_of": opt_post(db, r.5).await,
            "likes_count": r.6,
            "liked_by_viewer": r.7 & 1 == 1,
            "reposted_by_viewer": r.7 & 2 == 2,
        }));
    }
    let next = if more {
        rows.last()
            .map(|r| (r.3.replace('T', " ").trim_end_matches('Z').to_string(), r.0))
    } else {
        None
    };
    (items, ids, next)
}

fn cursor_json(c: &Option<(String, i64)>) -> Value {
    match c {
        None => Value::Null,
        Some((t, id)) => json!({"created_at": format!("{}Z", t.replace(' ', "T")), "post_id": id}),
    }
}

/// 02 home_timeline.
async fn s02(db: &Db) -> Value {
    let (items, _, next) = home_page(db, VIEWER, 20, None).await;
    json!({"items": items, "next_cursor": cursor_json(&next)})
}

/// 03 timeline_keyset_walk.
async fn s03(db: &Db) -> Value {
    let (mut pages, mut total, mut sum) = (0i64, 0i64, 0i64);
    let mut firsts = Vec::new();
    let mut cursor = None;
    loop {
        let (items, ids, next) = home_page(db, VIEWER, 7, cursor).await;
        if items.is_empty() {
            break;
        }
        pages += 1;
        total += ids.len() as i64;
        sum += ids.iter().sum::<i64>();
        firsts.push(ids[0]);
        match next {
            Some(n) => cursor = Some(n),
            None => break,
        }
    }
    json!({"pages": pages, "items": total, "post_id_sum": sum, "first_post_ids": firsts})
}

/// 04 keyset_equals_offset.
async fn s04(db: &Db) -> Value {
    let mut keyset = Vec::new();
    let mut cursor = None;
    loop {
        let (_, ids, next) = home_page(db, VIEWER, 7, cursor).await;
        keyset.extend(ids);
        match next {
            Some(n) => cursor = Some(n),
            None => break,
        }
    }
    let mut offset = Vec::new();
    let mut page = 0i64;
    loop {
        let sql = format!(
            "SELECT p.id FROM timeline_entries t JOIN posts p ON p.id = t.post_id \
             WHERE t.user_id = {VIEWER} AND {} AND {} \
             ORDER BY t.created_at DESC, t.post_id DESC LIMIT 7 OFFSET {}",
            not_muted("p", VIEWER),
            vis_full("p", VIEWER),
            page * 7
        );
        let rows = raw::query::<(i64,)>(&sql).all(db).await.unwrap();
        if rows.is_empty() {
            break;
        }
        offset.extend(rows.into_iter().map(|r| r.0));
        page += 1;
    }
    json!({"equal": keyset == offset, "items": keyset.len()})
}

/// 05 timeline_fanout_on_read.
async fn s05(db: &Db) -> Value {
    let v = 2;
    let sql = format!(
        "SELECT p.id, u.username, p.body, {ISO} FROM posts p JOIN users u ON u.id = p.author_id \
         WHERE (p.author_id = {v} OR EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = {v} \
                AND f.followee_id = p.author_id AND f.status = 'accepted')) \
           AND {} AND {} ORDER BY p.created_at DESC, p.id DESC LIMIT 20",
        not_muted("p", v),
        vis_full("p", v)
    );
    let rows = raw::query::<PostRow>(&sql).all(db).await.unwrap();
    json!({"items": rows.into_iter().map(post_json).collect::<Vec<_>>()})
}

/// 06 followers_page.
async fn s06(db: &Db) -> Value {
    let (total,) = raw::query::<(i64,)>(
        "SELECT COUNT(*) FROM follows WHERE followee_id = 1 AND status = 'accepted'",
    )
    .one(db)
    .await
    .unwrap();
    let rows = raw::query::<(String, i64)>(
        "SELECT u.username, EXISTS (SELECT 1 FROM follows b WHERE b.follower_id = 1 AND b.followee_id = u.id AND b.status = 'accepted') \
         FROM follows f JOIN users u ON u.id = f.follower_id \
         WHERE f.followee_id = 1 AND f.status = 'accepted' \
         ORDER BY f.accepted_at DESC, f.id DESC LIMIT 20",
    )
    .all(db)
    .await
    .unwrap();
    json!({"total": total, "items": rows.into_iter().map(|r| json!({"username": r.0, "followed_back": r.1 == 1})).collect::<Vec<_>>()})
}

/// 07 mutuals.
async fn s07(db: &Db) -> Value {
    let rows = raw::query::<(String,)>(
        "SELECT u.username FROM follows a JOIN follows b ON b.follower_id = a.followee_id AND b.followee_id = a.follower_id \
         JOIN users u ON u.id = a.followee_id \
         WHERE a.follower_id = 1 AND a.status = 'accepted' AND b.status = 'accepted' ORDER BY u.id",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(rows.into_iter().map(|r| json!(r.0)).collect())
}

/// 08 friends_of_friends.
async fn s08(db: &Db) -> Value {
    let rows = raw::query::<(String, i64)>(
        "SELECT u.username, COUNT(*) AS via FROM follows f1 JOIN follows f2 ON f2.follower_id = f1.followee_id AND f2.status = 'accepted' \
         JOIN users u ON u.id = f2.followee_id \
         WHERE f1.follower_id = 1 AND f1.status = 'accepted' AND u.id <> 1 \
           AND NOT EXISTS (SELECT 1 FROM follows x WHERE x.follower_id = 1 AND x.followee_id = u.id) \
           AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = 1 AND b.blocked_id = u.id) OR (b.blocker_id = u.id AND b.blocked_id = 1)) \
         GROUP BY u.id ORDER BY via DESC, u.id LIMIT 10",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"username": r.0, "via": r.1}))
            .collect(),
    )
}

/// Thread tree rows: `(id, reply_to_id, visible, username, body, created_at)`.
type ThreadRow = (i64, Option<i64>, i64, String, Option<String>, String);

async fn thread(db: &Db, root: i64, v: i64) -> Option<(Value, i64, i64)> {
    let sql = format!(
        "SELECT p.id, p.reply_to_id, {} AS vis, u.username, p.body, {ISO} FROM posts p JOIN users u ON u.id = p.author_id \
         WHERE p.id = ? OR p.root_id = ? ORDER BY p.created_at, p.id",
        vis("p", v)
    );
    let rows = raw::query::<ThreadRow>(&sql)
        .bind(root)
        .bind(root)
        .all(db)
        .await
        .unwrap();
    if !rows.iter().any(|r| r.0 == root) {
        return None;
    }
    let ids: std::collections::HashSet<i64> = rows.iter().map(|r| r.0).collect();
    fn build(
        rows: &[ThreadRow],
        ids: &std::collections::HashSet<i64>,
        id: i64,
        depth: i64,
        count: &mut i64,
        maxd: &mut i64,
    ) -> Value {
        let r = rows.iter().find(|r| r.0 == id).unwrap();
        let kids: Vec<Value> = rows
            .iter()
            .filter(|c| c.0 != id && c.1 == Some(id))
            .map(|c| build(rows, ids, c.0, depth + 1, count, maxd))
            .collect();
        if r.2 == 1 {
            *count += 1;
            *maxd = (*maxd).max(depth);
            json!({"id": r.0, "author": r.3, "body": r.4, "created_at": r.5, "children": kids})
        } else {
            json!({"id": r.0, "hidden": true, "children": kids})
        }
    }
    // Replies whose parent is gone (SET NULL) hang off the root.
    let mut rows = rows;
    for r in rows.iter_mut() {
        if r.0 != root && r.1.map_or(true, |p| !ids.contains(&p)) {
            r.1 = Some(root);
        }
    }
    let (mut count, mut maxd) = (0, 0);
    let tree = build(&rows, &ids, root, 0, &mut count, &mut maxd);
    Some((tree, count, maxd))
}

/// 09 thread_view.
async fn s09(db: &Db) -> Value {
    let p1 = match thread(db, 1, 4).await {
        Some((t, _, _)) => json!([t]),
        None => json!({"error": "not_found"}),
    };
    let p100 = match thread(db, 100, 1).await {
        Some((_, c, d)) => json!({"count": c, "max_depth": d}),
        None => json!({"error": "not_found"}),
    };
    json!({"p1": p1, "p100": p100})
}

/// 10 likers_preview.
async fn s10(db: &Db) -> Value {
    let rows = raw::query::<(i64, String)>(
        "SELECT post_id, username FROM (SELECT l.post_id, u.username, \
            ROW_NUMBER() OVER (PARTITION BY l.post_id ORDER BY l.created_at DESC, l.id DESC) AS rn \
            FROM likes l JOIN users u ON u.id = l.user_id WHERE l.post_id IN (1, 2, 6)) WHERE rn <= 3 \
         ORDER BY post_id, rn",
    )
    .all(db)
    .await
    .unwrap();
    let mut m = serde_json::Map::new();
    for id in [1, 2, 6] {
        m.insert(
            id.to_string(),
            json!(rows
                .iter()
                .filter(|r| r.0 == id)
                .map(|r| r.1.clone())
                .collect::<Vec<_>>()),
        );
    }
    Value::Object(m)
}

/// 11 hashtag_feed.
async fn s11(db: &Db) -> Value {
    let name = "#RUST".trim_start_matches('#').to_ascii_lowercase();
    let sql = format!(
        "SELECT p.id, u.username, p.body, {ISO} FROM posts p JOIN users u ON u.id = p.author_id \
         JOIN post_hashtags ph ON ph.post_id = p.id JOIN hashtags h ON h.id = ph.hashtag_id \
         WHERE h.name = ? AND {} ORDER BY p.created_at DESC, p.id DESC LIMIT 20",
        vis_full("p", 7)
    );
    let rows = raw::query::<PostRow>(&sql)
        .bind(name)
        .all(db)
        .await
        .unwrap();
    Value::Array(rows.into_iter().map(post_json).collect())
}

/// 12 trending_hashtags.
async fn s12(db: &Db) -> Value {
    let rows = raw::query::<(String, i64)>(
        "SELECT h.name, COUNT(*) AS n FROM post_hashtags ph JOIN hashtags h ON h.id = ph.hashtag_id \
         JOIN posts p ON p.id = ph.post_id \
         WHERE p.deleted_at IS NULL AND p.created_at >= '2025-06-30 00:00:00.000000' AND p.created_at < '2025-07-01 00:00:00.000000' \
         GROUP BY h.id ORDER BY n DESC, h.name LIMIT 10",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"name": r.0, "posts": r.1}))
            .collect(),
    )
}

/// 13 unread_counts.
async fn s13(db: &Db) -> Value {
    let rows = raw::query::<(i64, i64)>(
        "SELECT recipient_id, COUNT(*) FROM notifications WHERE read_at IS NULL AND recipient_id IN (1, 2, 3) GROUP BY recipient_id",
    )
    .all(db)
    .await
    .unwrap();
    let mut m = serde_json::Map::new();
    for id in [1i64, 2, 3] {
        let n = rows.iter().find(|r| r.0 == id).map_or(0, |r| r.1);
        m.insert(id.to_string(), json!(n));
    }
    Value::Object(m)
}

/// 14 notifications_page.
async fn s14(db: &Db) -> Value {
    let sql = format!(
        "SELECT n.kind, u.username, n.post_id, n.read_at IS NOT NULL FROM notifications n JOIN users u ON u.id = n.actor_id \
         WHERE n.recipient_id = 1 AND NOT EXISTS (SELECT 1 FROM mutes mu WHERE mu.user_id = 1 AND mu.muted_user_id = n.actor_id \
               AND (mu.expires_at IS NULL OR mu.expires_at > '{NOW}')) \
         ORDER BY n.created_at DESC, n.id DESC LIMIT 20"
    );
    let rows = raw::query::<(String, String, Option<i64>, i64)>(&sql)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"kind": r.0, "actor": r.1, "post_id": r.2, "read": r.3 == 1}))
            .collect(),
    )
}

/// 15 blocked_visibility.
async fn s15(db: &Db) -> Value {
    let mut m = serde_json::Map::new();
    for id in [1i64, 6, 10, 4, 8, 7, 9] {
        let sql = format!("SELECT {} FROM posts p WHERE p.id = ?", vis_full("p", 2));
        let r = raw::query::<(i64,)>(&sql).bind(id).first(db).await.unwrap();
        m.insert(id.to_string(), json!(r.map_or(false, |r| r.0 == 1)));
    }
    Value::Object(m)
}

/// 16 username_prefix_search.
async fn s16(db: &Db) -> Value {
    let mut m = Vec::new();
    for prefix in ["bob_", "BOB", "a_", "zz"] {
        let esc = format!(
            "{}%",
            prefix
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let rows = raw::query::<(String,)>(
            "SELECT username FROM users WHERE lower(username) LIKE lower(?) ESCAPE '\\' AND suspended_at IS NULL \
             ORDER BY lower(username), id",
        )
        .bind(esc)
        .all(db)
        .await
        .unwrap();
        m.push(json!(rows.into_iter().map(|r| r.0).collect::<Vec<_>>()));
    }
    Value::Array(m)
}

/// 17 posting_activity.
async fn s17(db: &Db) -> Value {
    let rows = raw::query::<(String, i64, Option<i64>, i64)>(
        "SELECT day, n, LAG(n) OVER (ORDER BY day), SUM(n) OVER (ORDER BY day) FROM \
           (SELECT substr(created_at, 1, 10) AS day, COUNT(*) AS n FROM posts \
            WHERE author_id = 1 AND deleted_at IS NULL AND created_at >= '2025-06-01 00:00:00.000000' \
              AND created_at < '2025-07-01 00:00:00.000000' GROUP BY day) ORDER BY day",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"day": r.0, "posts": r.1, "prev": r.2, "running": r.3}))
            .collect(),
    )
}

/// 18 most_liked_recent.
async fn s18(db: &Db) -> Value {
    let rows = raw::query::<(i64, i64, i64)>(
        "SELECT id, likes_count, rnk FROM (SELECT p.id, p.likes_count, DENSE_RANK() OVER (ORDER BY p.likes_count DESC) AS rnk \
           FROM posts p JOIN users u ON u.id = p.author_id \
           WHERE p.deleted_at IS NULL AND p.visibility = 0 AND u.private = 0 AND u.suspended_at IS NULL \
             AND p.created_at >= '2025-06-24 00:00:00.000000' AND p.created_at < '2025-07-01 00:00:00.000000') \
         WHERE rnk <= 3 ORDER BY rnk, id",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"post_id": r.0, "likes_count": r.1, "rank": r.2}))
            .collect(),
    )
}

/// 19 who_to_follow_counts.
async fn s19(db: &Db) -> Value {
    let (users, mismatches) = raw::query::<(i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(u.followers_count <> (SELECT COUNT(*) FROM follows f WHERE f.followee_id = u.id AND f.status = 'accepted')), 0) \
         FROM users u WHERE u.followers_count >= 100 AND u.suspended_at IS NULL",
    )
    .one(db)
    .await
    .unwrap();
    json!({"users": users, "mismatches": mismatches})
}

/// 20 conversation_participants.
async fn s20(db: &Db) -> Value {
    let rows = raw::query::<(String, i64)>(
        "SELECT u.username, COUNT(*) AS n FROM posts p JOIN users u ON u.id = p.author_id \
         WHERE (p.id = 1 OR p.root_id = 1) AND p.deleted_at IS NULL GROUP BY u.id ORDER BY n DESC, u.id",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"username": r.0, "posts": r.1}))
            .collect(),
    )
}

/// 21 bulk_profile_fetch.
async fn s21(db: &Db) -> Value {
    async fn count(db: &Db, ids: Vec<i64>) -> i64 {
        let mut n = 0i64;
        for chunk in ids.chunks(30_000) {
            n += User::filter(User::id.in_list(chunk.iter().map(|&i| Id::<User>::from(i))))
                .count(db)
                .await
                .unwrap();
        }
        n
    }
    json!({
        "empty": count(db, vec![]).await,
        "one": count(db, vec![1]).await,
        "huge": count(db, (1..=100_000).collect()).await,
    })
}

const VIEWER: i64 = 1;

/// 01 profile_lookup.
async fn s01(db: &Db) -> Value {
    let mut out = Vec::new();
    for input in ["bob_99", "BOB_99", "Bob_99", "bob_9", "nobody"] {
        let u = User::filter(lower(User::username).eq(input.to_ascii_lowercase()))
            .first(db)
            .await
            .unwrap();
        match u {
            None => out.push(json!({"error": "not_found"})),
            Some(u) => {
                let (n,) = raw::query::<(i64,)>(
                    "SELECT COUNT(*) FROM follows WHERE follower_id = ? AND followee_id = ? AND status = 'accepted'",
                )
                .bind(VIEWER)
                .bind(*u.id.get())
                .one(db)
                .await
                .unwrap();
                out.push(json!({
                    "username": u.username,
                    "followers_count": u.followers_count,
                    "following_count": u.following_count,
                    "posts_count": u.posts_count,
                    "followed_by_viewer": n > 0,
                }));
            }
        }
    }
    Value::Array(out)
}
