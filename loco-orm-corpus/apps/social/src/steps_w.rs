//! Write steps 22-31 and 36-44 on the typed loco-orm API (decision D587: running the same raw
//! SQL on both sides tests nothing). Behaviour, outputs and final table state are those of the
//! raw reference; see SPEC section 5.
//!
//! Counter columns move with `Model::counters(..)` (no `updated_at`) or, in a bulk `update_all`,
//! with an explicit `updated_at = updated_at` so the managed timestamp is left alone, exactly
//! as the raw `UPDATE` did.

use std::collections::BTreeMap;

use loco_orm::exec::{MultiStatement, Suits};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{alias, correlate_alias, Primary};
use serde_json::{json, Value};

use crate::schema::{
    Block, Follow, Hashtag, Like, Mention, Mute, Notification, Post, PostHashtag, TimelineEntry,
    User,
};

/// A step failure: the CONVENTIONS section 4 label.
pub struct Fail(pub(crate) String);

impl From<loco_orm::Error> for Fail {
    fn from(e: loco_orm::Error) -> Self {
        if std::env::var("CO_DEBUG").is_ok() {
            eprintln!("ERR {e}");
        }
        Fail(e.label().to_string())
    }
}

impl From<&str> for Fail {
    fn from(s: &str) -> Self {
        Fail(s.to_string())
    }
}

/// Run `$body` in a transaction; commit on Ok, roll back on Err(label).
macro_rules! in_tx {
    ($db:expr, $tx:ident => $body:expr) => {{
        let $tx = $db.begin().await.unwrap();
        let r: Result<Value, Fail> = async { $body }.await;
        match r {
            Ok(v) => {
                $tx.commit().await.unwrap();
                v
            }
            Err(Fail(l)) => {
                $tx.rollback().await.unwrap();
                json!({ "error": l })
            }
        }
    }};
}

pub(crate) fn uid(n: i64) -> Id<User> {
    Id::new(n)
}

pub(crate) fn pid(n: i64) -> Id<Post> {
    Id::new(n)
}

/// One second after the (fixed) clock.
fn now1<E: Primary>(e: &E) -> Timestamp {
    e.now() + chrono::Duration::seconds(1)
}

pub(crate) async fn notify<E: Primary>(
    e: &E,
    to: i64,
    actor: i64,
    kind: &str,
    post: Option<i64>,
) -> Result<(), Fail> {
    if to == actor {
        return Ok(());
    }
    let mut n = Notification::new()
        .set(Notification::recipient_id, uid(to))
        .set(Notification::actor_id, uid(actor))
        .set(Notification::kind, kind);
    if let Some(p) = post {
        n = n.set(Notification::post_id, pid(p));
    }
    n.insert().on(e).await?;
    Ok(())
}

/// SPEC 5.2 fan-out for one post: the author's own entry, then accepted followers. Returns the
/// number of follower entries.
async fn fanout<E: Primary>(e: &E, post: i64, author: i64, vis: i64) -> Result<i64, Fail> {
    TimelineEntry::new()
        .set(TimelineEntry::user_id, uid(author))
        .set(TimelineEntry::post_id, pid(post))
        .set(TimelineEntry::author_id, uid(author))
        .insert()
        .on(e)
        .await?;
    let blocked = Block::query().correlate::<Follow>().filter(
        (Block::blocker_id.eq(Follow::follower_id) & Block::blocked_id.eq(uid(author)))
            | (Block::blocker_id.eq(uid(author)) & Block::blocked_id.eq(Follow::follower_id)),
    );
    let mut followers = Follow::filter(
        Follow::followee_id.eq(uid(author)) & Follow::status.eq("accepted") & not_exists(blocked),
    );
    if vis == 2 {
        let mentioned = Mention::query()
            .correlate::<Follow>()
            .filter(Mention::post_id.eq(pid(post)) & Mention::user_id.eq(Follow::follower_id));
        followers = followers.filter(exists(mentioned));
    }
    let n = TimelineEntry::insert_select(
        (
            TimelineEntry::user_id,
            TimelineEntry::post_id,
            TimelineEntry::author_id,
            TimelineEntry::created_at,
        ),
        followers.select((
            Follow::follower_id,
            val(pid(post)),
            val(uid(author)),
            val(e.now()),
        )),
    )
    .run()
    .on(e)
    .await?;
    Ok(n as i64)
}

pub(crate) async fn bump_follow_counters<E: Primary>(e: &E, a: i64, b: i64) -> Result<(), Fail> {
    // a follows b; lower user id first
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    for id in [lo, hi] {
        if id == a {
            User::counters([uid(id)])
                .add(User::following_count, 1)
                .update()
                .on(e)
                .await?;
        } else {
            User::counters([uid(id)])
                .add(User::followers_count, 1)
                .update()
                .on(e)
                .await?;
        }
    }
    Ok(())
}

