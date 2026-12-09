//! Typed read steps 01-21 (decision D587: the same raw SQL on both sides tests nothing).
//! Every query below goes through the typed loco-orm API; a fragment with no typed form is marked
//! `// GAP(social.NN): ...` and listed in GAPS_reads.md.

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{
    Block, Follow, Hashtag, Like, Mention, Mute, Notification, Post, PostHashtag, TimelineEntry,
    User,
};

loco_orm::alias!(pub Back = Follow as "back");
loco_orm::alias!(pub Hop = Follow as "hop");

const VIEWER: i64 = 1;

fn uid(i: i64) -> Id<User> {
    Id::new(i)
}

fn pid(i: i64) -> Id<Post> {
    Id::new(i)
}

fn iso(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn post_json(id: Id<Post>, author: &str, body: &Option<String>, at: &Timestamp) -> Value {
    json!({"id": *id.get(), "author": author, "body": body, "created_at": iso(at)})
}

fn accepted() -> &'static str {
    "accepted"
}

/// Visibility rule V (SPEC 2.12) for a viewer, as a condition on posts.
fn vis(v: i64) -> Cond<Post> {
    let suspended = User::filter(User::suspended_at.is_not_null()).select(User::id);
    let private = User::filter(User::private.eq(true)).select(User::id);
    let blocked_by_viewer = Block::filter(Block::blocker_id.eq(uid(v))).select(Block::blocked_id);
    let blocking_viewer = Block::filter(Block::blocked_id.eq(uid(v))).select(Block::blocker_id);
    let followed = Follow::filter(Follow::follower_id.eq(uid(v)) & Follow::status.eq(accepted()))
        .select(Follow::followee_id);
    let mentioned = Mention::filter(Mention::user_id.eq(uid(v))).select(Mention::post_id);
    Post::deleted_at.is_null()
        & Post::author_id.not_in_query(suspended)
        & Post::author_id.not_in_query(blocked_by_viewer)
        & Post::author_id.not_in_query(blocking_viewer)
        & ((Post::visibility.eq(0) & Post::author_id.not_in_query(private))
            | Post::author_id.eq(uid(v))
            | (Post::visibility.in_list([0, 1]) & Post::author_id.in_query(followed))
            | Post::id.in_query(mentioned))
}

/// V plus the repost rule: the reposted post must be visible too.
fn vis_full(v: i64) -> Cond<Post> {
    vis(v)
        & (Post::repost_of_id.is_null()
            | Post::repost_of_id.in_query(Post::filter(vis(v)).select(Post::id)))
}

fn not_muted(v: i64, now: Timestamp) -> Cond<Post> {
    let muted = Mute::filter(
        Mute::user_id.eq(uid(v)) & (Mute::expires_at.is_null() | Mute::expires_at.gt(now)),
    )
    .select(Mute::muted_user_id);
    Post::author_id.not_in_query(muted)
}

type Cursor = Option<(Timestamp, i64)>;

