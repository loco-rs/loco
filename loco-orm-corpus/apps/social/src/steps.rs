//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::lower;
use loco_orm::Primary;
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
    ("22", |db| Box::pin(s22(db))),
    ("23", |db| Box::pin(s23(db))),
    ("24", |db| Box::pin(s24(db))),
    ("25", |db| Box::pin(s25(db))),
    ("26", |db| Box::pin(s26(db))),
    ("27", |db| Box::pin(s27(db))),
    ("28", |db| Box::pin(s28(db))),
    ("29", |db| Box::pin(s29(db))),
    ("30", |db| Box::pin(s30(db))),
    ("31", |db| Box::pin(s31(db))),
    ("36", |db| Box::pin(s36(db))),
    ("37", |db| Box::pin(s37(db))),
    ("38", |db| Box::pin(s38(db))),
    ("39", |db| Box::pin(s39(db))),
    ("40", |db| Box::pin(s40(db))),
    ("41", |db| Box::pin(s41(db))),
    ("42", |db| Box::pin(s42(db))),
    ("43", |db| Box::pin(s43(db))),
    ("44", |db| Box::pin(s44(db))),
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

// ---------------------------------------------------------------------------------------------
// Writes. Same SQL on both sides; ids are interpolated (they are internal integers), text is bound.

fn lbl(e: loco_orm::Error) -> String {
    e.label().to_string()
}

macro_rules! ex {
    ($e:expr, $sql:expr $(, $b:expr)*) => {
        raw::execute(&$sql)$(.bind($b))*.run($e).await.map_err(lbl)?
    };
}
macro_rules! one {
    ($e:expr, $sql:expr $(, $b:expr)*) => {
        raw::query::<(i64,)>(&$sql)$(.bind($b))*.one($e).await.map_err(lbl)?.0
    };
}
/// Run `$body` in a transaction; commit on Ok, roll back on Err(label).
macro_rules! in_tx {
    ($db:expr, $tx:ident => $body:expr) => {{
        let $tx = $db.begin().await.unwrap();
        let r: Result<Value, String> = async { $body }.await;
        match r {
            Ok(v) => {
                $tx.commit().await.unwrap();
                v
            }
            Err(l) => {
                $tx.rollback().await.unwrap();
                json!({ "error": l })
            }
        }
    }};
}

const NOW1: &str = "2025-07-01 00:00:01.000000";

async fn notify<E: Primary>(
    e: &E,
    to: i64,
    actor: i64,
    kind: &str,
    post: Option<i64>,
) -> Result<(), String> {
    if to == actor {
        return Ok(());
    }
    let post = post.map_or("NULL".to_string(), |p| p.to_string());
    ex!(e, format!("INSERT INTO notifications (recipient_id, actor_id, kind, post_id, read_at, created_at) VALUES ({to},{actor},'{kind}',{post},NULL,'{NOW}')"));
    Ok(())
}

/// SPEC 5.2 fan-out for one post: the author's own entry, then accepted followers. Returns the
/// number of follower entries.
async fn fanout<E: Primary>(e: &E, post: i64, author: i64, vis: i64) -> Result<i64, String> {
    ex!(e, format!("INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) VALUES ({author},{post},{author},'{NOW}')"));
    let n = ex!(e, format!(
        "INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) \
         SELECT f.follower_id, {post}, {author}, '{NOW}' FROM follows f \
         WHERE f.followee_id = {author} AND f.status = 'accepted' \
         AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = f.follower_id AND b.blocked_id = {author}) \
                         OR (b.blocker_id = {author} AND b.blocked_id = f.follower_id)) \
         AND ({vis} <> 2 OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = {post} AND m.user_id = f.follower_id))"));
    Ok(n as i64)
}

async fn bump_follow_counters<E: Primary>(e: &E, a: i64, b: i64) -> Result<(), String> {
    // a follows b; lower user id first
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    for id in [lo, hi] {
        let col = if id == a {
            "following_count"
        } else {
            "followers_count"
        };
        ex!(
            e,
            format!("UPDATE users SET {col} = {col} + 1 WHERE id = {id}")
        );
    }
    Ok(())
}