/// Visibility rule V (SPEC 2.12) for posts, for viewer `v`.
fn vis(v: i64) -> Cond<Post> {
    let suspended = User::query()
        .correlate::<Post>()
        .filter(User::id.eq(Post::author_id) & User::suspended_at.is_not_null());
    let blocked = Block::query().correlate::<Post>().filter(
        (Block::blocker_id.eq(uid(v)) & Block::blocked_id.eq(Post::author_id))
            | (Block::blocker_id.eq(Post::author_id) & Block::blocked_id.eq(uid(v))),
    );
    let private = User::query()
        .correlate::<Post>()
        .filter(User::id.eq(Post::author_id) & User::private.eq(true));
    let follows = Follow::query().correlate::<Post>().filter(
        Follow::follower_id.eq(uid(v))
            & Follow::followee_id.eq(Post::author_id)
            & Follow::status.eq("accepted"),
    );
    let mentioned = Mention::query()
        .correlate::<Post>()
        .filter(Mention::post_id.eq(Post::id) & Mention::user_id.eq(uid(v)));
    Post::deleted_at.is_null()
        & not_exists(suspended)
        & not_exists(blocked)
        & ((Post::visibility.eq(0) & not_exists(private))
            | Post::author_id.eq(uid(v))
            | (Post::visibility.in_list([0, 1]) & exists(follows))
            | exists(mentioned))
}

/// Returns (status, timeline entries added).
async fn follow<E: Primary + Suits<MultiStatement>>(
    e: &E,
    a: i64,
    b: i64,
) -> Result<(String, i64), Fail> {
    let blocked = Block::filter(
        (Block::blocker_id.eq(uid(a)) & Block::blocked_id.eq(uid(b)))
            | (Block::blocker_id.eq(uid(b)) & Block::blocked_id.eq(uid(a))),
    )
    .exists()
    .on(e)
    .await?;
    if blocked {
        return Err("forbidden".into());
    }
    let target = User::find(uid(b)).on(e).await?;
    if target.private {
        Follow::new()
            .set(Follow::follower_id, uid(a))
            .set(Follow::followee_id, uid(b))
            .set(Follow::status, "pending")
            .create()
            .on(e)
            .await?;
        notify(e, b, a, "follow_request", None).await?;
        return Ok(("pending".into(), 0));
    }
    Follow::new()
        .set(Follow::follower_id, uid(a))
        .set(Follow::followee_id, uid(b))
        .set(Follow::status, "accepted")
        .set(Follow::accepted_at, e.now())
        .create()
        .on(e)
        .await?;
    bump_follow_counters(e, a, b).await?;
    notify(e, b, a, "follow", None).await?;
    // The newest 20 posts of `b` that `a` may see (V plus the repost rule: the reposted post
    // must be visible too, read as an uncorrelated subquery over `posts`), skipping entries the
    // timeline already holds.
    let reposted_visible = Post::repost_of_id.in_query(Post::filter(vis(a)).select(Post::id));
    let added = TimelineEntry::insert_select(
        (
            TimelineEntry::user_id,
            TimelineEntry::post_id,
            TimelineEntry::author_id,
            TimelineEntry::created_at,
        ),
        Post::filter(
            Post::author_id.eq(uid(b)) & vis(a) & (Post::repost_of_id.is_null() | reposted_visible),
        )
        .order((Post::created_at.desc(), Post::id.desc()))
        .limit(20)
        .select((val(uid(a)), Post::id, Post::author_id, Post::created_at)),
    )
    .on_conflict_ignore()
    .run()
    .on(e)
    .await?;
    Ok(("accepted".into(), added as i64))
}

async fn accept_follow<E: Primary>(e: &E, a: i64, b: i64) -> Result<(), Fail> {
    Follow::filter(
        Follow::follower_id.eq(uid(a))
            & Follow::followee_id.eq(uid(b))
            & Follow::status.eq("pending"),
    )
    .change()
    .set(Follow::status, "accepted")
    .set(Follow::accepted_at, now1(e))
    .update_all()
    .on(e)
    .await?;
    bump_follow_counters(e, a, b).await?;
    notify(e, a, b, "follow", None).await
}

async fn followers_of(_db: &Db, id: i64) -> i64 {
    i64::from(User::find(uid(id)).await.unwrap().followers_count)
}

async fn status_of(_db: &Db, a: i64, b: i64) -> String {
    Follow::filter(Follow::follower_id.eq(uid(a)) & Follow::followee_id.eq(uid(b)))
        .first()
        .await
        .unwrap()
        .unwrap()
        .status
}