/// One home-timeline page (SPEC 02). Returns the items, their post ids and the next cursor.
async fn home_page(db: &Db, v: i64, limit: u64, cursor: Cursor) -> (Vec<Value>, Vec<i64>, Cursor) {
    let now = db.now();
    let visible = Post::filter(vis_full(v) & not_muted(v, now)).select(Post::id);
    // GAP(social.03): no `keyset(n)` verb in loco-orm; the cursor is the explicit
    // `(created_at, post_id) <` condition below.
    let after = cursor.map(|(t, id)| {
        TimelineEntry::created_at.lt(t)
            | (TimelineEntry::created_at.eq(t) & TimelineEntry::post_id.lt(pid(id)))
    });
    let mut rows = TimelineEntry::filter(TimelineEntry::user_id.eq(uid(v)))
        .filter(TimelineEntry::post_id.in_query(visible))
        .filter(after)
        .with(
            TimelineEntry::post
                .with(Post::author)
                .with(Post::repost_of.with(Post::author))
                .with(Post::quote_of.with(Post::author)),
        )
        .order_by((
            TimelineEntry::created_at.desc(),
            TimelineEntry::post_id.desc(),
        ))
        .limit(limit + 1)
        .all(db)
        .await
        .unwrap();
    let more = rows.len() as u64 > limit;
    rows.truncate(limit as usize);
    let ids: Vec<Id<Post>> = rows.iter().map(|r| r.post().id).collect();
    let liked: std::collections::HashSet<i64> =
        Like::filter(Like::user_id.eq(uid(v)) & Like::post_id.in_list(ids.iter().copied()))
            .select(Like::post_id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|i| *i.get())
            .collect();
    let reposted: std::collections::HashSet<i64> = Post::filter(
        Post::author_id.eq(uid(v))
            & Post::repost_of_id.in_list(ids.iter().copied())
            & Post::deleted_at.is_null(),
    )
    .select(Post::repost_of_id)
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .flatten()
    .map(|i| *i.get())
    .collect();
    let mut items = Vec::new();
    let mut out_ids = Vec::new();
    for r in &rows {
        let p = r.post();
        let id = *p.id.get();
        out_ids.push(id);
        let repost_of = match p.repost_of() {
            Some(x) => post_json(x.id, &x.author().username, &x.body, &x.created_at),
            None => Value::Null,
        };
        let quote_of = match p.quote_of() {
            Some(x) => post_json(x.id, &x.author().username, &x.body, &x.created_at),
            None => Value::Null,
        };
        items.push(json!({
            "post": post_json(p.id, &p.author().username, &p.body, &p.created_at),
            "repost_of": repost_of,
            "quote_of": quote_of,
            "likes_count": p.likes_count,
            "liked_by_viewer": liked.contains(&id),
            "reposted_by_viewer": reposted.contains(&id),
        }));
    }
    let next = if more {
        rows.last()
            .map(|r| (r.post().created_at, *r.post().id.get()))
    } else {
        None
    };
    (items, out_ids, next)
}

fn cursor_json(c: &Cursor) -> Value {
    match c {
        None => Value::Null,
        Some((t, id)) => json!({"created_at": iso(t), "post_id": id}),
    }
}

/// 01 profile_lookup.
pub async fn s01(db: &Db) -> Value {
    let mut out = Vec::new();
    for input in ["bob_99", "BOB_99", "Bob_99", "bob_9", "nobody"] {
        let u = User::filter(lower(User::username).eq(input.to_ascii_lowercase()))
            .first(db)
            .await
            .unwrap();
        match u {
            None => out.push(json!({"error": "not_found"})),
            Some(u) => {
                let followed = Follow::filter(
                    Follow::follower_id.eq(uid(VIEWER))
                        & Follow::followee_id.eq(u.id)
                        & Follow::status.eq(accepted()),
                )
                .exists(db)
                .await
                .unwrap();
                out.push(json!({
                    "username": u.username,
                    "followers_count": u.followers_count,
                    "following_count": u.following_count,
                    "posts_count": u.posts_count,
                    "followed_by_viewer": followed,
                }));
            }
        }
    }
    Value::Array(out)
}

/// 02 home_timeline.
pub async fn s02(db: &Db) -> Value {
    let (items, _, next) = home_page(db, VIEWER, 20, None).await;
    json!({"items": items, "next_cursor": cursor_json(&next)})
}