/// Returns (status, timeline entries added).
async fn follow<E: Primary>(e: &E, a: i64, b: i64) -> Result<(String, i64), String> {
    if one!(e, format!("SELECT COUNT(*) FROM blocks WHERE (blocker_id = {a} AND blocked_id = {b}) OR (blocker_id = {b} AND blocked_id = {a})")) > 0 {
        return Err("forbidden".into());
    }
    let private = one!(e, format!("SELECT private FROM users WHERE id = {b}")) != 0;
    if private {
        ex!(e, format!("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES ({a},{b},'pending',NULL,'{NOW}')"));
        notify(e, b, a, "follow_request", None).await?;
        return Ok(("pending".into(), 0));
    }
    ex!(e, format!("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES ({a},{b},'accepted','{NOW}','{NOW}')"));
    bump_follow_counters(e, a, b).await?;
    notify(e, b, a, "follow", None).await?;
    let added = ex!(
        e,
        format!(
            "INSERT OR IGNORE INTO timeline_entries (user_id, post_id, author_id, created_at) \
         SELECT {a}, p.id, p.author_id, p.created_at FROM posts p WHERE p.author_id = {b} AND {} \
         ORDER BY p.created_at DESC, p.id DESC LIMIT 20",
            vis_full("p", a)
        )
    );
    Ok(("accepted".into(), added as i64))
}

async fn accept_follow<E: Primary>(e: &E, a: i64, b: i64) -> Result<(), String> {
    ex!(e, format!("UPDATE follows SET status = 'accepted', accepted_at = '{NOW1}' WHERE follower_id = {a} AND followee_id = {b} AND status = 'pending'"));
    bump_follow_counters(e, a, b).await?;
    notify(e, a, b, "follow", None).await
}

async fn followers_of(db: &Db, id: i64) -> i64 {
    one_db(
        db,
        &format!("SELECT followers_count FROM users WHERE id = {id}"),
    )
    .await
}

async fn one_db(db: &Db, sql: &str) -> i64 {
    raw::query::<(i64,)>(sql).one(db).await.unwrap().0
}

async fn status_of(db: &Db, a: i64, b: i64) -> String {
    raw::query::<(String,)>(&format!(
        "SELECT status FROM follows WHERE follower_id = {a} AND followee_id = {b}"
    ))
    .one(db)
    .await
    .unwrap()
    .0
}

/// 22 follow_public.
async fn s22(db: &Db) -> Value {
    let r = in_tx!(db, tx => {
        let (status, added) = follow(&tx, 5, 4).await?;
        Ok(json!({"status": status, "timeline_added": added}))
    });
    let mut r = r;
    r["followers_count"] = json!(followers_of(db, 4).await);
    r
}

/// 23 follow_private_then_accept.
async fn s23(db: &Db) -> Value {
    in_tx!(db, tx => { follow(&tx, 7, 3).await?; Ok(json!(null)) });
    let after_request =
        json!({"status": status_of(db, 7, 3).await, "followers_count": followers_of(db, 3).await});
    in_tx!(db, tx => { accept_follow(&tx, 7, 3).await?; Ok(json!(null)) });
    let after_accept =
        json!({"status": status_of(db, 7, 3).await, "followers_count": followers_of(db, 3).await});
    json!({"after_request": after_request, "after_accept": after_accept})
}

/// 24 follow_blocked_rejected.
async fn s24(db: &Db) -> Value {
    in_tx!(db, tx => { follow(&tx, 5, 3).await?; Ok(json!(null)) })
}

/// 25 follow_self_rejected: inserted directly, no application validation.
async fn s25(db: &Db) -> Value {
    in_tx!(db, tx => {
        ex!(&tx, format!("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES (1,1,'accepted','{NOW}','{NOW}')"));
        Ok(json!(null))
    })
}