/// 22 follow_public.
pub async fn s22(db: &Db) -> Value {
    let mut r = in_tx!(db, tx => {
        let (status, added) = follow(&tx, 5, 4).await?;
        Ok(json!({"status": status, "timeline_added": added}))
    });
    r["followers_count"] = json!(followers_of(db, 4).await);
    r
}

/// 23 follow_private_then_accept.
pub async fn s23(db: &Db) -> Value {
    in_tx!(db, tx => { follow(&tx, 7, 3).await?; Ok(json!(null)) });
    let after_request =
        json!({"status": status_of(db, 7, 3).await, "followers_count": followers_of(db, 3).await});
    in_tx!(db, tx => { accept_follow(&tx, 7, 3).await?; Ok(json!(null)) });
    let after_accept =
        json!({"status": status_of(db, 7, 3).await, "followers_count": followers_of(db, 3).await});
    json!({"after_request": after_request, "after_accept": after_accept})
}

/// 24 follow_blocked_rejected.
pub async fn s24(db: &Db) -> Value {
    in_tx!(db, tx => { follow(&tx, 5, 3).await?; Ok(json!(null)) })
}

/// 25 follow_self_rejected: created directly, no application validation.
pub async fn s25(db: &Db) -> Value {
    in_tx!(db, tx => {
        Follow::new()
            .set(Follow::follower_id, uid(1))
            .set(Follow::followee_id, uid(1))
            .set(Follow::status, "accepted")
            .set(Follow::accepted_at, tx.now())
            .create().on(&tx)
            .await?;
        Ok(json!(null))
    })
}

/// Either direction between `a` and `b`.
fn pair(a: i64, b: i64) -> Cond<Follow> {
    (Follow::follower_id.eq(uid(a)) & Follow::followee_id.eq(uid(b)))
        | (Follow::follower_id.eq(uid(b)) & Follow::followee_id.eq(uid(a)))
}

/// 26 block_cascade.
pub async fn s26(db: &Db) -> Value {
    let (a, b) = (1, 2);
    in_tx!(db, tx => {
        Block::new().set(Block::blocker_id, uid(a)).set(Block::blocked_id, uid(b)).insert().on(&tx).await?;
        let accepted = || Follow::status.eq("accepted") & pair(a, b);
        User::filter(User::id.in_query(Follow::filter(accepted()).select(Follow::follower_id)))
            .change()
            .set(User::following_count, User::following_count - 1)
            .set(User::updated_at, User::updated_at)
            .update_all().on(&tx)
            .await?;
        User::filter(User::id.in_query(Follow::filter(accepted()).select(Follow::followee_id)))
            .change()
            .set(User::followers_count, User::followers_count - 1)
            .set(User::updated_at, User::updated_at)
            .update_all().on(&tx)
            .await?;
        let follows_removed = Follow::filter(pair(a, b)).delete_all().on(&tx).await?;
        let between = (Like::user_id.eq(uid(a)) & Like::post_id.in_query(Post::filter(Post::author_id.eq(uid(b))).select(Post::id)))
            | (Like::user_id.eq(uid(b)) & Like::post_id.in_query(Post::filter(Post::author_id.eq(uid(a))).select(Post::id)));
        let mut per_post: BTreeMap<i64, i64> = BTreeMap::new();
        for p in Like::filter(between.clone()).select(Like::post_id).all().on(&tx).await? {
            *per_post.entry(*p.get()).or_default() += 1;
        }
        for (p, n) in per_post {
            Post::counters([pid(p)]).add(Post::likes_count, -n).update().on(&tx).await?;
        }
        let likes_removed = Like::filter(between).delete_all().on(&tx).await?;
        let timeline_removed = TimelineEntry::filter(
            (TimelineEntry::user_id.eq(uid(a)) & TimelineEntry::author_id.eq(uid(b)))
                | (TimelineEntry::user_id.eq(uid(b)) & TimelineEntry::author_id.eq(uid(a))),
        )
        .delete_all().on(&tx)
        .await?;
        Ok(json!({"follows_removed": follows_removed, "likes_removed": likes_removed, "timeline_removed": timeline_removed}))
    })
}

/// Make sure the tag exists and bump its counter; returns its id.
async fn count_tag<E: Primary>(e: &E, tag: &str) -> Result<Id<Hashtag>, Fail> {
    let h = Hashtag::upsert(
        Hashtag::new()
            .set(Hashtag::name, tag)
            .set(Hashtag::posts_count, 1),
    )
    .on_conflict(Hashtag::name)
    .set(Hashtag::posts_count, Hashtag::posts_count + 1)
    .returning()
    .on(e)
    .await?
    .ok_or("not_found")?;
    Ok(h.id)
}