/// 03 timeline_keyset_walk.
pub async fn s03(db: &Db) -> Value {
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
pub async fn s04(db: &Db) -> Value {
    // GAP(social.04): the keyset walk goes through `home_page`, whose cursor is hand-written (see GAP(social.03)).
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
    let now = db.now();
    let visible = Post::filter(vis_full(VIEWER) & not_muted(VIEWER, now)).select(Post::id);
    let mut offset = Vec::new();
    let mut page = 0u64;
    loop {
        let rows = TimelineEntry::filter(TimelineEntry::user_id.eq(uid(VIEWER)))
            .filter(TimelineEntry::post_id.in_query(visible.clone()))
            .order_by((
                TimelineEntry::created_at.desc(),
                TimelineEntry::post_id.desc(),
            ))
            .limit(7)
            .offset(page * 7)
            .select(TimelineEntry::post_id)
            .all(db)
            .await
            .unwrap();
        if rows.is_empty() {
            break;
        }
        offset.extend(rows.into_iter().map(|r| *r.get()));
        page += 1;
    }
    json!({"equal": keyset == offset, "items": keyset.len()})
}

/// 05 timeline_fanout_on_read.
pub async fn s05(db: &Db) -> Value {
    let v = 2;
    let now = db.now();
    let followed = Follow::filter(Follow::follower_id.eq(uid(v)) & Follow::status.eq(accepted()))
        .select(Follow::followee_id);
    let rows = Post::filter(
        (Post::author_id.eq(uid(v)) | Post::author_id.in_query(followed))
            & not_muted(v, now)
            & vis_full(v),
    )
    .with(Post::author)
    .order_by((Post::created_at.desc(), Post::id.desc()))
    .limit(20)
    .all(db)
    .await
    .unwrap();
    json!({"items": rows.iter().map(|p| post_json(p.id, &p.author().username, &p.body, &p.created_at)).collect::<Vec<_>>()})
}

/// 06 followers_page.
pub async fn s06(db: &Db) -> Value {
    let page = Follow::filter(Follow::followee_id.eq(uid(1)) & Follow::status.eq(accepted()))
        .with(Follow::follower)
        .order_by((Follow::accepted_at.desc(), Follow::id.desc()))
        .paginate(1, 20, db)
        .await
        .unwrap();
    let ids: Vec<Id<User>> = page.items.iter().map(|f| f.follower_id).collect();
    let back: std::collections::HashSet<i64> = Follow::filter(
        Follow::follower_id.eq(uid(1))
            & Follow::followee_id.in_list(ids.iter().copied())
            & Follow::status.eq(accepted()),
    )
    .select(Follow::followee_id)
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|i| *i.get())
    .collect();
    json!({
        "total": page.total_items,
        "items": page.items.iter().map(|f| json!({
            "username": f.follower().username,
            "followed_back": back.contains(f.follower_id.get()),
        })).collect::<Vec<_>>(),
    })
}

/// 07 mutuals.
pub async fn s07(db: &Db) -> Value {
    let rows: Vec<String> =
        Follow::filter(Follow::follower_id.eq(uid(1)) & Follow::status.eq(accepted()))
            .join_as::<Back, _, _>(
                Back::col(Follow::follower_id).eq(Follow::followee_id)
                    & Back::col(Follow::followee_id).eq(Follow::follower_id),
            )
            .filter(Back::col(Follow::status).eq(accepted()))
            .join(Follow::followee)
            .order_by(User::id)
            .select(User::username)
            .all(db)
            .await
            .unwrap();
    Value::Array(rows.into_iter().map(|r| json!(r)).collect())
}

/// 08 friends_of_friends.
pub async fn s08(db: &Db) -> Value {
    let already = Follow::filter(Follow::follower_id.eq(uid(1))).select(Follow::followee_id);
    let blocked = Block::filter(Block::blocker_id.eq(uid(1))).select(Block::blocked_id);
    let blocking = Block::filter(Block::blocked_id.eq(uid(1))).select(Block::blocker_id);
    let rows: Vec<(String, i64)> =
        Follow::filter(Follow::follower_id.eq(uid(1)) & Follow::status.eq(accepted()))
            .join_as::<Hop, _, _>(Hop::col(Follow::follower_id).eq(Follow::followee_id))
            .filter(Hop::col(Follow::status).eq(accepted()))
            .join_on::<User, _, _>(User::id.eq(Hop::col(Follow::followee_id)))
            .filter(
                User::id.ne(uid(1))
                    & User::id.not_in_query(already)
                    & User::id.not_in_query(blocked)
                    & User::id.not_in_query(blocking),
            )
            .group_by(User::id)
            .select((User::username, count()))
            .order_by((count().desc(), User::id.asc()))
            .limit(10)
            .all(db)
            .await
            .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"username": r.0, "via": r.1}))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 09 thread_view.

