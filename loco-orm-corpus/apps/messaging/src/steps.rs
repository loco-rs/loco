//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::r#gen::{a, u};
use crate::schema::{
    Attachment, Conversation, Device, Membership, Mention, Message, Reaction, User, Workspace,
};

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
];

fn uuid(s: &str) -> Uuid {
    s.parse().unwrap()
}

async fn handles(db: &Db) -> HashMap<Uuid, String> {
    User::all(db)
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
        .order_by(Message::seq.desc())
        .limit(50)
        .all(db)
        .await
        .unwrap();
    Value::Array(rows.iter().map(|m| shape(m, &h)).collect())
}

async fn history_ordered(db: &Db) -> Vec<Message> {
    let conv = history(db).await;
    Message::filter(Message::conversation_id.eq(conv))
        .order_by(Message::created_at.asc())
        .order_by(Message::seq.asc())
        .all(db)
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
            .order_by(Message::created_at.asc())
            .order_by(Message::seq.asc())
            .limit(100)
            .all(db)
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
        .order_by(Message::created_at.asc())
        .order_by(Message::seq.asc())
        .limit(100)
        .offset(600)
        .all(db)
        .await
        .unwrap();
    let all = history_ordered(db).await;
    let l6 = &all[599];
    let by_key = Message::filter(Message::conversation_id.eq(conv))
        .filter(
            Message::created_at.gt(l6.created_at)
                | (Message::created_at.eq(l6.created_at) & Message::seq.gt(l6.seq)),
        )
        .order_by(Message::created_at.asc())
        .order_by(Message::seq.asc())
        .limit(100)
        .all(db)
        .await
        .unwrap();
    let o: Vec<i64> = by_offset.iter().map(|m| m.seq).collect();
    let k: Vec<i64> = by_key.iter().map(|m| m.seq).collect();
    json!({"offset_seqs": o, "keyset_seqs": k, "equal": o == k})
}

/// M05 thread_view.
async fn m05(db: &Db) -> Value {
    let h = handles(db).await;
    let root = Message::find(uuid(&a(301)), db).await.unwrap();
    let replies = Message::filter(Message::parent_id.eq(root.id))
        .order_by(Message::seq.asc())
        .all(db)
        .await
        .unwrap();
    json!({"root": shape(&root, &h), "replies": replies.iter().map(|m| shape(m, &h)).collect::<Vec<_>>()})
}

/// R3 unread of `user` in `conv` past `read`.
async fn unread(db: &Db, conv: Uuid, user: Uuid, read: i64) -> i64 {
    Message::filter(Message::conversation_id.eq(conv))
        .filter(Message::seq.gt(read))
        .filter(Message::deleted_at.is_null())
        .filter(Message::sender_id.ne(user))
        .count(db)
        .await
        .unwrap()
}

