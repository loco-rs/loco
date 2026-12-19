//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::r#gen::{a, u};
use crate::schema::{
    Attachment, Conversation, Device, Membership, Mention, Message, MessageEdit, Reaction, User,
    Workspace,
};

/// The database url, for the steps that open a pool of their own (M42).
pub static DB_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("M01", |db| Box::pin(m01(db))),
    ("M02", |db| Box::pin(m02(db))),
    ("M03", |db| Box::pin(m03(db))),
    ("M04", |db| Box::pin(m04(db))),
    ("M05", |db| Box::pin(m05(db))),
    ("M06", |db| Box::pin(m06(db))),
    ("M07", |db| Box::pin(m07(db))),
    ("M08", |db| Box::pin(m08(db))),
    ("M09", |db| Box::pin(m09(db))),
    ("M10", |db| Box::pin(m10(db))),
    ("M11", |db| Box::pin(m11(db))),
    ("M12", |db| Box::pin(m12(db))),
    ("M13", |db| Box::pin(m13(db))),
    ("M14", |db| Box::pin(m14(db))),
    ("M15", |db| Box::pin(m15(db))),
    ("M16", |db| Box::pin(m16(db))),
    ("M17", |db| Box::pin(m17(db))),
    ("M18", |db| Box::pin(m18(db))),
    ("M19", |db| Box::pin(m19(db))),
    ("M20", |db| Box::pin(m20(db))),
    ("M21", |db| Box::pin(m21(db))),
    ("M22", |db| Box::pin(m22(db))),
    ("M23", |db| Box::pin(m23(db))),
    ("M24", |db| Box::pin(m24(db))),
    ("M25", |db| Box::pin(m25(db))),
    ("M26", |db| Box::pin(m26(db))),
    ("M27", |db| Box::pin(m27(db))),
    ("M28", |db| Box::pin(m28(db))),
    ("M29", |db| Box::pin(m29(db))),
    ("M30", |db| Box::pin(m30(db))),
    ("M31", |db| Box::pin(m31(db))),
    ("M32", |db| Box::pin(m32(db))),
    ("M33", |db| Box::pin(m33(db))),
    ("M34", |db| Box::pin(m34(db))),
    ("M35", |db| Box::pin(m35(db))),
    ("M36", |db| Box::pin(m36(db))),
    ("M37", |db| Box::pin(m37(db))),
    ("M38", |db| Box::pin(m38(db))),
    ("M39", |db| Box::pin(m39(db))),
    ("M40", |db| Box::pin(m40(db))),
    ("M41", |db| Box::pin(m41(db))),
    ("M42", |db| Box::pin(m42(db))),
    ("M43", |db| Box::pin(m43(db))),
];

fn uuid(s: &str) -> Uuid {
    s.parse().unwrap()
}

async fn handles(_db: &Db) -> HashMap<Uuid, String> {
    User::all()
        .await
        .unwrap()
        .into_iter()
        .map(|u| (u.id, u.handle))
        .collect()
}

/// SPEC 6 "message shape".
fn shape(m: &Message, h: &HashMap<Uuid, String>) -> Value {
    json!({
        "id": m.id.to_string(),
        "seq": m.seq,
        "sender": h[&m.sender_id],
        "parent_id": m.parent_id.map(|p| p.to_string()),
        "body": m.body,
        "edited": m.edited_at.is_some(),
        "deleted": m.deleted_at.is_some(),
    })
}

async fn history(_db: &Db) -> Uuid {
    uuid(&a(202))
}

/// M02 history_latest_page.
async fn m02(db: &Db) -> Value {
    let h = handles(db).await;
    let conv = history(db).await;
    let rows = Message::filter(Message::conversation_id.eq(conv))
        .order(Message::seq.desc())
        .limit(50)
        .all()
        .await
        .unwrap();
    Value::Array(rows.iter().map(|m| shape(m, &h)).collect())
}

async fn history_ordered(db: &Db) -> Vec<Message> {
    let conv = history(db).await;
    Message::filter(Message::conversation_id.eq(conv))
        .order(Message::created_at.asc())
        .order(Message::seq.asc())
        .all()
        .await
        .unwrap()
}

/// M03 keyset_walk.
async fn m03(db: &Db) -> Value {
    let conv = history(db).await;
    let mut out = Vec::new();
    let mut last: Option<(chrono::NaiveDateTime, i64)> = None;
    loop {
        let mut q = Message::filter(Message::conversation_id.eq(conv));
        if let Some((t, s)) = last {
            q = q.filter(
                Message::created_at.gt(t) | (Message::created_at.eq(t) & Message::seq.gt(s)),
            );
        }
        let page = q
            .order(Message::created_at.asc())
            .order(Message::seq.asc())
            .limit(100)
            .all()
            .await
            .unwrap();
        let (Some(f), Some(l)) = (page.first(), page.last()) else {
            break;
        };
        out.push(json!({"first_seq": f.seq, "last_seq": l.seq, "count": page.len()}));
        last = Some((l.created_at, l.seq));
    }
    Value::Array(out)
}

/// M04 offset_vs_keyset.
async fn m04(db: &Db) -> Value {
    let conv = history(db).await;
    let by_offset = Message::filter(Message::conversation_id.eq(conv))
        .order(Message::created_at.asc())
        .order(Message::seq.asc())
        .limit(100)
        .offset(600)
        .all()
        .await
        .unwrap();
    let all = history_ordered(db).await;
    let l6 = &all[599];
    let by_key = Message::filter(Message::conversation_id.eq(conv))
        .filter(
            Message::created_at.gt(l6.created_at)
                | (Message::created_at.eq(l6.created_at) & Message::seq.gt(l6.seq)),
        )
        .order(Message::created_at.asc())
        .order(Message::seq.asc())
        .limit(100)
        .all()
        .await
        .unwrap();
    let o: Vec<i64> = by_offset.iter().map(|m| m.seq).collect();
    let k: Vec<i64> = by_key.iter().map(|m| m.seq).collect();
    json!({"offset_seqs": o, "keyset_seqs": k, "equal": o == k})
}

/// M05 thread_view.
async fn m05(db: &Db) -> Value {
    let h = handles(db).await;
    let root = Message::find(uuid(&a(301))).await.unwrap();
    let replies = Message::filter(Message::parent_id.eq(root.id))
        .order(Message::seq.asc())
        .all()
        .await
        .unwrap();
    json!({"root": shape(&root, &h), "replies": replies.iter().map(|m| shape(m, &h)).collect::<Vec<_>>()})
}

/// R3 unread of `user` in `conv` past `read`.
async fn unread(_db: &Db, conv: Uuid, user: Uuid, read: i64) -> i64 {
    Message::filter(Message::conversation_id.eq(conv))
        .filter(Message::seq.gt(read))
        .filter(Message::deleted_at.is_null())
        .filter(Message::sender_id.ne(user))
        .count()
        .await
        .unwrap()
}