struct ThreadRow {
    id: i64,
    parent: Option<i64>,
    visible: bool,
    author: String,
    body: Option<String>,
    at: Timestamp,
}

fn thread_build(rows: &[ThreadRow], id: i64, depth: i64, count: &mut i64, maxd: &mut i64) -> Value {
    let Some(r) = rows.iter().find(|r| r.id == id) else {
        return Value::Null;
    };
    let kids: Vec<Value> = rows
        .iter()
        .filter(|c| c.id != id && c.parent == Some(id))
        .map(|c| thread_build(rows, c.id, depth + 1, count, maxd))
        .collect();
    if r.visible {
        *count += 1;
        *maxd = (*maxd).max(depth);
        json!({"id": r.id, "author": r.author, "body": r.body, "created_at": iso(&r.at), "children": kids})
    } else {
        json!({"id": r.id, "hidden": true, "children": kids})
    }
}

async fn thread(db: &Db, root: i64, v: i64) -> Option<(Value, i64, i64)> {
    let in_thread = Post::id.eq(pid(root)) | Post::root_id.eq(pid(root));
    let posts = Post::filter(in_thread)
        .with(Post::author)
        .order_by((Post::created_at.asc(), Post::id.asc()))
        .all(db)
        .await
        .unwrap();
    if !posts.iter().any(|p| *p.id.get() == root) {
        return None;
    }
    let visible: std::collections::HashSet<i64> =
        Post::filter((Post::id.eq(pid(root)) | Post::root_id.eq(pid(root))) & vis(v))
            .select(Post::id)
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|i| *i.get())
            .collect();
    let ids: std::collections::HashSet<i64> = posts.iter().map(|p| *p.id.get()).collect();
    let mut rows: Vec<ThreadRow> = posts
        .iter()
        .map(|p| {
            let id = *p.id.get();
            ThreadRow {
                id,
                parent: p.reply_to_id.map(|i| *i.get()),
                visible: visible.contains(&id),
                author: p.author().username.clone(),
                body: p.body.clone(),
                at: p.created_at,
            }
        })
        .collect();
    // Replies whose parent is gone (SET NULL) hang off the root.
    for r in rows.iter_mut() {
        if r.id != root && r.parent.map_or(true, |p| !ids.contains(&p)) {
            r.parent = Some(root);
        }
    }
    let (mut count, mut maxd) = (0, 0);
    let tree = thread_build(&rows, root, 0, &mut count, &mut maxd);
    Some((tree, count, maxd))
}

pub async fn s09(db: &Db) -> Value {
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

// ---------------------------------------------------------------------------------------------
// 10 likers_preview: ROW_NUMBER per post through a CTE (loco-orm has no limit_per_parent yet).

#[model(table = "liker_rank")]
pub struct LikerRank {
    #[key]
    pub like_id: Id<Like>,
    pub post_id: Id<Post>,
    pub username: String,
    pub rn: i64,
}

pub async fn s10(db: &Db) -> Value {
    let ranked = Query::<LikerRank>::cte(
        Like::filter(Like::post_id.in_list([pid(1), pid(2), pid(6)]))
            .join(Like::user)
            .select((
                Like::id,
                Like::post_id,
                User::username,
                row_number().over(
                    Window::new()
                        .partition_by(Like::post_id)
                        .order_by((Like::created_at.desc(), Like::id.desc())),
                ),
            )),
    );
    let rows = ranked
        .clone()
        .filter(LikerRank::rn.le(3))
        .order_by((LikerRank::post_id.asc(), LikerRank::rn.asc()))
        .all(db)
        .await
        .unwrap();
    let mut m = serde_json::Map::new();
    for id in [1i64, 2, 6] {
        m.insert(
            id.to_string(),
            json!(rows
                .iter()
                .filter(|r| *r.post_id.get() == id)
                .map(|r| r.username.clone())
                .collect::<Vec<_>>()),
        );
    }
    Value::Object(m)
}

// ---------------------------------------------------------------------------------------------
// 11 hashtag_feed.

pub async fn s11(db: &Db) -> Value {
    let name = "#RUST".trim_start_matches('#').to_ascii_lowercase();
    let posts = Post::filter(Post::hashtags.any(Hashtag::name.eq(name)) & vis_full(7))
        .with(Post::author)
        .order_by((Post::created_at.desc(), Post::id.desc()))
        .limit(20)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        posts
            .iter()
            .map(|p| post_json(p.id, &p.author().username, &p.body, &p.created_at))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 12 trending_hashtags.

pub async fn s12(db: &Db) -> Value {
    let now = db.now();
    let from = now - chrono::Duration::days(1);
    let rows: Vec<(String, i64)> = PostHashtag::query()
        .join(PostHashtag::post)
        .join(PostHashtag::hashtag)
        .filter(Post::deleted_at.is_null() & Post::created_at.ge(from) & Post::created_at.lt(now))
        .group_by(Hashtag::id)
        .select((Hashtag::name, count()))
        .order_by((count().desc(), Hashtag::name.asc()))
        .limit(10)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"name": r.0, "posts": r.1}))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 13 unread_counts.