/// Create a post, reply or repost (SPEC 27/29/30). Returns the step-visible facts.
async fn create_post<E: Primary>(
    e: &E,
    author: i64,
    body: Option<&str>,
    reply_to: Option<i64>,
    repost_of: Option<i64>,
    vis: i64,
) -> Result<Value, Fail> {
    if body.is_some_and(|b| b.chars().count() > 500) {
        return Err("validation".into());
    }
    let parent = match reply_to {
        Some(p) => Some(
            Post::filter(Post::id.eq(pid(p)))
                .first()
                .on(e)
                .await?
                .ok_or("not_found")?,
        ),
        None => None,
    };
    let root = parent.as_ref().map(|p| p.root_id.unwrap_or(p.id));
    let post = Post::new()
        .set(Post::author_id, uid(author))
        .set(Post::visibility, vis as i16)
        .set(Post::likes_count, 0)
        .set(Post::replies_count, 0)
        .set(Post::reposts_count, 0)
        .set(Post::body, body.map(str::to_string))
        .set(Post::reply_to_id, parent.as_ref().map(|p| p.id))
        .set(Post::root_id, root)
        .set(Post::repost_of_id, repost_of.map(pid))
        .create()
        .on(e)
        .await?;
    let pidv = *post.id.get();
    let (tags, names) = body.map_or((vec![], vec![]), crate::r#gen::parse);
    for t in &tags {
        let hid = count_tag(e, t).await?;
        PostHashtag::new()
            .set(PostHashtag::post_id, post.id)
            .set(PostHashtag::hashtag_id, hid)
            .insert()
            .on(e)
            .await?;
    }
    let mut mentioned = Vec::new();
    for n in &names {
        let u = User::filter(lower(User::username).eq(n.clone()))
            .first()
            .on(e)
            .await?;
        if let Some(u) = u {
            if u.id == uid(author) {
                continue;
            }
            Mention::new()
                .set(Mention::post_id, post.id)
                .set(Mention::user_id, u.id)
                .insert()
                .on(e)
                .await?;
            notify(e, *u.id.get(), author, "mention", Some(pidv)).await?;
            mentioned.push(u.username);
        }
    }
    User::counters([uid(author)])
        .add(User::posts_count, 1)
        .update()
        .on(e)
        .await?;
    if let Some(p) = &parent {
        Post::counters([p.id])
            .add(Post::replies_count, 1)
            .update()
            .on(e)
            .await?;
        notify(e, *p.author_id.get(), author, "reply", Some(pidv)).await?;
    }
    if let Some(r) = repost_of {
        Post::counters([pid(r)])
            .add(Post::reposts_count, 1)
            .update()
            .on(e)
            .await?;
        let original = Post::find(pid(r)).on(e).await?;
        notify(e, *original.author_id.get(), author, "repost", Some(r)).await?;
    }
    let fan = fanout(e, pidv, author, vis).await?;
    Ok(
        json!({"post_id": pidv, "root_id": root.map(|r| *r.get()), "hashtags": tags, "mentions": mentioned, "fanout": fan}),
    )
}

/// 27 create_post.
pub async fn s27(db: &Db) -> Value {
    in_tx!(db, tx => {
        let r = create_post(&tx, 2, Some("Shipping #Rust today with @alice and @Dave #rust #NewTag"), None, None, 0).await?;
        Ok(json!({"post_id": r["post_id"], "hashtags": r["hashtags"], "mentions": r["mentions"], "fanout": r["fanout"]}))
    })
}

/// 28 create_post_too_long.
pub async fn s28(db: &Db) -> Value {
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

async fn post_row(_db: &Db, id: i64) -> Post {
    Post::find(pid(id)).await.unwrap()
}

async fn posts_count_of(_db: &Db, id: i64) -> i64 {
    i64::from(User::find(uid(id)).await.unwrap().posts_count)
}

/// 29 reply.
pub async fn s29(db: &Db) -> Value {
    let mut r = in_tx!(db, tx => {
        let r = create_post(&tx, 4, Some("Agreed @Bob_99"), Some(2), None, 0).await?;
        Ok(json!({"post_id": r["post_id"], "root_id": r["root_id"]}))
    });
    r["parent_replies_count"] = json!(post_row(db, 2).await.replies_count);
    r
}

async fn rc1(db: &Db) -> i64 {
    i64::from(post_row(db, 1).await.reposts_count)
}

/// 30 repost_and_undo.
pub async fn s30(db: &Db) -> Value {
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
        let repost = Post::filter(Post::author_id.eq(uid(4)) & Post::repost_of_id.eq(pid(1)))
            .first().on(&tx)
            .await?
            .ok_or("not_found")?;
        repost.destroy().on(&tx).await?;
        Post::counters([pid(1)]).add(Post::reposts_count, -1).update().on(&tx).await?;
        User::counters([uid(4)]).add(User::posts_count, -1).update().on(&tx).await?;
        Ok(json!(null))
    });
    json!({"first": first, "second": second,
           "after_undo": {"reposts_count": rc1(db).await, "posts_count": posts_count_of(db, 4).await}})
}