/// alice's acme memberships joined to their (non-archived) conversations.
async fn alice_acme(_db: &Db) -> Vec<(Membership, Conversation)> {
    let alice = uuid(&a(101));
    let ms = Membership::filter(Membership::user_id.eq(alice))
        .all()
        .await
        .unwrap();
    let ids: Vec<Uuid> = ms.iter().map(|m| m.conversation_id).collect();
    let convs = Conversation::filter(Conversation::id.in_list(ids))
        .filter(Conversation::workspace_id.eq(2))
        .filter(Conversation::archived.eq(false))
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for c in convs {
        let m = ms
            .iter()
            .find(|m| m.conversation_id == c.id)
            .unwrap()
            .clone();
        out.push((m, c));
    }
    out
}

/// M01 conversation_list.
async fn m01(db: &Db) -> Value {
    let alice = uuid(&a(101));
    let mut rows = alice_acme(db).await;
    rows.sort_by(
        |(_, x), (_, y)| match (x.last_message_at, y.last_message_at) {
            (Some(p), Some(q)) => q.cmp(&p).then(x.id.to_string().cmp(&y.id.to_string())),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => x.id.to_string().cmp(&y.id.to_string()),
        },
    );
    let mut out = Vec::new();
    for (m, c) in rows {
        let un = unread(db, c.id, alice, m.last_read_seq).await;
        out.push(
            json!({"id": c.id.to_string(), "kind": c.kind, "title": c.title,
            "last_message_seq": c.last_message_seq, "unread": un, "muted": m.muted}),
        );
    }
    Value::Array(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// M10 attachments_of_message.
async fn m10(_db: &Db) -> Value {
    let rows = Attachment::filter(Attachment::message_id.eq(uuid(&a(311))))
        .order(Attachment::filename.asc())
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|r| {
                json!({"id": r.id.to_string(), "filename": r.filename, "byte_size": r.byte_size,
                    "sha256": r.sha256, "metadata": r.metadata.as_ref().map(|j| j.0.clone()),
                    "thumbnail": r.thumbnail.as_ref().map(|t| hex(t))})
            })
            .collect(),
    )
}

async fn seqs_in(_db: &Db, ids: Vec<Uuid>) -> Value {
    if ids.is_empty() {
        return json!({"found": 0, "seqs": []});
    }
    let mut seqs: Vec<i64> = Message::filter(Message::id.in_list(ids))
        .all()
        .await
        .unwrap()
        .iter()
        .map(|m| m.seq)
        .collect();
    seqs.sort();
    json!({"found": seqs.len(), "seqs": seqs})
}

/// M11 in_list_lookup.
async fn m11(db: &Db) -> Value {
    let mut ids: Vec<Uuid> = Vec::new();
    let hist = Message::filter(Message::conversation_id.eq(uuid(&a(202))))
        .filter(Message::seq.le(900))
        .order(Message::seq.desc())
        .all()
        .await
        .unwrap();
    ids.extend(hist.iter().map(|m| m.id));
    ids.extend((1..=100u64).map(|k| uuid(&u(0x7f_0000 + k))));
    json!({"thousand": seqs_in(db, ids).await, "empty": seqs_in(db, vec![]).await})
}

/// M12 uuid_case_input.
async fn m12(_db: &Db) -> Value {
    let inputs = [a(205).to_uppercase(), format!("{{{}}}", a(202))];
    let mut out = Vec::new();
    for (i, raw) in inputs.iter().enumerate() {
        let norm = raw.trim_matches(|c| c == '{' || c == '}').to_lowercase();
        let c = Conversation::find(uuid(&norm)).await.unwrap();
        out.push(json!({"input_index": i, "id": c.id.to_string(), "title": c.title}));
    }
    Value::Array(out)
}

/// M14 reaction_summary.
async fn m14(db: &Db) -> Value {
    let h = handles(db).await;
    let rows = Reaction::filter(Reaction::message_id.eq(uuid(&a(321))))
        .all()
        .await
        .unwrap();
    let mut by: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for r in &rows {
        by.entry(r.emoji.clone())
            .or_default()
            .push(h[&r.user_id].clone());
    }
    let mut v: Vec<(String, Vec<String>)> = by.into_iter().collect();
    v.sort_by(|x, y| y.1.len().cmp(&x.1.len()).then(x.0.cmp(&y.0)));
    Value::Array(
        v.into_iter()
            .map(|(e, mut us)| {
                us.sort();
                let n = us.len();
                us.truncate(3);
                json!({"emoji": e, "count": n, "first_users": us})
            })
            .collect(),
    )
}

/// M16 unread_total.
async fn m16(db: &Db) -> Value {
    let alice = uuid(&a(101));
    let (mut total, mut convs) = (0, 0);
    for (m, c) in alice_acme(db).await {
        if m.muted {
            continue;
        }
        let un = unread(db, c.id, alice, m.last_read_seq).await;
        total += un;
        if un > 0 {
            convs += 1;
        }
    }
    json!({"total": total, "conversations": convs})
}

async fn reactions_of(_db: &Db, msg: Uuid, h: &HashMap<Uuid, String>) -> Value {
    let mut rs = Reaction::filter(Reaction::message_id.eq(msg))
        .all()
        .await
        .unwrap();
    rs.sort_by(|x, y| {
        x.emoji
            .cmp(&y.emoji)
            .then(h[&x.user_id].cmp(&h[&y.user_id]))
    });
    let mut out = Vec::new();
    for r in rs {
        let mut tokens: Vec<String> = Device::filter(Device::user_id.eq(r.user_id))
            .all()
            .await
            .unwrap()
            .into_iter()
            .map(|d| d.token)
            .collect();
        tokens.sort();
        out.push(json!({"emoji": r.emoji, "user": {"handle": h[&r.user_id], "devices": tokens}}));
    }
    Value::Array(out)
}

/// M06 deep_preload_tiny.
async fn m06(db: &Db) -> Value {
    let h = handles(db).await;
    let ws = Workspace::filter(Workspace::slug.eq("tiny"))
        .sole()
        .await
        .unwrap();
    let mut convs = Conversation::filter(Conversation::workspace_id.eq(*ws.id.get()))
        .all()
        .await
        .unwrap();
    convs.sort_by(|x, y| x.title.cmp(&y.title));
    let mut cs = Vec::new();
    for c in convs {
        let roots = Message::filter(Message::conversation_id.eq(c.id))
            .filter(Message::parent_id.is_null())
            .filter(Message::deleted_at.is_null())
            .order(Message::seq.asc())
            .all()
            .await
            .unwrap();
        let mut ms = Vec::new();
        for m in roots {
            let replies = Message::filter(Message::parent_id.eq(m.id))
                .order(Message::seq.asc())
                .all()
                .await
                .unwrap();
            let mut rs = Vec::new();
            for r in replies {
                rs.push(
                    json!({"seq": r.seq, "sender": h[&r.sender_id], "body": r.body,
                    "reactions": reactions_of(db, r.id, &h).await}),
                );
            }
            ms.push(
                json!({"seq": m.seq, "sender": h[&m.sender_id], "body": m.body,
                "replies": rs, "reactions": reactions_of(db, m.id, &h).await}),
            );
        }
        cs.push(json!({"title": c.title, "messages": ms}));
    }
    json!({"slug": ws.slug, "conversations": cs})
}