pub async fn s13(db: &Db) -> Value {
    let rows: Vec<(Id<User>, i64)> = Notification::filter(
        Notification::read_at.is_null()
            & Notification::recipient_id.in_list([uid(1), uid(2), uid(3)]),
    )
    .group_by(Notification::recipient_id)
    .select((Notification::recipient_id, count()))
    .all(db)
    .await
    .unwrap();
    let mut m = serde_json::Map::new();
    for id in [1i64, 2, 3] {
        let n = rows.iter().find(|r| *r.0.get() == id).map_or(0, |r| r.1);
        m.insert(id.to_string(), json!(n));
    }
    Value::Object(m)
}

// ---------------------------------------------------------------------------------------------
// 14 notifications_page.

pub async fn s14(db: &Db) -> Value {
    let now = db.now();
    let muted = Mute::filter(
        Mute::user_id.eq(uid(1)) & (Mute::expires_at.is_null() | Mute::expires_at.gt(now)),
    )
    .select(Mute::muted_user_id);
    let rows = Notification::filter(
        Notification::recipient_id.eq(uid(1)) & Notification::actor_id.not_in_query(muted),
    )
    .with(Notification::actor)
    .order_by((Notification::created_at.desc(), Notification::id.desc()))
    .limit(20)
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.iter()
            .map(|n| {
                json!({"kind": n.kind, "actor": n.actor().username,
                       "post_id": n.post_id.map(|p| *p.get()), "read": n.read_at.is_some()})
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 15 blocked_visibility.

pub async fn s15(db: &Db) -> Value {
    let mut m = serde_json::Map::new();
    for id in [1i64, 6, 10, 4, 8, 7, 9] {
        let ok = Post::filter(Post::id.eq(pid(id)) & vis_full(2))
            .exists(db)
            .await
            .unwrap();
        m.insert(id.to_string(), json!(ok));
    }
    Value::Object(m)
}

// ---------------------------------------------------------------------------------------------
// 16 username_prefix_search.

pub async fn s16(db: &Db) -> Value {
    let mut m = Vec::new();
    for prefix in ["bob_", "BOB", "a_", "zz"] {
        let rows: Vec<String> = User::filter(
            lower(User::username).starts_with(prefix.to_lowercase()) & User::suspended_at.is_null(),
        )
        .order_by((lower(User::username).asc(), User::id.asc()))
        .select(User::username)
        .all(db)
        .await
        .unwrap();
        m.push(json!(rows));
    }
    Value::Array(m)
}

// ---------------------------------------------------------------------------------------------
// 17 posting_activity.

pub async fn s17(db: &Db) -> Value {
    let now = db.now();
    let from = now - chrono::Duration::days(30);
    // GAP(social.17): no day-bucket expression that runs on SQLite (`extract(DatePart::Date, ..)`
    // renders `EXTRACT(DATE FROM ..)`, which SQLite rejects), so the per-day grouping and the
    // LAG / running SUM windows are done in the application over a typed column fetch.
    let times: Vec<Timestamp> = Post::filter(
        Post::author_id.eq(uid(1))
            & Post::deleted_at.is_null()
            & Post::created_at.ge(from)
            & Post::created_at.lt(now),
    )
    .select(Post::created_at)
    .all(db)
    .await
    .unwrap();
    let mut days: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for t in &times {
        *days.entry(t.format("%Y-%m-%d").to_string()).or_insert(0) += 1;
    }
    let mut out = Vec::new();
    let (mut prev, mut running) = (None, 0i64);
    for (day, n) in days {
        running += n;
        out.push(json!({"day": day, "posts": n, "prev": prev, "running": running}));
        prev = Some(n);
    }
    Value::Array(out)
}

// ---------------------------------------------------------------------------------------------
// 18 most_liked_recent: DENSE_RANK through a CTE.

#[model(table = "like_rank")]
pub struct LikeRank {
    #[key]
    pub id: Id<Post>,
    pub likes_count: i32,
    pub rnk: i64,
}

pub async fn s18(db: &Db) -> Value {
    let now = db.now();
    let from = now - chrono::Duration::days(7);
    let ranked = Query::<LikeRank>::cte(
        Post::filter(
            Post::deleted_at.is_null()
                & Post::visibility.eq(0)
                & Post::created_at.ge(from)
                & Post::created_at.lt(now),
        )
        .join(Post::author)
        .filter(User::private.eq(false) & User::suspended_at.is_null())
        .select((
            Post::id,
            Post::likes_count,
            dense_rank().over(Window::new().order_by(Post::likes_count.desc())),
        )),
    );
    let rows = ranked
        .filter(LikeRank::rnk.le(3))
        .order_by((LikeRank::rnk.asc(), LikeRank::id.asc()))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|r| json!({"post_id": *r.id.get(), "likes_count": r.likes_count, "rank": r.rnk}))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 19 who_to_follow_counts.

pub async fn s19(db: &Db) -> Value {
    let popular = User::filter(User::followers_count.ge(100) & User::suspended_at.is_null());
    let users = popular.clone().all(db).await.unwrap();
    let ids: Vec<Id<User>> = users.iter().map(|u| u.id).collect();
    let recount: Vec<(Id<User>, i64)> = Follow::filter(
        Follow::followee_id.in_list(ids.iter().copied()) & Follow::status.eq(accepted()),
    )
    .group_by(Follow::followee_id)
    .select((Follow::followee_id, count()))
    .all(db)
    .await
    .unwrap();
    let mismatches = users
        .iter()
        .filter(|u| {
            let n = recount.iter().find(|r| r.0 == u.id).map_or(0, |r| r.1);
            i64::from(u.followers_count) != n
        })
        .count();
    json!({"users": users.len(), "mismatches": mismatches})
}

// ---------------------------------------------------------------------------------------------
// 20 conversation_participants.

pub async fn s20(db: &Db) -> Value {
    let rows: Vec<(String, i64)> =
        Post::filter((Post::id.eq(pid(1)) | Post::root_id.eq(pid(1))) & Post::deleted_at.is_null())
            .join(Post::author)
            .group_by(User::id)
            .select((User::username, count()))
            .order_by((count().desc(), User::id.asc()))
            .all(db)
            .await
            .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|r| json!({"username": r.0, "posts": r.1}))
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------
// 21 bulk_profile_fetch.

pub async fn s21(db: &Db) -> Value {
    async fn count_ids(db: &Db, ids: Vec<i64>) -> i64 {
        let mut n = 0i64;
        for chunk in ids.chunks(30_000) {
            n += User::filter(User::id.in_list(chunk.iter().map(|&i| uid(i))))
                .count(db)
                .await
                .unwrap();
        }
        n
    }
    json!({
        "empty": count_ids(db, vec![]).await,
        "one": count_ids(db, vec![1]).await,
        "huge": count_ids(db, (1..=100_000).collect()).await,
    })
}