/// 31 like_idempotent.
pub async fn s31(db: &Db) -> Value {
    let mut outs = Vec::new();
    for _ in 0..2 {
        let o = in_tx!(db, tx => {
            let inserted = Like::upsert(Like::new().set(Like::user_id, uid(7)).set(Like::post_id, pid(6)))
                .on_conflict((Like::user_id, Like::post_id))
                .ignore()
                .run().on(&tx)
                .await?;
            if inserted == 0 {
                Ok(json!("exists"))
            } else {
                Post::counters([pid(6)]).add(Post::likes_count, 1).update().on(&tx).await?;
                let post = Post::find(pid(6)).on(&tx).await?;
                notify(&tx, *post.author_id.get(), 7, "like", Some(6)).await?;
                Ok(json!("created"))
            }
        });
        outs.push(o);
    }
    json!({"first": outs[0], "second": outs[1], "likes_count": post_row(db, 6).await.likes_count})
}

/// 36 delete_post_tombstone.
pub async fn s36(db: &Db) -> Value {
    in_tx!(db, tx => {
        let post = Post::find(pid(1)).on(&tx).await?;
        let tags = PostHashtag::filter(PostHashtag::post_id.eq(pid(1)));
        let detached = tags.clone().count().on(&tx).await?;
        Hashtag::filter(Hashtag::id.in_query(tags.clone().select(PostHashtag::hashtag_id)))
            .change()
            .set(Hashtag::posts_count, Hashtag::posts_count - 1)
            .update_all().on(&tx)
            .await?;
        tags.delete_all().on(&tx).await?;
        Mention::filter(Mention::post_id.eq(pid(1))).delete_all().on(&tx).await?;
        let (author, parent) = (post.author_id, post.reply_to_id);
        let now = tx.now();
        post.change().set(Post::body, None::<String>).set(Post::deleted_at, now).update().on(&tx).await?;
        User::counters([author]).add(User::posts_count, -1).update().on(&tx).await?;
        if let Some(p) = parent {
            Post::counters([p]).add(Post::replies_count, -1).update().on(&tx).await?;
        }
        let removed = TimelineEntry::filter(TimelineEntry::post_id.eq(pid(1))).delete_all().on(&tx).await?;
        Ok(json!({"hashtags_detached": detached, "timeline_removed": removed}))
    })
}

