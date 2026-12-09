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
    ("01", |db| Box::pin(crate::steps_r::s01(db))),
    ("02", |db| Box::pin(crate::steps_r::s02(db))),
    ("03", |db| Box::pin(crate::steps_r::s03(db))),
    ("04", |db| Box::pin(crate::steps_r::s04(db))),
    ("05", |db| Box::pin(crate::steps_r::s05(db))),
    ("06", |db| Box::pin(crate::steps_r::s06(db))),
    ("07", |db| Box::pin(crate::steps_r::s07(db))),
    ("08", |db| Box::pin(crate::steps_r::s08(db))),
    ("09", |db| Box::pin(crate::steps_r::s09(db))),
    ("10", |db| Box::pin(crate::steps_r::s10(db))),
    ("11", |db| Box::pin(crate::steps_r::s11(db))),
    ("12", |db| Box::pin(crate::steps_r::s12(db))),
    ("13", |db| Box::pin(crate::steps_r::s13(db))),
    ("14", |db| Box::pin(crate::steps_r::s14(db))),
    ("15", |db| Box::pin(crate::steps_r::s15(db))),
    ("16", |db| Box::pin(crate::steps_r::s16(db))),
    ("17", |db| Box::pin(crate::steps_r::s17(db))),
    ("18", |db| Box::pin(crate::steps_r::s18(db))),
    ("19", |db| Box::pin(crate::steps_r::s19(db))),
    ("20", |db| Box::pin(crate::steps_r::s20(db))),
    ("21", |db| Box::pin(crate::steps_r::s21(db))),
    ("22", |db| Box::pin(crate::steps_w::s22(db))),
    ("23", |db| Box::pin(crate::steps_w::s23(db))),
    ("24", |db| Box::pin(crate::steps_w::s24(db))),
    ("25", |db| Box::pin(crate::steps_w::s25(db))),
    ("26", |db| Box::pin(crate::steps_w::s26(db))),
    ("27", |db| Box::pin(crate::steps_w::s27(db))),
    ("28", |db| Box::pin(crate::steps_w::s28(db))),
    ("29", |db| Box::pin(crate::steps_w::s29(db))),
    ("30", |db| Box::pin(crate::steps_w::s30(db))),
    ("31", |db| Box::pin(crate::steps_w::s31(db))),
    ("36", |db| Box::pin(crate::steps_w::s36(db))),
    ("37", |db| Box::pin(crate::steps_w::s37(db))),
    ("38", |db| Box::pin(crate::steps_w::s38(db))),
    ("39", |db| Box::pin(crate::steps_w::s39(db))),
    ("40", |db| Box::pin(crate::steps_w::s40(db))),
    ("41", |db| Box::pin(crate::steps_w::s41(db))),
    ("42", |db| Box::pin(crate::steps_w::s42(db))),
    ("43", |db| Box::pin(crate::steps_w::s43(db))),
    ("32", |db| Box::pin(crate::steps_c::s32(db))),
    ("33", |db| Box::pin(crate::steps_c::s33(db))),
    ("34", |db| Box::pin(crate::steps_c::s34(db))),
    ("44", |db| Box::pin(crate::steps_w::s44(db))),
    ("45", |db| Box::pin(crate::steps_c::s45(db))),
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

fn cursor_json(c: &Option<(String, i64)>) -> Value {
    match c {
        None => Value::Null,
        Some((t, id)) => json!({"created_at": format!("{}Z", t.replace(' ', "T")), "post_id": id}),
    }
}

/// Thread tree rows: `(id, reply_to_id, visible, username, body, created_at)`.

const VIEWER: i64 = 1;