async fn inbox(_db: &Db, handle: &str) -> Value {
    let user = User::filter(User::handle.eq(handle)).sole().await.unwrap();
    let ids: Vec<Uuid> = Mention::filter(Mention::user_id.eq(user.id))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.message_id)
        .collect();
    if ids.is_empty() {
        return json!([]);
    }
    let msgs = Message::filter(Message::id.in_list(ids))
        .order(Message::created_at.desc())
        .order(Message::seq.desc())
        .order(Message::id.asc())
        .limit(20)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for m in msgs {
        let c = Conversation::find(m.conversation_id).await.unwrap();
        out.push(json!({"conversation": c.title, "seq": m.seq, "body": m.body}));
    }
    Value::Array(out)
}

/// M07 mentions_inbox.
async fn m07(db: &Db) -> Value {
    json!({"tiny": inbox(db, "tiny_a").await, "acme": inbox(db, "alice").await})
}

async fn search_seqs(_db: &Db, needle: &str) -> Vec<i64> {
    let mut v: Vec<i64> = Message::filter(Message::conversation_id.eq(uuid(&a(204))))
        .filter(Message::body.contains(needle))
        .all()
        .await
        .unwrap()
        .into_iter()
        .filter(|m| m.body.as_deref().is_some_and(|b| b.contains(needle)))
        .map(|m| m.seq)
        .collect();
    v.sort();
    v
}

/// M08 search_case_sensitive.
async fn m08(db: &Db) -> Value {
    json!(search_seqs(db, "Caf\u{e9}").await)
}

/// M09 search_literal_wildcards.
async fn m09(db: &Db) -> Value {
    json!({"percent_underscore": search_seqs(db, "50%_off").await,
        "backslash": search_seqs(db, "a\\b").await,
        "underscore": search_seqs(db, "_").await})
}

/// M13 json_metadata_filter.
async fn m13(_db: &Db) -> Value {
    let all = Attachment::filter(Attachment::metadata.is_not_null())
        .all()
        .await
        .unwrap();
    let wide: Vec<&Attachment> = all
        .iter()
        .filter(|r| {
            r.metadata
                .as_ref()
                .and_then(|j| j.0.get("width"))
                .and_then(Value::as_f64)
                .is_some_and(|w| w >= 1000.0)
        })
        .collect();
    let mids: Vec<Uuid> = wide.iter().map(|r| r.message_id).collect();
    let mut conv_of: HashMap<Uuid, Uuid> = HashMap::new();
    for chunk in mids.chunks(500) {
        for m in Message::filter(Message::id.in_list(chunk.to_vec()))
            .all()
            .await
            .unwrap()
        {
            conv_of.insert(m.id, m.conversation_id);
        }
    }
    let acme: std::collections::HashSet<Uuid> =
        Conversation::filter(Conversation::workspace_id.eq(2))
            .all()
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
    let mut ids: Vec<String> = wide
        .iter()
        .filter(|r| conv_of.get(&r.message_id).is_some_and(|c| acme.contains(c)))
        .map(|r| r.id.to_string())
        .collect();
    ids.sort();
    json!(ids)
}

/// M15 active_senders_week.
async fn m15(_db: &Db) -> Value {
    let now = crate::r#gen::now();
    let acme: std::collections::HashSet<Uuid> =
        Conversation::filter(Conversation::workspace_id.eq(2))
            .all()
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
    let rows = Message::filter(
        Message::created_at.ge(now - chrono::Duration::days(7)) & Message::created_at.lt(now),
    )
    .all()
    .await
    .unwrap();
    let mut by: HashMap<Uuid, std::collections::HashSet<Uuid>> = HashMap::new();
    for m in rows {
        if acme.contains(&m.conversation_id) {
            by.entry(m.conversation_id).or_default().insert(m.sender_id);
        }
    }
    let mut v: Vec<(String, usize)> = by
        .into_iter()
        .map(|(c, s)| (c.to_string(), s.len()))
        .collect();
    v.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    v.truncate(25);
    Value::Array(
        v.into_iter()
            .map(|(id, n)| json!({"id": id, "senders": n}))
            .collect(),
    )
}

fn iso(t: chrono::NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// R1 mentions: `@` + `[a-z0-9_]{1,32}` after start or a non-word character.
fn mention_handles(body: &str) -> Vec<String> {
    let b = body.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    for i in 0..b.len() {
        if b[i] != b'@' || (i > 0 && word(b[i - 1])) {
            continue;
        }
        let mut j = i + 1;
        while j < b.len() && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == b'_') {
            j += 1;
        }
        if (1..=32).contains(&(j - i - 1)) {
            out.push(body[i + 1..j].to_string());
        }
    }
    out
}

/// R1 + R2: send a message (id `id`) from `sender` to `conv`; returns the stored message and
/// the mentioned handles ascending (empty when idempotently returned).
async fn send(
    db: &Db,
    conv: Uuid,
    sender: Uuid,
    id: Uuid,
    body: &str,
    client_msg_id: &str,
    parent: Option<Uuid>,
) -> (Message, Vec<String>) {
    try_send(db, conv, sender, id, body, client_msg_id, parent)
        .await
        .unwrap()
}

async fn try_send(
    db: &Db,
    conv: Uuid,
    sender: Uuid,
    id: Uuid,
    body: &str,
    client_msg_id: &str,
    parent: Option<Uuid>,
) -> loco_orm::Result<(Message, Vec<String>)> {
    db.transaction(async |_tx| -> loco_orm::Result<(Message, Vec<String>)> {
        if let Some(m) = Message::filter(Message::sender_id.eq(sender))
            .filter(Message::client_msg_id.eq(client_msg_id))
            .first()
            .await?
        {
            return Ok((m, vec![]));
        }
        // The row lock serialises the next-seq read on PostgreSQL (Rails `Conversation.lock.find`);
        // SQLite has no row locks and already serialises writers.
        Conversation::filter(Conversation::id.eq(conv))
            .lock()
            .first()
            .await?;
        let c = Conversation::find(conv).await?;
        let seq = c.last_message_seq + 1;
        let now = crate::r#gen::now();
        let m = Message::new()
            .set(Message::id, id)
            .set(Message::conversation_id, conv)
            .set(Message::seq, seq)
            .set(Message::sender_id, sender)
            .set(Message::parent_id, parent)
            .set(Message::body, body.to_string())
            .set(Message::client_msg_id, client_msg_id.to_string())
            .set(Message::reply_count, 0)
            .set(Message::created_at, now)
            .create()
            .await?;
        Conversation::filter(Conversation::id.eq(conv))
            .change()
            .set(Conversation::last_message_seq, seq)
            .set(Conversation::last_message_at, now)
            .set(Conversation::message_count, c.message_count + 1)
            .set(Conversation::updated_at, now)
            .update_all()
            .await?;
        if let Some(p) = parent {
            let root = Message::find(p).await?;
            Message::filter(Message::id.eq(p))
                .change()
                .set(Message::reply_count, root.reply_count + 1)
                .update_all()
                .await?;
        }
        let mut handles = mention_handles(body);
        handles.sort();
        handles.dedup();
        let mut mentioned = Vec::new();
        if !handles.is_empty() {
            let ws = c.workspace_id;
            let members: Vec<Uuid> = Membership::filter(Membership::conversation_id.eq(conv))
                .all()
                .await?
                .into_iter()
                .map(|m| m.user_id)
                .collect();
            let users = User::filter(User::workspace_id.eq(ws))
                .filter(User::handle.in_list(handles))
                .all()
                .await?;
            for user in users {
                if members.contains(&user.id) {
                    Mention::new()
                        .set(Mention::message_id, id)
                        .set(Mention::user_id, user.id)
                        .create()
                        .await?;
                    mentioned.push(user.handle);
                }
            }
            mentioned.sort();
        }
        Ok((m, mentioned))
    })
    .await
}