/// 37 hard_delete_user.
pub async fn s37(db: &Db) -> Value {
    in_tx!(db, tx => {
        let two = uid(2);
        let posts_deleted = Post::filter(Post::author_id.eq(two)).count().on(&tx).await?;
        let follows_deleted = Follow::filter(Follow::follower_id.eq(two) | Follow::followee_id.eq(two)).count().on(&tx).await?;
        let likes_deleted = Like::filter(Like::user_id.eq(two)).count().on(&tx).await?;
        User::filter(User::id.in_query(Follow::filter(Follow::follower_id.eq(two) & Follow::status.eq("accepted")).select(Follow::followee_id)))
            .change().set(User::followers_count, User::followers_count - 1).set(User::updated_at, User::updated_at)
            .update_all().on(&tx).await?;
        User::filter(User::id.in_query(Follow::filter(Follow::followee_id.eq(two) & Follow::status.eq("accepted")).select(Follow::follower_id)))
            .change().set(User::following_count, User::following_count - 1).set(User::updated_at, User::updated_at)
            .update_all().on(&tx).await?;
        Post::filter(Post::id.in_query(Like::filter(Like::user_id.eq(two)).select(Like::post_id)))
            .change().set(Post::likes_count, Post::likes_count - 1).set(Post::updated_at, Post::updated_at)
            .update_all().on(&tx).await?;
        // Replies and reposts by user 2 per parent/original: correlated self-counts (D929).
        let replies = correlate_alias::<Child, Post>()
            .filter(Child::col(Post::reply_to_id).eq(Post::id) & Child::col(Post::author_id).eq(two) & Child::col(Post::deleted_at).is_null())
            .scalar(count());
        let reposts = correlate_alias::<Child, Post>()
            .filter(Child::col(Post::repost_of_id).eq(Post::id) & Child::col(Post::author_id).eq(two))
            .scalar(count());
        Post::query().all_rows().change()
            .set(Post::replies_count, Post::replies_count - cast::<i32, _>(coalesce(replies, 0i64)))
            .set(Post::reposts_count, Post::reposts_count - cast::<i32, _>(coalesce(reposts, 0i64)))
            .set(Post::updated_at, Post::updated_at)
            .update_all().on(&tx).await?;
        // Hashtag uses and the author counts below are correlated COUNTs (D947).
        let twos = || Post::filter(Post::author_id.eq(two)).select(Post::id);
        let uses = PostHashtag::query().correlate::<Hashtag>()
            .filter(PostHashtag::hashtag_id.eq(Hashtag::id) & PostHashtag::post_id.in_query(twos())).scalar(count());
        Hashtag::query().all_rows().change()
            .set(Hashtag::posts_count, Hashtag::posts_count - cast::<i32, _>(coalesce(uses, 0i64)))
            .update_all().on(&tx).await?;
        // Reposts by others of user 2's posts (not tombstoned) cost their authors a post.
        let others = PostChild::query().correlate::<User>().filter(
            PostChild::author_id.eq(User::id)
                & PostChild::author_id.ne(two)
                & PostChild::deleted_at.is_null()
                & PostChild::repost_of_id.in_query(twos()),
        ).scalar(count());
        User::query().all_rows().change()
            .set(User::posts_count, User::posts_count - cast::<i32, _>(coalesce(others, 0i64)))
            .set(User::updated_at, User::updated_at)
            .update_all().on(&tx).await?;
        User::filter(User::id.eq(two)).delete_all().on(&tx).await?;
        Ok(json!({"posts_deleted": posts_deleted, "follows_deleted": follows_deleted, "likes_deleted": likes_deleted}))
    })
}

/// 38 mark_notifications_read.
pub async fn s38(db: &Db) -> Value {
    in_tx!(db, tx => {
        let top = Notification::filter(Notification::recipient_id.eq(uid(1)))
            .order(Notification::id.desc())
            .first().on(&tx)
            .await?
            .map_or(0, |n| *n.id.get());
        let n = Notification::filter(
            Notification::recipient_id.eq(uid(1))
                & Notification::read_at.is_null()
                & Notification::id.le(Id::new(top)),
        )
        .change()
        .set(Notification::read_at, tx.now())
        .update_all().on(&tx)
        .await?;
        let left = Notification::filter(Notification::recipient_id.eq(uid(1)) & Notification::read_at.is_null()).count().on(&tx).await?;
        Ok(json!({"updated": n, "unread_after": left}))
    })
}

/// 39 expire_mutes.
pub async fn s39(db: &Db) -> Value {
    in_tx!(db, tx => {
        let n = Mute::filter(Mute::expires_at.is_not_null() & Mute::expires_at.le(tx.now())).delete_all().on(&tx).await?;
        Ok(json!({"deleted": n}))
    })
}

type Counters = (i32, i32, i32, i32);

async fn user_snapshot(_db: &Db) -> Vec<(i64, Counters)> {
    User::query()
        .order(User::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|u| {
            (
                *u.id.get(),
                (0, u.followers_count, u.following_count, u.posts_count),
            )
        })
        .collect()
}

async fn post_snapshot(_db: &Db) -> Vec<(i64, Counters)> {
    Post::query()
        .order(Post::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|p| {
            (
                *p.id.get(),
                (0, p.likes_count, p.replies_count, p.reposts_count),
            )
        })
        .collect()
}