/// 26 block_cascade.
async fn s26(db: &Db) -> Value {
    let (a, b) = (1, 2);
    in_tx!(db, tx => {
        ex!(&tx, format!("INSERT INTO blocks (blocker_id, blocked_id, created_at) VALUES ({a},{b},'{NOW}')"));
        let pair = format!("((follower_id = {a} AND followee_id = {b}) OR (follower_id = {b} AND followee_id = {a}))");
        ex!(&tx, format!("UPDATE users SET following_count = following_count - 1 WHERE id IN (SELECT follower_id FROM follows WHERE status = 'accepted' AND {pair})"));
        ex!(&tx, format!("UPDATE users SET followers_count = followers_count - 1 WHERE id IN (SELECT followee_id FROM follows WHERE status = 'accepted' AND {pair})"));
        let follows_removed = ex!(&tx, format!("DELETE FROM follows WHERE {pair}"));
        ex!(&tx, format!("UPDATE posts SET likes_count = likes_count - (SELECT COUNT(*) FROM likes l WHERE l.post_id = posts.id AND ((l.user_id = {a} AND posts.author_id = {b}) OR (l.user_id = {b} AND posts.author_id = {a}))) WHERE author_id IN ({a},{b})"));
        let likes_removed = ex!(&tx, format!("DELETE FROM likes WHERE (user_id = {a} AND post_id IN (SELECT id FROM posts WHERE author_id = {b})) OR (user_id = {b} AND post_id IN (SELECT id FROM posts WHERE author_id = {a}))"));
        let timeline_removed = ex!(&tx, format!("DELETE FROM timeline_entries WHERE (user_id = {a} AND author_id = {b}) OR (user_id = {b} AND author_id = {a})"));
        Ok(json!({"follows_removed": follows_removed, "likes_removed": likes_removed, "timeline_removed": timeline_removed}))
    })
}