/// M17 send_message.
async fn m17(db: &Db) -> Value {
    let h = handles(db).await;
    let conv = uuid(&a(201));
    let (m, mentions) = send(
        db,
        conv,
        uuid(&a(101)),
        uuid(&u(1)),
        "hi @bob and @nobody and @carol",
        "m17",
        None,
    )
    .await;
    let c = Conversation::find(conv).await.unwrap();
    json!({"message": shape(&m, &h),
        "conversation": {"last_message_seq": c.last_message_seq, "message_count": c.message_count},
        "mentions": mentions})
}

/// M18 send_idempotent.
async fn m18(db: &Db) -> Value {
    let h = handles(db).await;
    let (conv, alice) = (uuid(&a(201)), uuid(&a(101)));
    let (first, _) = send(db, conv, alice, uuid(&u(2)), "once", "m18", None).await;
    let (second, _) = send(db, conv, alice, uuid(&u(3)), "once again", "m18", None).await;
    let rows = Message::filter(Message::client_msg_id.eq("m18"))
        .count()
        .await
        .unwrap();
    json!({"first": shape(&first, &h), "second": shape(&second, &h), "rows": rows})
}

/// M19 send_reply.
async fn m19(db: &Db) -> Value {
    let h = handles(db).await;
    let root = uuid(&a(301));
    let (reply, _) = send(
        db,
        uuid(&a(203)),
        uuid(&a(102)),
        uuid(&u(4)),
        "ack",
        "m19",
        Some(root),
    )
    .await;
    let r = Message::find(root).await.unwrap();
    json!({"reply": shape(&reply, &h), "root_reply_count": r.reply_count})
}

async fn tiny_msg(_db: &Db, seq: i64) -> Message {
    Message::filter(Message::conversation_id.eq(uuid(&a(11))))
        .filter(Message::seq.eq(seq))
        .sole()
        .await
        .unwrap()
}