/// 40 counter_rebuild.
///
/// GAP(social.40): a correlated scalar subquery in `update_all().set(..)` (`Select::scalar` reads
/// nothing from the enclosing query, `Correlated` has no `select`). The group counts are read
/// typed and Rust-side, then every row is rewritten by a typed update.
pub async fn s40(db: &Db) -> Value {
    let (u0, p0) = (user_snapshot(db).await, post_snapshot(db).await);
    in_tx!(db, tx => {
        // One UPDATE per table; every counter is a correlated COUNT(*) (D947).
        let followers = Follow::query().correlate::<User>()
            .filter(Follow::followee_id.eq(User::id) & Follow::status.eq("accepted")).scalar(count());
        let following = Follow::query().correlate::<User>()
            .filter(Follow::follower_id.eq(User::id) & Follow::status.eq("accepted")).scalar(count());
        let posts = Post::query().correlate::<User>()
            .filter(Post::author_id.eq(User::id) & Post::deleted_at.is_null()).scalar(count());
        User::query().all_rows().change()
            .set(User::followers_count, cast::<i32, _>(coalesce(followers, 0i64)))
            .set(User::following_count, cast::<i32, _>(coalesce(following, 0i64)))
            .set(User::posts_count, cast::<i32, _>(coalesce(posts, 0i64)))
            .set(User::updated_at, User::updated_at)
            .update_all().on(&tx).await?;
        // likes, replies and reposts: one UPDATE, each a correlated COUNT (D947). replies and
        // reposts read `posts` against itself, so the inner side goes through the `Child` alias (D928).
        let replies = correlate_alias::<Child, Post>()
            .filter(Child::col(Post::reply_to_id).eq(Post::id) & Child::col(Post::deleted_at).is_null())
            .scalar(count());
        let reposts = correlate_alias::<Child, Post>()
            .filter(Child::col(Post::repost_of_id).eq(Post::id))
            .scalar(count());
        Post::query().all_rows().change()
            .set(Post::likes_count, cast::<i32, _>(coalesce(
                Like::query().correlate::<Post>().filter(Like::post_id.eq(Post::id)).scalar(count()), 0i64)))
            .set(Post::replies_count, cast::<i32, _>(coalesce(replies, 0i64)))
            .set(Post::reposts_count, cast::<i32, _>(coalesce(reposts, 0i64)))
            .set(Post::updated_at, Post::updated_at)
            .update_all().on(&tx).await?;
        Ok(json!(null))
    });
    let (u1, p1) = (user_snapshot(db).await, post_snapshot(db).await);
    let changed = |a: &[(i64, Counters)], b: &[(i64, Counters)]| {
        a.iter().zip(b).filter(|(x, y)| x != y).count()
    };
    json!({"users_changed": changed(&u0, &u1), "posts_changed": changed(&p0, &p1)})
}

/// Timeline rows ranked per user, newest first (CTE for step 41).
#[model(table_name = "ranked_timeline", primary_key = (user_id, post_id))]
pub struct RankedTimeline {
    pub user_id: Id<User>,
    pub post_id: Id<Post>,
    pub rn: i64,
}

/// The `posts` table read as the child side of a self-correlated count (step 40's reply and
/// repost counters), so the subquery's columns and the outer `Post` stay distinct in scope.
#[model(table_name = "posts")]
pub struct PostChild {
    pub id: Id<PostChild>,
    pub author_id: Id<User>,
    pub reply_to_id: Option<Id<Post>>,
    pub repost_of_id: Option<Id<Post>>,
    pub deleted_at: Option<Timestamp>,
}

alias!(Child = Post as "child");

/// 41 trim_timelines. Rails refuses `delete_all` on a relation with a CTE ("delete_all doesn't
/// support with"), so the recorded reference writes this statement as raw SQL, and so does this
/// step: the typed `with_cte(..).delete_all` answers `Error::Unsupported` on both dialects, as Rails does.
pub async fn s41(db: &Db) -> Value {
    in_tx!(db, tx => {
        let n = raw::execute(
            "DELETE FROM timeline_entries WHERE (user_id, post_id) IN \
             (SELECT user_id, post_id FROM (SELECT user_id, post_id, ROW_NUMBER() OVER \
             (PARTITION BY user_id ORDER BY created_at DESC, post_id DESC) AS rn \
             FROM timeline_entries) AS ranked WHERE rn > 800)",
        )
        .run().on(&tx)
        .await?;
        Ok(json!({"deleted": n}))
    })
}

/// 42 timeline_backfill_insert_select.
pub async fn s42(db: &Db) -> Value {
    in_tx!(db, tx => {
        let cleared = TimelineEntry::filter(TimelineEntry::user_id.eq(uid(9))).delete_all().on(&tx).await?;
        let follows = Follow::query().correlate::<Post>().filter(
            Follow::follower_id.eq(uid(9)) & Follow::followee_id.eq(Post::author_id) & Follow::status.eq("accepted"),
        );
        let blocks = Block::query().correlate::<Post>().filter(
            (Block::blocker_id.eq(uid(9)) & Block::blocked_id.eq(Post::author_id))
                | (Block::blocker_id.eq(Post::author_id) & Block::blocked_id.eq(uid(9))),
        );
        let mentioned = Mention::query().correlate::<Post>().filter(Mention::post_id.eq(Post::id) & Mention::user_id.eq(uid(9)));
        TimelineEntry::insert_select(
            (TimelineEntry::user_id, TimelineEntry::post_id, TimelineEntry::author_id, TimelineEntry::created_at),
            Post::filter(
                Post::deleted_at.is_null()
                    & (Post::author_id.eq(uid(9))
                        | (exists(follows)
                            & not_exists(blocks)
                            & (Post::visibility.ne(2) | exists(mentioned)))),
            )
            .order((Post::created_at.desc(), Post::id.desc()))
            .limit(800)
            .select((val(uid(9)), Post::id, Post::author_id, Post::created_at)),
        )
        .run().on(&tx)
        .await?;
        let inserted = TimelineEntry::filter(TimelineEntry::user_id.eq(uid(9))).count().on(&tx).await?;
        Ok(json!({"cleared": cleared, "inserted": inserted}))
    })
}