/// Create a post, reply or repost (SPEC 27/29/30). Returns the step-visible facts.
async fn create_post<E: Primary>(
    e: &E,
    author: i64,
    body: Option<&str>,
    reply_to: Option<i64>,
    repost_of: Option<i64>,
    vis: i64,
) -> Result<Value, String> {
    if body.is_some_and(|b| b.chars().count() > 500) {
        return Err("validation".into());
    }
    let (root, parent_author) = match reply_to {
        Some(p) => {
            let (r, a) = raw::query::<(i64, i64)>(&format!(
                "SELECT COALESCE(root_id, id), author_id FROM posts WHERE id = {p}"
            ))
            .first(e)
            .await
            .map_err(lbl)?
            .ok_or("not_found")?;
            (Some(r), Some(a))
        }
        None => (None, None),
    };
    let lit = |o: Option<i64>| o.map_or("NULL".to_string(), |v| v.to_string());
    let sql = format!(
        "INSERT INTO posts (author_id, body, reply_to_id, root_id, repost_of_id, quote_of_id, visibility, likes_count, replies_count, reposts_count, deleted_at, edited_at, created_at, updated_at) \
         VALUES ({author}, {}, {}, {}, {}, NULL, {vis}, 0, 0, 0, NULL, NULL, '{NOW}', '{NOW}')",
        if body.is_some() { "?" } else { "NULL" },
        lit(reply_to), lit(root), lit(repost_of)
    );
    match body {
        Some(b) => raw::execute(&sql)
            .bind(b.to_string())
            .run(e)
            .await
            .map_err(lbl)?,
        None => raw::execute(&sql).run(e).await.map_err(lbl)?,
    };
    let pid = one!(e, "SELECT last_insert_rowid()".to_string());
    let (tags, names) = body.map_or((vec![], vec![]), crate::r#gen::parse);
    for t in &tags {
        ex!(e, "INSERT INTO hashtags (name, posts_count, created_at) VALUES (?, 0, '2025-07-01 00:00:00.000000') ON CONFLICT(name) DO NOTHING".to_string(), t.clone());
        ex!(
            e,
            "UPDATE hashtags SET posts_count = posts_count + 1 WHERE name = ?".to_string(),
            t.clone()
        );
        let hid = one!(
            e,
            "SELECT id FROM hashtags WHERE name = ?".to_string(),
            t.clone()
        );
        ex!(
            e,
            format!("INSERT INTO post_hashtags (post_id, hashtag_id) VALUES ({pid},{hid})")
        );
    }
    let mut mentioned = Vec::new();
    for n in &names {
        let u =
            raw::query::<(i64, String)>("SELECT id, username FROM users WHERE lower(username) = ?")
                .bind(n.clone())
                .first(e)
                .await
                .map_err(lbl)?;
        if let Some((uid, uname)) = u {
            if uid == author {
                continue;
            }
            ex!(e, format!("INSERT INTO mentions (post_id, user_id, created_at) VALUES ({pid},{uid},'{NOW}')"));
            notify(e, uid, author, "mention", Some(pid)).await?;
            mentioned.push(uname);
        }
    }
    ex!(
        e,
        format!("UPDATE users SET posts_count = posts_count + 1 WHERE id = {author}")
    );
    if let (Some(p), Some(pa)) = (reply_to, parent_author) {
        ex!(
            e,
            format!("UPDATE posts SET replies_count = replies_count + 1 WHERE id = {p}")
        );
        notify(e, pa, author, "reply", Some(pid)).await?;
    }
    if let Some(r) = repost_of {
        ex!(
            e,
            format!("UPDATE posts SET reposts_count = reposts_count + 1 WHERE id = {r}")
        );
        let ra = one!(e, format!("SELECT author_id FROM posts WHERE id = {r}"));
        notify(e, ra, author, "repost", Some(r)).await?;
    }
    let fan = fanout(e, pid, author, vis).await?;
    Ok(
        json!({"post_id": pid, "root_id": root, "hashtags": tags, "mentions": mentioned, "fanout": fan}),
    )
}

/// 27 create_post.
async fn s27(db: &Db) -> Value {
    in_tx!(db, tx => {
        let r = create_post(&tx, 2, Some("Shipping #Rust today with @alice and @Dave #rust #NewTag"), None, None, 0).await?;
        Ok(json!({"post_id": r["post_id"], "hashtags": r["hashtags"], "mentions": r["mentions"], "fanout": r["fanout"]}))
    })
}

/// 28 create_post_too_long.
async fn s28(db: &Db) -> Value {
    let long = "é".repeat(501);
    let a = in_tx!(db, tx => {
        let r = create_post(&tx, 1, Some(&long), None, None, 0).await?;
        Ok(json!({"post_id": r["post_id"]}))
    });
    let crabs = "🦀".repeat(500);
    let b = in_tx!(db, tx => {
        let r = create_post(&tx, 1, Some(&crabs), None, None, 0).await?;
        Ok(json!({"post_id": r["post_id"]}))
    });
    json!([a, b])
}

/// 29 reply.
async fn s29(db: &Db) -> Value {
    let mut r = in_tx!(db, tx => {
        let r = create_post(&tx, 4, Some("Agreed @Bob_99"), Some(2), None, 0).await?;
        Ok(json!({"post_id": r["post_id"], "root_id": r["root_id"]}))
    });
    r["parent_replies_count"] =
        json!(one_db(db, "SELECT replies_count FROM posts WHERE id = 2").await);
    r
}

async fn rc1(db: &Db) -> i64 {
    one_db(db, "SELECT reposts_count FROM posts WHERE id = 1").await
}

/// 30 repost_and_undo.
async fn s30(db: &Db) -> Value {
    let first =
        in_tx!(db, tx => { create_post(&tx, 4, None, None, Some(1), 0).await?; Ok(json!(null)) });
    let first = if first.is_null() {
        json!({"reposts_count": rc1(db).await})
    } else {
        first
    };
    let second =
        in_tx!(db, tx => { create_post(&tx, 4, None, None, Some(1), 0).await?; Ok(json!(null)) });
    let second = if second.is_null() {
        json!({"reposts_count": rc1(db).await})
    } else {
        second
    };
    in_tx!(db, tx => {
        let rid = one!(&tx, "SELECT id FROM posts WHERE author_id = 4 AND repost_of_id = 1".to_string());
        ex!(&tx, format!("DELETE FROM posts WHERE id = {rid}"));
        ex!(&tx, "UPDATE posts SET reposts_count = reposts_count - 1 WHERE id = 1".to_string());
        ex!(&tx, "UPDATE users SET posts_count = posts_count - 1 WHERE id = 4".to_string());
        Ok(json!(null))
    });
    json!({"first": first, "second": second,
           "after_undo": {"reposts_count": rc1(db).await, "posts_count": one_db(db, "SELECT posts_count FROM users WHERE id = 4").await}})
}

/// 31 like_idempotent.
async fn s31(db: &Db) -> Value {
    let mut outs = Vec::new();
    for _ in 0..2 {
        let o = in_tx!(db, tx => {
            let ins = raw::execute(&format!("INSERT INTO likes (user_id, post_id, created_at) VALUES (7,6,'{NOW}')")).run(&tx).await;
            match ins {
                Ok(_) => {
                    ex!(&tx, "UPDATE posts SET likes_count = likes_count + 1 WHERE id = 6".to_string());
                    let a = one!(&tx, "SELECT author_id FROM posts WHERE id = 6".to_string());
                    notify(&tx, a, 7, "like", Some(6)).await?;
                    Ok(json!("created"))
                }
                Err(e) if e.is_unique_violation() => Ok(json!("exists")),
                Err(e) => Err(lbl(e)),
            }
        });
        outs.push(o);
    }
    json!({"first": outs[0], "second": outs[1], "likes_count": one_db(db, "SELECT likes_count FROM posts WHERE id = 6").await})
}

/// 36 delete_post_tombstone.
async fn s36(db: &Db) -> Value {
    in_tx!(db, tx => {
        let (author, parent) = raw::query::<(i64, Option<i64>)>("SELECT author_id, reply_to_id FROM posts WHERE id = 1")
            .one(&tx).await.map_err(lbl)?;
        let detached = one!(&tx, "SELECT COUNT(*) FROM post_hashtags WHERE post_id = 1".to_string());
        ex!(&tx, "UPDATE hashtags SET posts_count = posts_count - 1 WHERE id IN (SELECT hashtag_id FROM post_hashtags WHERE post_id = 1)".to_string());
        ex!(&tx, "DELETE FROM post_hashtags WHERE post_id = 1".to_string());
        ex!(&tx, "DELETE FROM mentions WHERE post_id = 1".to_string());
        ex!(&tx, format!("UPDATE posts SET body = NULL, deleted_at = '{NOW}', updated_at = '{NOW}' WHERE id = 1"));
        ex!(&tx, format!("UPDATE users SET posts_count = posts_count - 1 WHERE id = {author}"));
        if let Some(p) = parent {
            ex!(&tx, format!("UPDATE posts SET replies_count = replies_count - 1 WHERE id = {p}"));
        }
        let removed = ex!(&tx, "DELETE FROM timeline_entries WHERE post_id = 1".to_string());
        Ok(json!({"hashtags_detached": detached, "timeline_removed": removed}))
    })
}

/// 37 hard_delete_user.
async fn s37(db: &Db) -> Value {
    in_tx!(db, tx => {
        let posts_deleted = one!(&tx, "SELECT COUNT(*) FROM posts WHERE author_id = 2".to_string());
        let follows_deleted = one!(&tx, "SELECT COUNT(*) FROM follows WHERE follower_id = 2 OR followee_id = 2".to_string());
        let likes_deleted = one!(&tx, "SELECT COUNT(*) FROM likes WHERE user_id = 2".to_string());
        ex!(&tx, "UPDATE users SET followers_count = followers_count - 1 WHERE id IN (SELECT followee_id FROM follows WHERE follower_id = 2 AND status = 'accepted')".to_string());
        ex!(&tx, "UPDATE users SET following_count = following_count - 1 WHERE id IN (SELECT follower_id FROM follows WHERE followee_id = 2 AND status = 'accepted')".to_string());
        ex!(&tx, "UPDATE posts SET likes_count = likes_count - 1 WHERE id IN (SELECT post_id FROM likes WHERE user_id = 2)".to_string());
        ex!(&tx, "UPDATE posts SET replies_count = replies_count - (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id AND r.author_id = 2 AND r.deleted_at IS NULL) WHERE id IN (SELECT reply_to_id FROM posts WHERE author_id = 2 AND reply_to_id IS NOT NULL)".to_string());
        ex!(&tx, "UPDATE posts SET reposts_count = reposts_count - (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = posts.id AND r.author_id = 2) WHERE id IN (SELECT repost_of_id FROM posts WHERE author_id = 2 AND repost_of_id IS NOT NULL)".to_string());
        ex!(&tx, "UPDATE hashtags SET posts_count = posts_count - (SELECT COUNT(*) FROM post_hashtags ph JOIN posts p ON p.id = ph.post_id WHERE ph.hashtag_id = hashtags.id AND p.author_id = 2) WHERE id IN (SELECT ph.hashtag_id FROM post_hashtags ph JOIN posts p ON p.id = ph.post_id WHERE p.author_id = 2)".to_string());
        ex!(&tx, "UPDATE users SET posts_count = posts_count - (SELECT COUNT(*) FROM posts r JOIN posts o ON o.id = r.repost_of_id WHERE o.author_id = 2 AND r.author_id = users.id AND r.deleted_at IS NULL) WHERE id <> 2 AND id IN (SELECT r.author_id FROM posts r JOIN posts o ON o.id = r.repost_of_id WHERE o.author_id = 2 AND r.author_id <> 2)".to_string());
        ex!(&tx, "DELETE FROM users WHERE id = 2".to_string());
        Ok(json!({"posts_deleted": posts_deleted, "follows_deleted": follows_deleted, "likes_deleted": likes_deleted}))
    })
}

/// 38 mark_notifications_read.
async fn s38(db: &Db) -> Value {
    in_tx!(db, tx => {
        let top = one!(&tx, "SELECT COALESCE(MAX(id), 0) FROM notifications WHERE recipient_id = 1".to_string());
        let n = ex!(&tx, format!("UPDATE notifications SET read_at = '{NOW}' WHERE recipient_id = 1 AND read_at IS NULL AND id <= ?"), top);
        let left = one!(&tx, "SELECT COUNT(*) FROM notifications WHERE recipient_id = 1 AND read_at IS NULL".to_string());
        Ok(json!({"updated": n, "unread_after": left}))
    })
}

/// 39 expire_mutes.
async fn s39(db: &Db) -> Value {
    in_tx!(db, tx => {
        let n = ex!(&tx, format!("DELETE FROM mutes WHERE expires_at IS NOT NULL AND expires_at <= '{NOW}'"));
        Ok(json!({"deleted": n}))
    })
}

type Counters = (i64, i64, i64, i64);

async fn snapshot(db: &Db, sql: &str) -> Vec<Counters> {
    raw::query::<Counters>(sql).all(db).await.unwrap()
}

/// 40 counter_rebuild.
async fn s40(db: &Db) -> Value {
    let us = "SELECT id, followers_count, following_count, posts_count FROM users ORDER BY id";
    let ps = "SELECT id, likes_count, replies_count, reposts_count FROM posts ORDER BY id";
    let (u0, p0) = (snapshot(db, us).await, snapshot(db, ps).await);
    in_tx!(db, tx => {
        ex!(&tx, "UPDATE users SET followers_count = (SELECT COUNT(*) FROM follows f WHERE f.followee_id = users.id AND f.status = 'accepted'), following_count = (SELECT COUNT(*) FROM follows f WHERE f.follower_id = users.id AND f.status = 'accepted'), posts_count = (SELECT COUNT(*) FROM posts p WHERE p.author_id = users.id AND p.deleted_at IS NULL)".to_string());
        ex!(&tx, "UPDATE posts SET likes_count = (SELECT COUNT(*) FROM likes l WHERE l.post_id = posts.id), replies_count = (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id AND r.deleted_at IS NULL), reposts_count = (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = posts.id)".to_string());
        Ok(json!(null))
    });
    let (u1, p1) = (snapshot(db, us).await, snapshot(db, ps).await);
    let changed = |a: &[Counters], b: &[Counters]| a.iter().zip(b).filter(|(x, y)| x != y).count();
    json!({"users_changed": changed(&u0, &u1), "posts_changed": changed(&p0, &p1)})
}

/// 41 trim_timelines.
async fn s41(db: &Db) -> Value {
    in_tx!(db, tx => {
        let n = ex!(&tx, "DELETE FROM timeline_entries WHERE (user_id, post_id) IN (SELECT user_id, post_id FROM (SELECT user_id, post_id, ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY created_at DESC, post_id DESC) AS rn FROM timeline_entries) WHERE rn > 800)".to_string());
        Ok(json!({"deleted": n}))
    })
}

/// 42 timeline_backfill_insert_select.
async fn s42(db: &Db) -> Value {
    in_tx!(db, tx => {
        let cleared = ex!(&tx, "DELETE FROM timeline_entries WHERE user_id = 9".to_string());
        ex!(&tx, format!(
            "INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) \
             SELECT 9, p.id, p.author_id, p.created_at FROM posts p \
             WHERE p.deleted_at IS NULL \
             AND (p.author_id = 9 OR (EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = 9 AND f.followee_id = p.author_id AND f.status = 'accepted') \
                  AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = 9 AND b.blocked_id = p.author_id) OR (b.blocker_id = p.author_id AND b.blocked_id = 9)) \
                  AND (p.visibility <> 2 OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = p.id AND m.user_id = 9)))) \
             ORDER BY p.created_at DESC, p.id DESC LIMIT 800"));
        let inserted = one!(&tx, "SELECT COUNT(*) FROM timeline_entries WHERE user_id = 9".to_string());
        Ok(json!({"cleared": cleared, "inserted": inserted}))
    })
}

/// Edit one post inside the 24h window and reconcile hashtags and mentions.
async fn edit_post<E: Primary>(e: &E, editor: i64, pid: i64, body: &str) -> Result<Value, String> {
    let (author, created) = raw::query::<(i64, String)>(&format!(
        "SELECT author_id, created_at FROM posts WHERE id = {pid}"
    ))
    .first(e)
    .await
    .map_err(lbl)?
    .ok_or("not_found")?;
    if created.as_str() < "2025-06-30 00:00:00.000000" {
        return Err("forbidden".into());
    }
    ex!(
        e,
        format!(
            "UPDATE posts SET body = ?, edited_at = '{NOW}', updated_at = '{NOW}' WHERE id = {pid}"
        ),
        body.to_string()
    );
    let (tags, names) = crate::r#gen::parse(body);
    let old_tags = raw::query::<(String,)>(&format!("SELECT h.name FROM post_hashtags ph JOIN hashtags h ON h.id = ph.hashtag_id WHERE ph.post_id = {pid} ORDER BY h.name"))
        .all(e).await.map_err(lbl)?;
    for (t,) in &old_tags {
        if !tags.contains(t) {
            ex!(
                e,
                format!("UPDATE hashtags SET posts_count = posts_count - 1 WHERE name = ?"),
                t.clone()
            );
            ex!(e, format!("DELETE FROM post_hashtags WHERE post_id = {pid} AND hashtag_id = (SELECT id FROM hashtags WHERE name = ?)"), t.clone());
        }
    }
    for t in &tags {
        if old_tags.iter().any(|(o,)| o == t) {
            continue;
        }
        ex!(e, "INSERT INTO hashtags (name, posts_count, created_at) VALUES (?, 0, '2025-07-01 00:00:00.000000') ON CONFLICT(name) DO NOTHING".to_string(), t.clone());
        ex!(
            e,
            "UPDATE hashtags SET posts_count = posts_count + 1 WHERE name = ?".to_string(),
            t.clone()
        );
        let hid = one!(
            e,
            "SELECT id FROM hashtags WHERE name = ?".to_string(),
            t.clone()
        );
        ex!(
            e,
            format!("INSERT INTO post_hashtags (post_id, hashtag_id) VALUES ({pid},{hid})")
        );
    }
    let mut keep = Vec::new();
    for n in &names {
        let u = raw::query::<(i64,)>("SELECT id FROM users WHERE lower(username) = ?")
            .bind(n.clone())
            .first(e)
            .await
            .map_err(lbl)?;
        if let Some((uid,)) = u {
            if uid != author {
                keep.push(uid);
            }
        }
    }
    let old: Vec<(i64,)> = raw::query::<(i64,)>(&format!(
        "SELECT user_id FROM mentions WHERE post_id = {pid}"
    ))
    .all(e)
    .await
    .map_err(lbl)?;
    for (uid,) in &old {
        if !keep.contains(uid) {
            ex!(
                e,
                format!("DELETE FROM mentions WHERE post_id = {pid} AND user_id = {uid}")
            );
        }
    }
    for uid in &keep {
        if old.iter().any(|(o,)| o == uid) {
            continue;
        }
        ex!(
            e,
            format!(
                "INSERT INTO mentions (post_id, user_id, created_at) VALUES ({pid},{uid},'{NOW}')"
            )
        );
        notify(e, *uid, editor, "mention", Some(pid)).await?;
    }
    let ms = raw::query::<(String,)>(&format!("SELECT u.username FROM mentions m JOIN users u ON u.id = m.user_id WHERE m.post_id = {pid} ORDER BY u.username"))
        .all(e).await.map_err(lbl)?;
    Ok(json!({"mentions": ms.into_iter().map(|r| r.0).collect::<Vec<_>>()}))
}

/// 43 edit_post_window.
async fn s43(db: &Db) -> Value {
    let body = "Only for @dave and @carol";
    let p9 = in_tx!(db, tx => edit_post(&tx, 1, 9, body).await);
    let p1 = in_tx!(db, tx => edit_post(&tx, 1, 1, body).await);
    json!({"post_9": p9, "post_1": p1})
}

/// 44 suspend_user.
async fn s44(db: &Db) -> Value {
    in_tx!(db, tx => {
        ex!(&tx, format!("UPDATE users SET suspended_at = '{NOW}', updated_at = '{NOW}' WHERE id = 4"));
        let n = ex!(&tx, "DELETE FROM timeline_entries WHERE author_id = 4 AND user_id <> 4".to_string());
        Ok(json!({"timeline_removed": n}))
    })
}