/// M20 edit_twice.
async fn m20(db: &Db) -> Value {
    let h = handles(db).await;
    let id = tiny_msg(db, 1).await.id;
    let now = crate::r#gen::now();
    db.transaction(async |_tx| -> loco_orm::Result<()> {
        for (n, (body, at)) in [
            ("hello all", now),
            ("hello everyone", now + chrono::Duration::seconds(1)),
        ]
        .into_iter()
        .enumerate()
        {
            let cur = Message::find(id).await?;
            MessageEdit::new()
                .set(MessageEdit::message_id, id)
                .set(MessageEdit::edit_no, i32::try_from(n).unwrap() + 1)
                .set(
                    MessageEdit::previous_body,
                    cur.body.clone().unwrap_or_default(),
                )
                .set(MessageEdit::edited_at, at)
                .create()
                .await?;
            Message::filter(Message::id.eq(id))
                .change()
                .set(Message::body, body.to_string())
                .set(Message::edited_at, at)
                .update_all()
                .await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let m = Message::find(id).await.unwrap();
    let mut edits = MessageEdit::filter(MessageEdit::message_id.eq(id))
        .all()
        .await
        .unwrap();
    edits.sort_by_key(|e| e.edit_no);
    json!({"message": shape(&m, &h),
        "edits": edits.iter().map(|e| json!({"edit_no": e.edit_no,
            "previous_body": e.previous_body, "edited_at": iso(e.edited_at)})).collect::<Vec<_>>()})
}

/// M21 soft_delete (R5).
async fn m21(db: &Db) -> Value {
    let h = handles(db).await;
    let id = tiny_msg(db, 1).await.id;
    let now = crate::r#gen::now();
    db.transaction(async |_tx| -> loco_orm::Result<()> {
        let m = Message::find(id).await?;
        Message::filter(Message::id.eq(id))
            .change()
            .set(Message::deleted_at, now)
            .set(Message::body, None::<String>)
            .update_all()
            .await?;
        Mention::filter(Mention::message_id.eq(id))
            .delete_all()
            .await?;
        Reaction::filter(Reaction::message_id.eq(id))
            .delete_all()
            .await?;
        if let (Some(p), None) = (m.parent_id, m.deleted_at) {
            let parent = Message::find(p).await?;
            Message::filter(Message::id.eq(p))
                .change()
                .set(Message::reply_count, parent.reply_count - 1)
                .update_all()
                .await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let m = Message::find(id).await.unwrap();
    let parent = match m.parent_id {
        Some(p) => json!(Message::find(p).await.unwrap().reply_count),
        None => Value::Null,
    };
    json!({"message": shape(&m, &h),
        "reactions": Reaction::filter(Reaction::message_id.eq(id)).count().await.unwrap(),
        "mentions": Mention::filter(Mention::message_id.eq(id)).count().await.unwrap(),
        "attachments": Attachment::filter(Attachment::message_id.eq(id)).count().await.unwrap(),
        "reply_count_of_parent": parent})
}

/// M22 reaction_toggle.
async fn m22(db: &Db) -> Value {
    let (msg, bob) = (tiny_msg(db, 4).await.id, uuid(&a(102)));
    let now = crate::r#gen::now();
    let count = || async {
        Reaction::filter(Reaction::message_id.eq(msg))
            .filter(Reaction::emoji.eq("\u{1f389}"))
            .count()
            .await
            .unwrap()
    };
    let mut out = Vec::new();
    for add in [true, true, false, false] {
        if add {
            Reaction::upsert_all([Reaction::new()
                .set(Reaction::message_id, msg)
                .set(Reaction::user_id, bob)
                .set(Reaction::emoji, "\u{1f389}")
                .set(Reaction::created_at, now)])
            .on_conflict((Reaction::message_id, Reaction::user_id, Reaction::emoji))
            .ignore()
            .run()
            .await
            .unwrap();
        } else {
            Reaction::filter(Reaction::message_id.eq(msg))
                .filter(Reaction::user_id.eq(bob))
                .filter(Reaction::emoji.eq("\u{1f389}"))
                .delete_all()
                .await
                .unwrap();
        }
        out.push(count().await);
    }
    json!(out)
}

/// M23 mark_read_monotonic (R4): one conditional statement per call.
async fn m23(_db: &Db) -> Value {
    let (conv, alice) = (uuid(&a(202)), uuid(&a(101)));
    let mut out = Vec::new();
    for n in [1040_i64, 500, 2000] {
        let last = Conversation::find(conv).await.unwrap().last_message_seq;
        let n = n.min(last);
        Membership::filter(Membership::conversation_id.eq(conv))
            .filter(Membership::user_id.eq(alice))
            .filter(Membership::last_read_seq.lt(n))
            .change()
            .set(Membership::last_read_seq, n)
            .update_all()
            .await
            .unwrap();
        let m = Membership::filter(Membership::conversation_id.eq(conv))
            .filter(Membership::user_id.eq(alice))
            .sole()
            .await
            .unwrap();
        out.push(m.last_read_seq);
    }
    json!(out)
}

/// Create the `import`-style conversation (channel, acme, alice owner) with zero counters.
async fn make_import_conv(_db: &Db, id: Uuid) {
    let now = crate::r#gen::now();
    Conversation::new()
        .set(Conversation::id, id)
        .set(Conversation::workspace_id, 2)
        .set(Conversation::kind, "channel")
        .set(Conversation::title, "import")
        .set(Conversation::dm_key, None::<String>)
        .set(Conversation::last_message_seq, 0)
        .set(Conversation::last_message_at, None::<chrono::NaiveDateTime>)
        .set(Conversation::message_count, 0)
        .set(Conversation::archived, false)
        .set(Conversation::created_at, now)
        .set(Conversation::updated_at, now)
        .create()
        .await
        .unwrap();
    Membership::new()
        .set(Membership::conversation_id, id)
        .set(Membership::user_id, uuid(&a(101)))
        .set(Membership::role, "owner")
        .set(Membership::last_read_seq, 0)
        .set(Membership::muted, false)
        .set(Membership::joined_at, now)
        .create()
        .await
        .unwrap();
}

fn import_time(i: i64) -> chrono::NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2025, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        + chrono::Duration::seconds(i)
}

/// Insert messages `from..=to` of an import, in one transaction.
async fn import_chunk(db: &Db, conv: Uuid, id_base: u64, from: i64, to: i64) {
    let (bob, alice) = (uuid(&a(102)), uuid(&a(101)));
    let rows: Vec<_> = (from..=to)
        .map(|i| {
            Message::new()
                .set(Message::id, uuid(&u(id_base + u64::try_from(i).unwrap())))
                .set(Message::conversation_id, conv)
                .set(Message::seq, i)
                .set(Message::sender_id, if i % 2 == 1 { bob } else { alice })
                .set(Message::body, format!("imported {i}"))
                .set(Message::reply_count, 0)
                .set(Message::created_at, import_time(i))
        })
        .collect();
    db.transaction(async |_tx| -> loco_orm::Result<()> {
        Message::insert_all(rows).run().await?;
        Ok(())
    })
    .await
    .unwrap();
}

/// Counters recomputed from the message rows of `conv` (M24 end, M33, M43).
async fn recount(_db: &Db, conv: Uuid) {
    let q = || Message::filter(Message::conversation_id.eq(conv));
    let count = q().count().await.unwrap();
    let last = q().order(Message::seq.desc()).first().await.unwrap();
    Conversation::filter(Conversation::id.eq(conv))
        .change()
        .set(Conversation::message_count, i32::try_from(count).unwrap())
        .set(
            Conversation::last_message_seq,
            last.as_ref().map_or(0, |m| m.seq),
        )
        .set(Conversation::last_message_at, last.map(|m| m.created_at))
        .update_all()
        .await
        .unwrap();
}

async fn import_summary(_db: &Db, conv: Uuid) -> Value {
    let q = || Message::filter(Message::conversation_id.eq(conv));
    let first = q().order(Message::seq.asc()).first().await.unwrap();
    let last = q().order(Message::seq.desc()).first().await.unwrap();
    let c = Conversation::find(conv).await.unwrap();
    json!({"count": q().count().await.unwrap(),
        "min_seq": first.map(|m| m.seq), "max_seq": last.map(|m| m.seq),
        "last_message_at": c.last_message_at.map(iso), "message_count": c.message_count})
}

/// M24 bulk_import.
async fn m24(db: &Db) -> Value {
    let conv = uuid(&u(0x10));
    make_import_conv(db, conv).await;
    for k in 0..10 {
        import_chunk(db, conv, 0x10_0000, k * 1000 + 1, (k + 1) * 1000).await;
    }
    recount(db, conv).await;
    import_summary(db, conv).await
}

/// M25 bulk_upsert_devices.
async fn m25(_db: &Db) -> Value {
    let (erin, now) = (uuid(&a(105)), crate::r#gen::now());
    let tokens: Vec<String> = (1..=500).map(|i| format!("dev-{i:04}")).collect();
    let rows: Vec<_> = tokens
        .iter()
        .map(|t| {
            Device::new()
                .set(Device::user_id, erin)
                .set(Device::token, t.clone())
                .set(Device::platform, "ios")
                .set(Device::last_seen_at, now)
                .set(Device::created_at, now)
                .set(Device::updated_at, now)
        })
        .collect();
    Device::upsert_all(rows)
        .on_conflict(Device::token)
        .update((
            Device::user_id,
            Device::platform,
            Device::last_seen_at,
            Device::updated_at,
        ))
        .run()
        .await
        .unwrap();
    let mut inserted = 0;
    for chunk in tokens.chunks(250) {
        inserted += Device::filter(Device::token.in_list(chunk.to_vec()))
            .filter(Device::created_at.eq(now))
            .count()
            .await
            .unwrap();
    }
    json!({"inserted": inserted, "updated": 500 - inserted,
        "erin_devices": Device::filter(Device::user_id.eq(erin)).count().await.unwrap()})
}

/// M26 bulk_add_members.
async fn m26(_db: &Db) -> Value {
    let (conv, now) = (uuid(&a(201)), crate::r#gen::now());
    let before = Membership::filter(Membership::conversation_id.eq(conv))
        .count()
        .await
        .unwrap();
    let users = User::filter(User::workspace_id.eq(2))
        .filter(User::deactivated_at.is_null())
        .filter(User::is_bot.eq(false))
        .order(User::id.asc())
        .limit(1000)
        .all()
        .await
        .unwrap();
    let rows: Vec<_> = users
        .iter()
        .map(|user| {
            Membership::new()
                .set(Membership::conversation_id, conv)
                .set(Membership::user_id, user.id)
                .set(Membership::role, "member")
                .set(Membership::last_read_seq, 0)
                .set(Membership::muted, false)
                .set(Membership::joined_at, now)
        })
        .collect();
    Membership::upsert_all(rows)
        .on_conflict((Membership::conversation_id, Membership::user_id))
        .ignore()
        .run()
        .await
        .unwrap();
    let members = Membership::filter(Membership::conversation_id.eq(conv))
        .count()
        .await
        .unwrap();
    let owners = Membership::filter(Membership::conversation_id.eq(conv))
        .filter(Membership::role.eq("owner"))
        .count()
        .await
        .unwrap();
    json!({"members": members, "new_members": members - before, "owners": owners})
}

async fn alice_marks(db: &Db) -> HashMap<Uuid, i64> {
    alice_acme(db)
        .await
        .into_iter()
        .map(|(m, _)| (m.conversation_id, m.last_read_seq))
        .collect()
}

/// M27 mark_all_read: one statement; changed rows counted before and after.
async fn m27(db: &Db) -> Value {
    let before = alice_marks(db).await;
    // GAP deferred(correlated-subquery-update): `Select::scalar` reads nothing from the enclosing
    // statement, so `SET col = (SELECT .. WHERE outer.id = ..)` has no typed form (D587, D663).
    loco_orm::raw::execute(
        "UPDATE memberships SET last_read_seq = (SELECT last_message_seq FROM conversations \
         WHERE conversations.id = memberships.conversation_id) WHERE user_id = ? AND \
         conversation_id IN (SELECT id FROM conversations WHERE workspace_id = 2)",
    )
    .portable()
    .bind(uuid(&a(101)))
    .run()
    .await
    .unwrap();
    let after = alice_marks(db).await;
    let changed = before.iter().filter(|(k, v)| after[*k] != **v).count();
    let total = m16(db).await["total"].clone();
    json!({"rows_changed": changed, "unread_total_after": total})
}

/// R: the remaining member with the earliest `joined_at` (ties: smallest `user_id`) is made
/// owner (M28, M29).
async fn promote_earliest<E: loco_orm::exec::Primary>(tx: &E, conv: Uuid) {
    if let Some(m) = Membership::filter(Membership::conversation_id.eq(conv))
        .order(Membership::joined_at.asc())
        .order(Membership::user_id.asc())
        .first()
        .on(tx)
        .await
        .unwrap()
    {
        Membership::filter(Membership::conversation_id.eq(conv))
            .filter(Membership::user_id.eq(m.user_id))
            .change()
            .set(Membership::role, "owner")
            .update_all()
            .on(tx)
            .await
            .unwrap();
    }
}

/// M28 leave_last_owner.
async fn m28(db: &Db) -> Value {
    let (conv, alice) = (uuid(&a(209)), uuid(&a(101)));
    db.transaction(async |tx| -> loco_orm::Result<()> {
        Membership::filter(Membership::conversation_id.eq(conv))
            .filter(Membership::user_id.eq(alice))
            .delete_all()
            .await?;
        promote_earliest(tx, conv).await;
        Ok(())
    })
    .await
    .unwrap();
    let h = handles(db).await;
    let mut v: Vec<(String, String)> = Membership::filter(Membership::conversation_id.eq(conv))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|m| (h[&m.user_id].clone(), m.role))
        .collect();
    v.sort();
    Value::Array(
        v.into_iter()
            .map(|(handle, role)| json!({"handle": handle, "role": role}))
            .collect(),
    )
}

/// M29 deactivate_user.
async fn m29(db: &Db) -> Value {
    let (dave, now) = (uuid(&a(104)), crate::r#gen::now());
    db.transaction(async |tx| -> loco_orm::Result<()> {
        User::filter(User::id.eq(dave))
            .change()
            .set(User::deactivated_at, now)
            .set(User::updated_at, now)
            .update_all()
            .await?;
        Device::filter(Device::user_id.eq(dave))
            .delete_all()
            .await?;
        let mine = Membership::filter(Membership::user_id.eq(dave))
            .all()
            .await?;
        Membership::filter(Membership::user_id.eq(dave))
            .delete_all()
            .await?;
        for m in mine.into_iter().filter(|m| m.role == "owner") {
            let owners = Membership::filter(Membership::conversation_id.eq(m.conversation_id))
                .filter(Membership::role.eq("owner"))
                .count()
                .await?;
            if owners == 0 {
                promote_earliest(tx, m.conversation_id).await;
            }
        }
        Ok(())
    })
    .await
    .unwrap();
    json!({"devices": Device::filter(Device::user_id.eq(dave)).count().await.unwrap(),
        "memberships": Membership::filter(Membership::user_id.eq(dave)).count().await.unwrap(),
        "messages": Message::filter(Message::sender_id.eq(dave)).count().await.unwrap()})
}

/// M30 purge_conversation.
async fn m30(db: &Db) -> Value {
    let conv = uuid(&a(206));
    let mut batches = 0;
    loop {
        let ids: Vec<Uuid> = Message::filter(Message::conversation_id.eq(conv))
            .order(Message::seq.asc())
            .limit(500)
            .all()
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        if ids.is_empty() {
            break;
        }
        batches += 1;
        db.transaction(async |_tx| -> loco_orm::Result<()> {
            MessageEdit::filter(MessageEdit::message_id.in_list(ids.clone()))
                .delete_all()
                .await?;
            Attachment::filter(Attachment::message_id.in_list(ids.clone()))
                .delete_all()
                .await?;
            Mention::filter(Mention::message_id.in_list(ids.clone()))
                .delete_all()
                .await?;
            Reaction::filter(Reaction::message_id.in_list(ids.clone()))
                .delete_all()
                .await?;
            Message::filter(Message::id.in_list(ids.clone()))
                .delete_all()
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    }
    Membership::filter(Membership::conversation_id.eq(conv))
        .delete_all()
        .await
        .unwrap();
    Conversation::filter(Conversation::id.eq(conv))
        .delete_all()
        .await
        .unwrap();
    json!({"batches": batches,
        "messages_left": Message::filter(Message::conversation_id.eq(conv)).count().await.unwrap(),
        "conversation_exists": Conversation::filter(Conversation::id.eq(conv)).count().await.unwrap() > 0})
}

fn dm_key(x: &str, y: &str) -> String {
    let (x, y) = (x.to_lowercase(), y.to_lowercase());
    if x <= y {
        format!("{x}:{y}")
    } else {
        format!("{y}:{x}")
    }
}

/// R6 get-or-create; returns (conversation id, created).
async fn dm_get_or_create(db: &Db, x: Uuid, y: Uuid, candidate: Uuid) -> (Uuid, bool) {
    let key = dm_key(&x.to_string(), &y.to_string());
    if let Some(c) = Conversation::filter(Conversation::dm_key.eq(key.clone()))
        .first()
        .await
        .unwrap()
    {
        return (c.id, false);
    }
    let now = crate::r#gen::now();
    let res = db
        .transaction(async |_tx| -> loco_orm::Result<()> {
            Conversation::new()
                .set(Conversation::id, candidate)
                .set(Conversation::workspace_id, 2)
                .set(Conversation::kind, "dm")
                .set(Conversation::title, None::<String>)
                .set(Conversation::dm_key, key.clone())
                .set(Conversation::last_message_seq, 0)
                .set(Conversation::last_message_at, None::<chrono::NaiveDateTime>)
                .set(Conversation::message_count, 0)
                .set(Conversation::archived, false)
                .set(Conversation::created_at, now)
                .set(Conversation::updated_at, now)
                .create()
                .await?;
            for u in [x, y] {
                Membership::new()
                    .set(Membership::conversation_id, candidate)
                    .set(Membership::user_id, u)
                    .set(Membership::role, "member")
                    .set(Membership::last_read_seq, 0)
                    .set(Membership::muted, false)
                    .set(Membership::joined_at, now)
                    .create()
                    .await?;
            }
            Ok(())
        })
        .await;
    match res {
        Ok(()) => (candidate, true),
        Err(e) if e.is_unique_violation() => {
            let c = Conversation::filter(Conversation::dm_key.eq(key))
                .sole()
                .await
                .unwrap();
            (c.id, false)
        }
        Err(e) => panic!("{e}"),
    }
}

/// M31 dm_get_or_create.
async fn m31(db: &Db) -> Value {
    let (alice, bob, carol) = (uuid(&a(101)), uuid(&a(102)), uuid(&a(103)));
    let mut out = vec![];
    for (pair, x, y, cand) in [
        ("alice-bob", alice, bob, uuid(&u(0x20))),
        ("alice-carol", alice, carol, uuid(&u(0x20))),
    ] {
        let (id, created) = dm_get_or_create(db, x, y, cand).await;
        out.push(json!({"pair": pair, "id": id.to_string(), "created": created}));
    }
    Value::Array(out)
}

/// M32 dm_key_conflict.
async fn m32(_db: &Db) -> Value {
    let now = crate::r#gen::now();
    let r = Conversation::new()
        .set(Conversation::id, uuid(&u(0x21)))
        .set(Conversation::workspace_id, 2)
        .set(Conversation::kind, "dm")
        .set(Conversation::title, None::<String>)
        .set(Conversation::dm_key, dm_key(&a(101), &a(102)))
        .set(Conversation::last_message_seq, 0)
        .set(Conversation::last_message_at, None::<chrono::NaiveDateTime>)
        .set(Conversation::message_count, 0)
        .set(Conversation::archived, false)
        .set(Conversation::created_at, now)
        .set(Conversation::updated_at, now)
        .create()
        .await;
    json!({"error": r.err().map(|e| e.label())})
}

/// M33 recount_counters.
async fn m33(db: &Db) -> Value {
    let convs = Conversation::filter(Conversation::workspace_id.eq(2))
        .all()
        .await
        .unwrap();
    let mut changed: Vec<String> = db
        .transaction(async |_tx| -> loco_orm::Result<Vec<String>> {
            let mut out = vec![];
            for c in convs {
                let q = || Message::filter(Message::conversation_id.eq(c.id));
                let count = i32::try_from(q().count().await?).unwrap();
                let last = q().order(Message::seq.desc()).first().await?;
                let (seq, at) = (
                    last.as_ref().map_or(0, |m| m.seq),
                    last.map(|m| m.created_at),
                );
                if count != c.message_count || seq != c.last_message_seq || at != c.last_message_at
                {
                    Conversation::filter(Conversation::id.eq(c.id))
                        .change()
                        .set(Conversation::message_count, count)
                        .set(Conversation::last_message_seq, seq)
                        .set(Conversation::last_message_at, at)
                        .update_all()
                        .await?;
                    out.push(c.id.to_string());
                }
            }
            Ok(out)
        })
        .await
        .unwrap();
    changed.sort();
    json!(changed)
}

/// M34 hard_delete_root.
async fn m34(db: &Db) -> Value {
    let root = uuid(&a(301));
    let cid = Message::find(root).await.unwrap().conversation_id;
    let reply_ids: Vec<Uuid> = Message::filter(Message::parent_id.eq(root))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    db.transaction(async |_tx| -> loco_orm::Result<()> {
        Message::filter(Message::id.eq(root)).delete_all().await?;
        Ok(())
    })
    .await
    .unwrap();
    recount(db, cid).await;
    let c = Conversation::find(cid).await.unwrap();
    let replies = Message::filter(Message::id.in_list(reply_ids))
        .filter(Message::parent_id.is_null())
        .count()
        .await
        .unwrap();
    json!({"replies_with_null_parent": replies, "message_count": c.message_count,
        "last_message_seq": c.last_message_seq})
}

/// M35 duplicate_attachment.
async fn m35(_db: &Db) -> Value {
    let msg = uuid(&a(311));
    let report = Attachment::filter(Attachment::message_id.eq(msg))
        .filter(Attachment::filename.eq("report.pdf"))
        .sole()
        .await
        .unwrap();
    let r = Attachment::new()
        .set(Attachment::id, uuid(&u(0x30)))
        .set(Attachment::message_id, msg)
        .set(Attachment::filename, "dup.pdf")
        .set(Attachment::content_type, "application/pdf")
        .set(Attachment::byte_size, report.byte_size)
        .set(Attachment::sha256, report.sha256.clone())
        .set(Attachment::metadata, None::<Json<Value>>)
        .set(Attachment::thumbnail, None::<Vec<u8>>)
        .set(Attachment::created_at, crate::r#gen::now())
        .create()
        .await;
    json!({"error": r.err().map(|e| e.label())})
}

fn sha_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(b))
}

/// M36 long_body_roundtrip.
async fn m36(db: &Db) -> Value {
    let unit = ["a", "é", "𝄞", "👩\u{200d}💻", "\\", "%", "'", "\""].concat();
    let body: String = unit.chars().cycle().take(100_000).collect();
    let (m, _) = send(
        db,
        uuid(&a(201)),
        uuid(&a(101)),
        uuid(&u(5)),
        &body,
        "m36",
        None,
    )
    .await;
    let stored = Message::find(m.id).await.unwrap().body.unwrap();
    json!({"code_points": stored.chars().count(), "utf8_bytes": stored.len(),
        "sha256": sha_hex(stored.as_bytes())})
}

/// M37 blob_roundtrip.
async fn m37(_db: &Db) -> Value {
    let msg = uuid(&a(311));
    let blobs: Vec<Vec<u8>> = vec![
        vec![],
        vec![0],
        (0..1_048_576usize).map(|i| (i % 251) as u8).collect(),
    ];
    for (k, b) in blobs.iter().enumerate() {
        Attachment::new()
            .set(Attachment::id, uuid(&u(0x31 + k as u64)))
            .set(Attachment::message_id, msg)
            .set(Attachment::filename, format!("blob{k}.bin"))
            .set(Attachment::content_type, "application/octet-stream")
            .set(Attachment::byte_size, i64::try_from(b.len()).unwrap())
            .set(Attachment::sha256, sha_hex(b))
            .set(Attachment::metadata, None::<Json<Value>>)
            .set(Attachment::thumbnail, b.clone())
            .set(Attachment::created_at, crate::r#gen::now())
            .create()
            .await
            .unwrap();
    }
    let mut out = vec![];
    for k in 0..3u64 {
        let a = Attachment::find(uuid(&u(0x31 + k))).await.unwrap();
        let t = a.thumbnail.unwrap_or_default();
        out.push(
            json!({"id": a.id.to_string(), "length": t.len(), "sha256": sha_hex(&t),
            "head": hex(&t[..t.len().min(16)])}),
        );
    }
    Value::Array(out)
}

/// Run `n` tasks released together by a barrier; `f(task, barrier)` is each task's body.
async fn race<T, F, Fut>(db: &Db, n: usize, f: F) -> Vec<T>
where
    T: Send + 'static,
    F: Fn(usize, std::sync::Arc<tokio::sync::Barrier>) -> Fut,
    Fut: Future<Output = T> + Send + 'static,
{
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|k| {
            // A scope does not cross `tokio::spawn`: each task enters the database's own.
            let (db, fut) = (db.clone(), f(k, barrier.clone()));
            tokio::spawn(async move { db.scope_with(move || fut).await })
        })
        .collect();
    let mut out = Vec::new();
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

/// M38 concurrent_send.
async fn m38(db: &Db) -> Value {
    let conv = uuid(&a(210));
    let sent = race(db, 32, |k, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            for _ in 0..5 {
                let k = k as u64;
                match try_send(
                    &db,
                    conv,
                    uuid(&a(501 + k)),
                    uuid(&u(0x40 + k)),
                    &format!("race {k}"),
                    &format!("m38-{k}"),
                    None,
                )
                .await
                {
                    Ok(_) => return true,
                    Err(e) if e.is_retryable() => {}
                    Err(e) => panic!("{e}"),
                }
            }
            false
        }
    })
    .await;
    let ids: Vec<Uuid> = (0..32u64).map(|k| uuid(&u(0x40 + k))).collect();
    let mut seqs: Vec<i64> = Message::filter(Message::id.in_list(ids))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.seq)
        .collect();
    seqs.sort_unstable();
    let c = Conversation::find(conv).await.unwrap();
    json!({"sent": sent.iter().filter(|x| **x).count(),
        "seqs_contiguous": seqs == (11..=42).collect::<Vec<i64>>(),
        "last_message_seq": c.last_message_seq, "message_count": c.message_count})
}

/// M39 dm_race.
async fn m39(db: &Db) -> Value {
    let (alice, erin) = (uuid(&a(101)), uuid(&a(105)));
    let res = race(db, 8, |t, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            dm_get_or_create(&db, alice, erin, uuid(&u(0x60 + t as u64))).await
        }
    })
    .await;
    let mut outcomes: Vec<&str> = res
        .iter()
        .map(|(_, c)| if *c { "created" } else { "existing" })
        .collect();
    outcomes.sort_unstable();
    let mut ids: Vec<Uuid> = res.iter().map(|(i, _)| *i).collect();
    ids.sort_unstable();
    ids.dedup();
    let rows = Conversation::filter(
        Conversation::dm_key.eq(dm_key(&alice.to_string(), &erin.to_string())),
    )
    .count()
    .await
    .unwrap();
    json!({"dm_rows": rows, "distinct_ids_returned": ids.len(), "outcomes": outcomes})
}

async fn react(_db: &Db, msg: Uuid, user: Uuid, emoji: &str) {
    Reaction::upsert_all([Reaction::new()
        .set(Reaction::message_id, msg)
        .set(Reaction::user_id, user)
        .set(Reaction::emoji, emoji.to_string())
        .set(Reaction::created_at, crate::r#gen::now())])
    .on_conflict((Reaction::message_id, Reaction::user_id, Reaction::emoji))
    .ignore()
    .run()
    .await
    .unwrap();
}

/// M40 reaction_race.
async fn m40(db: &Db) -> Value {
    let (seq4, tiny_c, popular) = (tiny_msg(db, 4).await.id, uuid(&a(3)), uuid(&a(321)));
    race(db, 16, |k, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            react(&db, seq4, tiny_c, "\u{1f525}").await;
            barrier.wait().await;
            react(&db, popular, uuid(&a(501 + k as u64)), "\u{1f680}").await;
        }
    })
    .await;
    let n = |m, e: &'static str| {
        Reaction::filter(Reaction::message_id.eq(m))
            .filter(Reaction::emoji.eq(e))
            .count()
    };
    json!({"same_user_rows": n(seq4, "\u{1f525}").await.unwrap(),
        "distinct_user_rows": n(popular, "\u{1f680}").await.unwrap()})
}

/// M41 mark_read_race.
async fn m41(db: &Db) -> Value {
    let (conv, alice) = (uuid(&a(202)), uuid(&a(101)));
    race(db, 8, |t, barrier| {
        let _db = db.clone();
        async move {
            barrier.wait().await;
            let last = Conversation::find(conv).await.unwrap().last_message_seq;
            let n = (1000 + 5 * (t as i64 + 1)).min(last);
            Membership::filter(Membership::conversation_id.eq(conv))
                .filter(Membership::user_id.eq(alice))
                .filter(Membership::last_read_seq.lt(n))
                .change()
                .set(Membership::last_read_seq, n)
                .update_all()
                .await
                .unwrap();
        }
    })
    .await;
    json!(
        Membership::filter(Membership::conversation_id.eq(conv))
            .filter(Membership::user_id.eq(alice))
            .sole()
            .await
            .unwrap()
            .last_read_seq
    )
}

/// M42 pool_size_one.
async fn m42(_db: &Db) -> Value {
    let url = steps_url();
    let small = Db::connect_with(
        loco_orm::ConnectOptions::new(url)
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(5)),
    )
    .await
    .unwrap();
    let res = race(_db, 8, |_, barrier| {
        let db = small.clone();
        async move {
            barrier.wait().await;
            // m16's queries run on the executor in scope: the pool of one.
            db.scope_with(|| m16(&db)).await
        }
    })
    .await;
    json!({"completed": res.len(), "all_equal": res.iter().all(|r| *r == res[0])})
}

fn steps_url() -> String {
    DB_URL.get().cloned().expect("db url")
}

/// M43 cancel_mid_bulk.
async fn m43(db: &Db) -> Value {
    let conv = uuid(&u(0x11));
    make_import_conv(db, conv).await;
    for k in 0..2 {
        import_chunk(db, conv, 0x20_0000, k * 1000 + 1, (k + 1) * 1000).await;
    }
    // Chunk 3: insert, then park before the commit; the task is dropped there.
    let reached = std::sync::Arc::new(tokio::sync::Notify::new());
    let task = {
        let (db, reached) = (db.clone(), reached.clone());
        tokio::spawn(async move {
            db.clone()
                .scope_with(move || async move {
                    let rows: Vec<_> = (2001..=3000i64)
                        .map(|i| {
                            Message::new()
                                .set(Message::id, uuid(&u(0x20_0000 + u64::try_from(i).unwrap())))
                                .set(Message::conversation_id, conv)
                                .set(Message::seq, i)
                                .set(
                                    Message::sender_id,
                                    if i % 2 == 1 {
                                        uuid(&a(102))
                                    } else {
                                        uuid(&a(101))
                                    },
                                )
                                .set(Message::body, format!("imported {i}"))
                                .set(Message::reply_count, 0)
                                .set(Message::created_at, import_time(i))
                        })
                        .collect();
                    let _: loco_orm::Result<()> = db
                        .transaction(async |_tx| -> loco_orm::Result<()> {
                            Message::insert_all(rows).run().await?;
                            reached.notify_one();
                            std::future::pending::<()>().await;
                            Ok(())
                        })
                        .await;
                })
                .await
        })
    };
    reached.notified().await;
    task.abort();
    let _ = task.await;
    recount(db, conv).await;
    let c = Conversation::find(conv).await.unwrap();
    let open = Message::filter(Message::conversation_id.eq(conv))
        .filter(Message::seq.gt(2000))
        .count()
        .await
        .unwrap()
        > 0;
    json!({"messages": Message::filter(Message::conversation_id.eq(conv)).count().await.unwrap(),
        "message_count": c.message_count, "open_transactions": open})
}