/// alice's acme memberships joined to their (non-archived) conversations.
async fn alice_acme(db: &Db) -> Vec<(Membership, Conversation)> {
    let alice = uuid(&a(101));
    let ms = Membership::filter(Membership::user_id.eq(alice))
        .all(db)
        .await
        .unwrap();
    let ids: Vec<Uuid> = ms.iter().map(|m| m.conversation_id).collect();
    let convs = Conversation::filter(Conversation::id.in_list(ids))
        .filter(Conversation::workspace_id.eq(2))
        .filter(Conversation::archived.eq(false))
        .all(db)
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
async fn m10(db: &Db) -> Value {
    let rows = Attachment::filter(Attachment::message_id.eq(uuid(&a(311))))
        .order_by(Attachment::filename.asc())
        .all(db)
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

async fn seqs_in(db: &Db, ids: Vec<Uuid>) -> Value {
    if ids.is_empty() {
        return json!({"found": 0, "seqs": []});
    }
    let mut seqs: Vec<i64> = Message::filter(Message::id.in_list(ids))
        .all(db)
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
        .order_by(Message::seq.desc())
        .all(db)
        .await
        .unwrap();
    ids.extend(hist.iter().map(|m| m.id));
    ids.extend((1..=100u64).map(|k| uuid(&u(0x7f_0000 + k))));
    json!({"thousand": seqs_in(db, ids).await, "empty": seqs_in(db, vec![]).await})
}

/// M12 uuid_case_input.
async fn m12(db: &Db) -> Value {
    let inputs = [a(205).to_uppercase(), format!("{{{}}}", a(202))];
    let mut out = Vec::new();
    for (i, raw) in inputs.iter().enumerate() {
        let norm = raw.trim_matches(|c| c == '{' || c == '}').to_lowercase();
        let c = Conversation::find(uuid(&norm), db).await.unwrap();
        out.push(json!({"input_index": i, "id": c.id.to_string(), "title": c.title}));
    }
    Value::Array(out)
}

/// M14 reaction_summary.
async fn m14(db: &Db) -> Value {
    let h = handles(db).await;
    let rows = Reaction::filter(Reaction::message_id.eq(uuid(&a(321))))
        .all(db)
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

async fn reactions_of(db: &Db, msg: Uuid, h: &HashMap<Uuid, String>) -> Value {
    let mut rs = Reaction::filter(Reaction::message_id.eq(msg))
        .all(db)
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
            .all(db)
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
        .one(db)
        .await
        .unwrap();
    let mut convs = Conversation::filter(Conversation::workspace_id.eq(*ws.id.get()))
        .all(db)
        .await
        .unwrap();
    convs.sort_by(|x, y| x.title.cmp(&y.title));
    let mut cs = Vec::new();
    for c in convs {
        let roots = Message::filter(Message::conversation_id.eq(c.id))
            .filter(Message::parent_id.is_null())
            .filter(Message::deleted_at.is_null())
            .order_by(Message::seq.asc())
            .all(db)
            .await
            .unwrap();
        let mut ms = Vec::new();
        for m in roots {
            let replies = Message::filter(Message::parent_id.eq(m.id))
                .order_by(Message::seq.asc())
                .all(db)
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

async fn inbox(db: &Db, handle: &str) -> Value {
    let user = User::filter(User::handle.eq(handle)).one(db).await.unwrap();
    let ids: Vec<Uuid> = Mention::filter(Mention::user_id.eq(user.id))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.message_id)
        .collect();
    if ids.is_empty() {
        return json!([]);
    }
    let msgs = Message::filter(Message::id.in_list(ids))
        .order_by(Message::created_at.desc())
        .order_by(Message::seq.desc())
        .order_by(Message::id.asc())
        .limit(20)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for m in msgs {
        let c = Conversation::find(m.conversation_id, db).await.unwrap();
        out.push(json!({"conversation": c.title, "seq": m.seq, "body": m.body}));
    }
    Value::Array(out)
}

/// M07 mentions_inbox.
async fn m07(db: &Db) -> Value {
    json!({"tiny": inbox(db, "tiny_a").await, "acme": inbox(db, "alice").await})
}

async fn search_seqs(db: &Db, needle: &str) -> Vec<i64> {
    let mut v: Vec<i64> = Message::filter(Message::conversation_id.eq(uuid(&a(204))))
        .filter(Message::body.contains(needle))
        .all(db)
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
async fn m13(db: &Db) -> Value {
    let all = Attachment::filter(Attachment::metadata.is_not_null())
        .all(db)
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
            .all(db)
            .await
            .unwrap()
        {
            conv_of.insert(m.id, m.conversation_id);
        }
    }
    let acme: std::collections::HashSet<Uuid> =
        Conversation::filter(Conversation::workspace_id.eq(2))
            .all(db)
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
async fn m15(db: &Db) -> Value {
    let now = crate::r#gen::now();
    let acme: std::collections::HashSet<Uuid> =
        Conversation::filter(Conversation::workspace_id.eq(2))
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
    let rows = Message::filter(
        Message::created_at.ge(now - chrono::Duration::days(7)) & Message::created_at.lt(now),
    )
    .all(db)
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