/// Edit one post inside the 24h window and reconcile hashtags and mentions.
async fn edit_post<E: Primary>(e: &E, editor: i64, post: i64, body: &str) -> Result<Value, Fail> {
    let p = Post::filter(Post::id.eq(pid(post)))
        .first()
        .on(e)
        .await?
        .ok_or("not_found")?;
    if p.created_at < e.now() - chrono::Duration::hours(24) {
        return Err("forbidden".into());
    }
    Post::filter(Post::id.eq(p.id))
        .change()
        .set(Post::body, Some(body.to_string()))
        .set(Post::edited_at, Some(e.now()))
        .set(Post::updated_at, e.now())
        .update_all()
        .on(e)
        .await?;
    let (tags, names) = crate::r#gen::parse(body);
    let mut old_tags: Vec<Hashtag> = Hashtag::filter(Hashtag::id.in_query(
        PostHashtag::filter(PostHashtag::post_id.eq(p.id)).select(PostHashtag::hashtag_id),
    ))
    .order(Hashtag::name)
    .all()
    .on(e)
    .await?;
    old_tags.sort_by(|a, b| a.name.cmp(&b.name));
    for h in &old_tags {
        if !tags.contains(&h.name) {
            Hashtag::counters([h.id])
                .add(Hashtag::posts_count, -1)
                .update()
                .on(e)
                .await?;
            PostHashtag::filter(PostHashtag::post_id.eq(p.id) & PostHashtag::hashtag_id.eq(h.id))
                .delete_all()
                .on(e)
                .await?;
        }
    }
    for t in &tags {
        if old_tags.iter().any(|h| &h.name == t) {
            continue;
        }
        let hid = count_tag(e, t).await?;
        PostHashtag::new()
            .set(PostHashtag::post_id, p.id)
            .set(PostHashtag::hashtag_id, hid)
            .insert()
            .on(e)
            .await?;
    }
    let mut keep = Vec::new();
    for n in &names {
        if let Some(u) = User::filter(lower(User::username).eq(n.clone()))
            .first()
            .on(e)
            .await?
            && u.id != p.author_id
        {
            keep.push(u.id);
        }
    }
    let old: Vec<Id<User>> = Mention::filter(Mention::post_id.eq(p.id))
        .select(Mention::user_id)
        .all()
        .on(e)
        .await?;
    for u in &old {
        if !keep.contains(u) {
            Mention::filter(Mention::post_id.eq(p.id) & Mention::user_id.eq(*u))
                .delete_all()
                .on(e)
                .await?;
        }
    }
    for u in &keep {
        if old.contains(u) {
            continue;
        }
        Mention::new()
            .set(Mention::post_id, p.id)
            .set(Mention::user_id, *u)
            .insert()
            .on(e)
            .await?;
        notify(e, *u.get(), editor, "mention", Some(post)).await?;
    }
    let mut ms: Vec<String> = User::filter(
        User::id.in_query(Mention::filter(Mention::post_id.eq(p.id)).select(Mention::user_id)),
    )
    .all()
    .on(e)
    .await?
    .into_iter()
    .map(|u| u.username)
    .collect();
    ms.sort();
    Ok(json!({"mentions": ms}))
}

/// 43 edit_post_window.
pub async fn s43(db: &Db) -> Value {
    let body = "Only for @dave and @carol";
    let p9 = in_tx!(db, tx => edit_post(&tx, 1, 9, body).await);
    let p1 = in_tx!(db, tx => edit_post(&tx, 1, 1, body).await);
    json!({"post_9": p9, "post_1": p1})
}

/// 44 suspend_user.
pub async fn s44(db: &Db) -> Value {
    in_tx!(db, tx => {
        User::filter(User::id.eq(uid(4))).change().set(User::suspended_at, Some(tx.now())).set(User::updated_at, tx.now()).update_all().on(&tx).await?;
        let n = TimelineEntry::filter(TimelineEntry::author_id.eq(uid(4)) & TimelineEntry::user_id.ne(uid(4)))
            .delete_all().on(&tx)
            .await?;
        Ok(json!({"timeline_removed": n}))
    })
}
