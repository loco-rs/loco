//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! Anchors of SPEC 5.1 plus the generated rows of 5.2 (scale 1 sizes; larger scales multiply the
//! generated counts). Timestamps are written in the text form ActiveRecord reads.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Duration, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00";

pub fn now() -> NaiveDateTime {
    NaiveDateTime::parse_from_str(NOW, "%Y-%m-%d %H:%M:%S%.f").unwrap()
}

pub fn ts(t: NaiveDateTime) -> String {
    t.format(if t.and_utc().timestamp_subsec_micros() == 0 {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d %H:%M:%S%.6f"
    })
    .to_string()
}

/// `U(k)` of SPEC 1.1.
pub fn u(k: u64) -> String {
    format!("00000000-0000-4000-8000-{k:012x}")
}

/// `A(n)` of SPEC 5.1.
pub fn a(n: u64) -> String {
    u(0x1_0000_0000 + n)
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    pub fn pct(&mut self, p: u64) -> bool {
        self.below(1000) < p
    }
    pub fn uuid(&mut self) -> String {
        let hi = self.next();
        let lo = self.next();
        let mut h = format!("{hi:016x}{lo:016x}");
        h.replace_range(12..13, "4");
        h.replace_range(16..17, ["8", "9", "a", "b"][(lo & 3) as usize]);
        format!(
            "{}-{}-{}-{}-{}",
            &h[0..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..32]
        )
    }
}

const WORDS: &[&str] = &[
    "ship", "review", "deploy", "lunch", "standup", "ticket", "build", "green", "red", "merge",
    "release", "rollback", "coffee", "demo", "sync", "notes", "roadmap", "bug", "fix", "thanks",
];

const NAMES: &[&str] = &[
    "Ana Ruiz",
    "Zoë Müller",
    "Ørjan",
    "李雷",
    "محمد",
    "Café Owner",
    "Cafe\u{301} NFD",
    "𝔘𝔫𝔦",
    "👩‍💻 dev",
    "O'Brien",
    "שלום",
    "Plain",
];

const EMOJI: &[&str] = &["👍", "🎉", "❤️", ":+1:", "😀", "👩‍💻", ":pizza:", "🔥"];

type Conn = SqliteConnection;

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    sqlx::query("BEGIN").execute(&mut c).await?;
    let mut g = Gen {
        c,
        rng: Rng::new(seed),
        now: now(),
        scale: scale.max(1) as u64,
        cn: 0,
    };
    g.run().await?;
    sqlx::query("COMMIT").execute(&mut g.c).await?;
    Ok(())
}

struct Gen {
    c: Conn,
    rng: Rng,
    now: NaiveDateTime,
    scale: u64,
    cn: u64,
}

struct Msg {
    id: String,
    seq: i64,
    sender: String,
    parent: Option<String>,
    body: Option<String>,
    cmid: Option<String>,
    reply_count: i32,
    edited_at: Option<NaiveDateTime>,
    deleted_at: Option<NaiveDateTime>,
    created: NaiveDateTime,
}

impl Gen {
    fn t(&self, secs_ago: i64) -> NaiveDateTime {
        self.now - Duration::seconds(secs_ago)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "one parameter per `users` column; a params struct would only rename them"
    )]
    async fn user(
        &mut self,
        id: &str,
        ws: i64,
        handle: &str,
        name: &str,
        email: Option<&str>,
        bot: bool,
        deact: bool,
    ) -> Result<(), sqlx::Error> {
        let n = ts(self.now);
        let d = if deact { Some(n.clone()) } else { None };
        sqlx::query("INSERT INTO users (id, workspace_id, handle, display_name, email, is_bot, deactivated_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(ws).bind(handle).bind(name).bind(email).bind(bot).bind(d).bind(&n).bind(&n)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn device(&mut self, user: &str, token: &str, platform: &str) -> Result<(), sqlx::Error> {
        let n = ts(self.now);
        sqlx::query("INSERT INTO devices (user_id, token, platform, last_seen_at, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(user).bind(token).bind(platform).bind(&n).bind(&n).bind(&n)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn conv(
        &mut self,
        id: &str,
        ws: i64,
        kind: &str,
        title: Option<&str>,
        dm_key: Option<&str>,
        archived: bool,
    ) -> Result<(), sqlx::Error> {
        let n = ts(self.now);
        sqlx::query("INSERT INTO conversations (id, workspace_id, kind, title, dm_key, last_message_seq, last_message_at, message_count, archived, created_at, updated_at) VALUES (?,?,?,?,?,0,NULL,0,?,?,?)")
            .bind(id).bind(ws).bind(kind).bind(title).bind(dm_key).bind(archived).bind(&n).bind(&n)
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn member(
        &mut self,
        conv: &str,
        user: &str,
        role: &str,
        muted: bool,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO memberships (conversation_id, user_id, role, last_read_seq, muted, joined_at) VALUES (?,?,?,0,?,?)")
            .bind(conv).bind(user).bind(role).bind(muted).bind(ts(self.t(86400 * 30)))
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn set_read(&mut self, conv: &str, user: &str, n: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE memberships SET last_read_seq = ? WHERE conversation_id = ? AND user_id = ?",
        )
        .bind(n)
        .bind(conv)
        .bind(user)
        .execute(&mut self.c)
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn msg(&mut self, conv: &str, m: &Msg) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO messages (id, conversation_id, seq, sender_id, parent_id, body, client_msg_id, reply_count, edited_at, deleted_at, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(&m.id).bind(conv).bind(m.seq).bind(&m.sender).bind(&m.parent).bind(&m.body).bind(&m.cmid)
            .bind(m.reply_count).bind(m.edited_at.map(ts)).bind(m.deleted_at.map(ts)).bind(ts(m.created))
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn counters(
        &mut self,
        conv: &str,
        count: i64,
        last_seq: i64,
        last_at: Option<NaiveDateTime>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE conversations SET message_count = ?, last_message_seq = ?, last_message_at = ? WHERE id = ?")
            .bind(count).bind(last_seq).bind(last_at.map(ts)).bind(conv).execute(&mut self.c).await?;
        Ok(())
    }

    async fn reaction(
        &mut self,
        msg: &str,
        user: &str,
        emoji: &str,
        at: NaiveDateTime,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT OR IGNORE INTO reactions (message_id, user_id, emoji, created_at) VALUES (?,?,?,?)")
            .bind(msg).bind(user).bind(emoji).bind(ts(at)).execute(&mut self.c).await?;
        Ok(())
    }

    async fn mention(&mut self, msg: &str, user: &str) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT OR IGNORE INTO mentions (message_id, user_id) VALUES (?,?)")
            .bind(msg)
            .bind(user)
            .execute(&mut self.c)
            .await?;
        Ok(())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "one parameter per `attachments` column; a params struct would only rename them"
    )]
    async fn attachment(
        &mut self,
        id: &str,
        msg: &str,
        name: &str,
        ctype: &str,
        size: i64,
        sha: &str,
        meta: Option<&str>,
        thumb: Option<Vec<u8>>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO attachments (id, message_id, filename, content_type, byte_size, sha256, metadata, thumbnail, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(msg).bind(name).bind(ctype).bind(size).bind(sha).bind(meta).bind(thumb).bind(ts(self.now))
            .execute(&mut self.c).await?;
        Ok(())
    }

    async fn edit(
        &mut self,
        msg: &str,
        no: i32,
        prev: &str,
        at: NaiveDateTime,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO message_edits (message_id, edit_no, previous_body, edited_at) VALUES (?,?,?,?)")
            .bind(msg).bind(no).bind(prev).bind(ts(at)).execute(&mut self.c).await?;
        Ok(())
    }

    fn sha(&mut self) -> String {
        format!(
            "{:016x}{:016x}{:016x}{:016x}",
            self.rng.next(),
            self.rng.next(),
            self.rng.next(),
            self.rng.next()
        )
    }

    fn body(&mut self, i: u64) -> String {
        let n = 2 + self.rng.below(8);
        let mut s = String::new();
        for k in 0..n {
            if k > 0 {
                s.push(' ');
            }
            s.push_str(WORDS[self.rng.below(WORDS.len() as u64) as usize]);
        }
        match i % 97 {
            11 => s.push_str(" 50%_off"),
            23 => s.push_str(" path a\\b"),
            37 => s.push_str(" it's \"quoted\""),
            53 => s.push_str(" 👩‍💻 Cafe\u{301}"),
            _ => {}
        }
        s
    }

    /// Generate `n` messages of conversation `conv` among `members` (handles for mentions) and write
    /// them with their reactions, mentions, attachments and edits. `first_seq_time` is the start.
    /// Returns nothing; the counters are updated at the end.
    async fn fill(
        &mut self,
        conv: &str,
        members: &[(String, String)],
        n: u64,
        rich: bool,
    ) -> Result<(), sqlx::Error> {
        if n == 0 || members.is_empty() {
            return Ok(());
        }
        self.cn += 1;
        let cn = self.cn;
        let split = n * 95 / 100;
        let mut t = self.t(86400 * 365 * 5);
        let mut msgs: Vec<Msg> = Vec::with_capacity(n as usize);
        let mut roots: Vec<usize> = Vec::new();
        let mut burst = 0;
        for i in 0..n {
            if i == split {
                t = self.t(86400 * 6);
            }
            if burst == 0 {
                let span = if i < split {
                    (86400 * 365 * 49 / 10) / split.max(1)
                } else {
                    (86400 * 6) / (n - split).max(1)
                };
                t += Duration::seconds(1 + self.rng.below(span.max(1)) as i64);
                burst = if self.rng.pct(300) {
                    1 + self.rng.below(50)
                } else {
                    1
                };
            }
            burst -= 1;
            let seq = i as i64 + 1;
            let sender = members[self.rng.below(members.len() as u64) as usize]
                .0
                .clone();
            let parent = if i > 0 && !roots.is_empty() && self.rng.pct(80) {
                Some(roots[self.rng.below(roots.len() as u64) as usize])
            } else {
                None
            };
            let deleted = self.rng.pct(20);
            let body = if deleted { None } else { Some(self.body(i)) };
            let cmid = if t >= self.now - Duration::days(365 * 4) && self.rng.pct(700) {
                Some(format!("c{cn}-{seq}"))
            } else {
                None
            };
            let mut m = Msg {
                id: self.rng.uuid(),
                seq,
                sender,
                parent: None,
                body,
                cmid,
                reply_count: 0,
                edited_at: None,
                deleted_at: if deleted {
                    Some((t + Duration::seconds(60)).min(self.now))
                } else {
                    None
                },
                created: t,
            };
            if let Some(p) = parent {
                m.parent = Some(msgs[p].id.clone());
                if !deleted {
                    msgs[p].reply_count += 1;
                }
            } else {
                roots.push(msgs.len());
            }
            msgs.push(m);
        }
        let last = msgs.last().map(|m| (m.seq, m.created));
        for m in &msgs {
            self.msg_deferred(conv, m).await?;
        }
        // children rows
        for m in &msgs {
            if m.deleted_at.is_some() {
                continue;
            }
            if self.rng.pct(500) {
                let k = 1 + self.rng.below(2);
                for _ in 0..k {
                    let who = members[self.rng.below(members.len() as u64) as usize]
                        .0
                        .clone();
                    let e = if self.rng.pct(700) {
                        "👍"
                    } else {
                        EMOJI[self.rng.below(EMOJI.len() as u64) as usize]
                    };
                    self.reaction(&m.id, &who, e, m.created).await?;
                }
            }
            if self.rng.pct(75) {
                let who = &members[self.rng.below(members.len() as u64) as usize];
                let (wid, wh) = (who.0.clone(), who.1.clone());
                self.mention(&m.id, &wid).await?;
                sqlx::query("UPDATE messages SET body = body || ? WHERE id = ?")
                    .bind(format!(" @{wh}"))
                    .bind(&m.id)
                    .execute(&mut self.c)
                    .await?;
            }
            if self.rng.pct(if rich { 100 } else { 50 }) {
                let id = self.rng.uuid();
                let sha = self.sha();
                let size = self.rng.below(5_000_000) as i64;
                let thumb: Option<Vec<u8>> = match self.rng.below(4) {
                    0 => None,
                    1 => Some(vec![]),
                    _ => Some((0..self.rng.below(256)).map(|b| b as u8).collect()),
                };
                let meta = match self.rng.below(4) {
                    0 => None,
                    1 => Some("{}".to_string()),
                    2 => Some(format!(
                        "{{\"width\":{},\"height\":{}}}",
                        self.rng.below(5000),
                        self.rng.below(5000)
                    )),
                    _ => Some(
                        "{\"a\":{\"b\":[1,2,{\"c\":null}]},\"n\":9007199254740991}".to_string(),
                    ),
                };
                self.attachment(
                    &id,
                    &m.id,
                    &format!("f{}.bin", m.seq),
                    "application/octet-stream",
                    size,
                    &sha,
                    meta.as_deref(),
                    thumb,
                )
                .await?;
            }
            if self.rng.pct(if rich { 50 } else { 20 }) {
                let k = 1 + self.rng.below(5) as i32;
                let mut at = m.created;
                let mut prev = m.body.clone().unwrap_or_default();
                for no in 1..=k {
                    at = (at + Duration::minutes(5)).min(self.now);
                    self.edit(&m.id, no, &prev, at).await?;
                    prev = format!("{prev} (v{no})");
                }
                sqlx::query("UPDATE messages SET edited_at = ? WHERE id = ?")
                    .bind(ts(at))
                    .bind(&m.id)
                    .execute(&mut self.c)
                    .await?;
            }
        }
        let (ls, la) = last.unwrap();
        self.counters(conv, n as i64, ls, Some(la)).await
    }

    /// Insert a message whose `parent_id` may reference a message inserted earlier (parents have lower seq).
    async fn msg_deferred(&mut self, conv: &str, m: &Msg) -> Result<(), sqlx::Error> {
        self.msg(conv, m).await
    }

    async fn run(&mut self) -> Result<(), sqlx::Error> {
        let n = ts(self.now);
        for (id, slug, name) in [
            (1, "tiny", "Tiny"),
            (2, "acme", "Acme"),
            (3, "bulk", "Bulk"),
        ] {
            sqlx::query("INSERT INTO workspaces (id, slug, name, created_at) VALUES (?,?,?,?)")
                .bind(id as i64)
                .bind(slug)
                .bind(name)
                .bind(&n)
                .execute(&mut self.c)
                .await?;
        }
        self.tiny().await?;
        self.acme_anchors().await?;
        self.generated().await?;
        Ok(())
    }

    async fn tiny(&mut self) -> Result<(), sqlx::Error> {
        for (k, h) in [(1, "tiny_a"), (2, "tiny_b"), (3, "tiny_c")] {
            self.user(
                &a(k),
                1,
                h,
                h,
                Some(&format!("{h}@tiny.test")),
                false,
                false,
            )
            .await?;
        }
        for (u1, t, p) in [
            (1, "tok-a1", "ios"),
            (1, "tok-a2", "android"),
            (2, "tok-b1", "web"),
        ] {
            self.device(&a(u1), t, p).await?;
        }
        self.conv(&a(11), 1, "channel", Some("tiny-general"), None, false)
            .await?;
        self.conv(&a(12), 1, "group", Some("tiny-quiet"), None, false)
            .await?;
        for (k, role) in [(1, "owner"), (2, "member"), (3, "member")] {
            self.member(&a(11), &a(k), role, false).await?;
        }
        self.member(&a(12), &a(1), "owner", false).await?;
        self.member(&a(12), &a(2), "member", false).await?;
        // seq: (sender, parent seq, body, deleted)
        let rows: [(u64, Option<usize>, Option<&str>); 6] = [
            (1, None, Some("hello")),
            (2, Some(1), Some("hi")),
            (3, Some(1), Some("hey @tiny_a")),
            (2, None, Some("lunch?")),
            (3, None, None),
            (1, Some(4), Some("yes")),
        ];
        let mut ids: Vec<String> = Vec::new();
        let mut replies = [0i32; 7];
        for (i, (_, p, b)) in rows.iter().enumerate() {
            if let (Some(p), true) = (p, !(i == 4))
                && b.is_some()
            {
                replies[*p] += 1;
            }
        }
        for (i, (s, p, b)) in rows.iter().enumerate() {
            let seq = i as i64 + 1;
            let id = a(0x1000 + seq as u64);
            let created = self.now - Duration::hours(6) + Duration::minutes(seq);
            let m = Msg {
                id: id.clone(),
                seq,
                sender: a(*s),
                parent: p.map(|p| ids[p - 1].clone()),
                body: b.map(String::from),
                cmid: None,
                reply_count: replies[seq as usize],
                edited_at: None,
                deleted_at: if b.is_none() {
                    Some(created + Duration::minutes(1))
                } else {
                    None
                },
                created,
            };
            self.msg(&a(11), &m).await?;
            ids.push(id);
        }
        for (m, user, e) in [
            (1, 2, "👍"),
            (1, 3, "👍"),
            (1, 3, "🎉"),
            (2, 1, "👍"),
            (4, 1, ":pizza:"),
        ] {
            let at = self.now - Duration::hours(5);
            self.reaction(&ids[m - 1], &a(user), e, at).await?;
        }
        self.mention(&ids[2], &a(1)).await?;
        let last = self.now - Duration::hours(6) + Duration::minutes(6);
        self.counters(&a(11), 6, 6, Some(last)).await
    }

    /// Returns the (id, handle) of every generated acme user, active non-bot ones flagged by position.
    async fn acme_anchors(&mut self) -> Result<(), sqlx::Error> {
        let users = [
            (101, "alice", "Alice"),
            (102, "bob", "Bob"),
            (103, "carol", "Carol"),
            (104, "dave", "Dave"),
            (105, "erin", "Erin"),
            (106, "zoe", "Zoë 🦊"),
            (107, "bot", "Bot"),
        ];
        for (k, h, name) in users {
            let email = format!("{h}@acme.test");
            self.user(
                &a(k),
                2,
                h,
                name,
                if h == "bot" { None } else { Some(&email) },
                h == "bot",
                false,
            )
            .await?;
        }
        for k in 1..=32u64 {
            let h = format!("race{k:02}");
            self.user(
                &a(500 + k),
                2,
                &h,
                &h,
                Some(&format!("{h}@acme.test")),
                false,
                false,
            )
            .await?;
        }
        for (t, p) in [
            ("dave-d1", "ios"),
            ("dave-d2", "android"),
            ("dave-d3", "web"),
        ] {
            self.device(&a(104), t, p).await?;
        }
        Ok(())
    }

    async fn generated(&mut self) -> Result<(), sqlx::Error> {
        let sc = self.scale;
        // ---- generated users -------------------------------------------------------------
        let total = 3000 * sc;
        let mut acme_active: Vec<(String, String)> = Vec::new();
        let mut bulk_active: Vec<(String, String)> = Vec::new();
        let mut prev_id = String::new();
        for i in 0..total {
            let ws: i64 = if i % 10 < 7 { 2 } else { 3 };
            let mut id = self.rng.uuid();
            if i % 50 == 1 && !prev_id.is_empty() {
                let mut s = prev_id.clone();
                let last = s.pop().unwrap();
                s.push(if last == '0' { '1' } else { '0' });
                id = s;
            }
            if i % 7 == 3 {
                id.replace_range(0..1, "0");
            }
            if i % 11 == 5 {
                id.replace_range(0..1, "f");
            }
            prev_id = id.clone();
            let bot = i % 50 == 0;
            let deact = !bot && i % 100 >= 97;
            let handle = format!("u{i:06}");
            let name = NAMES[(i as usize) % NAMES.len()];
            let email = if bot {
                None
            } else {
                Some(format!("{handle}@x.test"))
            };
            self.user(&id, ws, &handle, name, email.as_deref(), bot, deact)
                .await?;
            if !deact && !bot {
                if ws == 2 {
                    acme_active.push((id.clone(), handle.clone()))
                } else {
                    bulk_active.push((id.clone(), handle.clone()))
                }
                let nd = match self.rng.below(10) {
                    0..=2 => 0,
                    3..=6 => 1,
                    7..=8 => 2,
                    _ => 3 + self.rng.below(2),
                };
                for d in 0..nd {
                    let tok = format!("g{i}-{d}");
                    self.device(
                        &id,
                        &tok,
                        ["ios", "android", "web"][(i as usize + d as usize) % 3],
                    )
                    .await?;
                }
            }
        }
        for (k, (id, _)) in acme_active.iter().take(200).enumerate() {
            let tok = format!("dev-{:04}", k + 1);
            self.device(id, &tok, "android").await?;
        }
        // ---- acme anchor conversations ---------------------------------------------------
        let alice = (a(101), "alice".to_string());
        let bob = (a(102), "bob".to_string());
        let carol = (a(103), "carol".to_string());
        let dave = (a(104), "dave".to_string());
        let erin = (a(105), "erin".to_string());
        let zoe = (a(106), "zoe".to_string());
        let bot = (a(107), "bot".to_string());
        let anchors = [&alice, &bob, &carol, &dave, &erin, &zoe, &bot];

        // acme-general: 7 anchors + 1,000 generated members (300 of the 1,000 smallest ids)
        let mut sorted = acme_active.clone();
        sorted.sort();
        let smallest: Vec<(String, String)> = sorted.iter().take(1000).cloned().collect();
        let rest: Vec<(String, String)> = sorted.iter().skip(1000).cloned().collect();
        self.conv(&a(201), 2, "channel", Some("acme-general"), None, false)
            .await?;
        let mut gen_members: Vec<(String, String)> = smallest.iter().take(300).cloned().collect();
        gen_members.extend(rest.iter().take(700).cloned());
        let mut all: Vec<(String, String)> = anchors.iter().map(|x| (*x).clone()).collect();
        for (k, m) in all.iter().enumerate() {
            self.member(
                &a(201),
                &m.0,
                if k == 0 { "owner" } else { "member" },
                false,
            )
            .await?;
        }
        for m in &gen_members {
            self.member(&a(201), &m.0, "member", false).await?;
        }
        all.extend(gen_members.iter().take(20).cloned());
        let mut msgs: Vec<Msg> = Vec::new();
        for i in 0..500i64 {
            let seq = i + 1;
            let who = &all[(self.rng.below(all.len() as u64)) as usize];
            let created = self.t(86400 * 20) + Duration::seconds(seq * 30);
            let (id, body) = if seq == 250 {
                (a(321), "popular".to_string())
            } else {
                (self.rng.uuid(), self.body(i as u64))
            };
            msgs.push(Msg {
                id,
                seq,
                sender: who.0.clone(),
                parent: None,
                body: Some(body),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created,
            });
        }
        for m in &msgs {
            self.msg(&a(201), m).await?;
        }
        // reactions on `popular`: 👍×40, 🎉×40, ❤️×12, :+1:×3 by distinct generated members
        for (e, k) in [("👍", 40usize), ("🎉", 40), ("❤️", 12), (":+1:", 3)] {
            for who in gen_members.iter().take(k) {
                self.reaction(&a(321), &who.0, e, self.now).await?;
            }
        }
        // alice mentions in acme-general
        for m in msgs
            .iter()
            .filter(|m| m.seq % 25 == 0 && m.sender != a(101))
        {
            self.mention(&m.id, &a(101)).await?;
        }
        self.counters(&a(201), 500, 500, Some(msgs[499].created))
            .await?;
        self.set_read(&a(201), &a(101), 480).await?;

        // acme-history: alice+bob, 1,050 messages, created_at +1s every 10 messages
        self.conv(&a(202), 2, "channel", Some("acme-history"), None, false)
            .await?;
        self.member(&a(202), &a(101), "owner", false).await?;
        self.member(&a(202), &a(102), "member", false).await?;
        let base = self.now - Duration::days(2);
        for i in 0..1050i64 {
            let seq = i + 1;
            let sender = if seq % 2 == 1 { a(102) } else { a(101) };
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender,
                parent: None,
                body: Some(format!("history {seq}")),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: base + Duration::seconds(i / 10),
            };
            self.msg(&a(202), &m).await?;
        }
        self.counters(&a(202), 1050, 1050, Some(base + Duration::seconds(104)))
            .await?;
        self.set_read(&a(202), &a(101), 1000).await?;
        self.set_read(&a(202), &a(102), 1050).await?;

        // acme-thread
        self.conv(&a(203), 2, "channel", Some("acme-thread"), None, false)
            .await?;
        for (k, who, role) in [
            (101u64, 0, "owner"),
            (102, 1, "member"),
            (103, 2, "member"),
            (104, 3, "member"),
        ] {
            let _ = who;
            self.member(&a(203), &a(k), role, false).await?;
        }
        let tb = self.now - Duration::hours(3);
        let root = Msg {
            id: a(301),
            seq: 1,
            sender: a(101),
            parent: None,
            body: Some("thread-root".into()),
            cmid: None,
            reply_count: 22,
            edited_at: None,
            deleted_at: None,
            created: tb,
        };
        self.msg(&a(203), &root).await?;
        for r in 1..=25i64 {
            let seq = r + 1;
            let del = matches!(r, 5 | 10 | 15);
            let created = tb + Duration::minutes(seq);
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender: if r % 2 == 1 { a(102) } else { a(103) },
                parent: Some(a(301)),
                body: if del {
                    None
                } else {
                    Some(format!("reply {r}"))
                },
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: if del {
                    Some(created + Duration::minutes(1))
                } else {
                    None
                },
                created,
            };
            self.msg(&a(203), &m).await?;
        }
        self.counters(&a(203), 26, 26, Some(tb + Duration::minutes(26)))
            .await?;

        // acme-search
        self.conv(&a(204), 2, "channel", Some("acme-search"), None, false)
            .await?;
        self.member(&a(204), &a(101), "owner", false).await?;
        self.member(&a(204), &a(102), "member", false).await?;
        self.member(&a(204), &a(104), "member", false).await?;
        let bodies = [
            "Café open",
            "CAFÉ OPEN",
            "cafe open",
            "Cafe\u{301}",
            "50%_off today",
            "50% off today",
            "500_off",
            "path a\\b",
            "path a\\\\b",
            "percent %",
            "under_score",
            "",
        ];
        let sb = self.now - Duration::hours(1);
        for (i, b) in bodies.iter().enumerate() {
            let seq = i as i64 + 1;
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender: a(101),
                parent: None,
                body: Some((*b).to_string()),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: sb + Duration::seconds(seq),
            };
            self.msg(&a(204), &m).await?;
        }
        self.counters(&a(204), 12, 12, Some(sb + Duration::seconds(12)))
            .await?;

        // acme-files
        self.conv(&a(205), 2, "channel", Some("acme-files"), None, false)
            .await?;
        self.member(&a(205), &a(101), "owner", false).await?;
        self.member(&a(205), &a(102), "member", false).await?;
        self.member(&a(205), &a(104), "member", false).await?;
        let fb = self.now - Duration::hours(2);
        let m = Msg {
            id: a(311),
            seq: 1,
            sender: a(101),
            parent: None,
            body: None,
            cmid: None,
            reply_count: 0,
            edited_at: None,
            deleted_at: None,
            created: fb,
        };
        self.msg(&a(205), &m).await?;
        self.counters(&a(205), 1, 1, Some(fb)).await?;
        let shas = [
            &"1".repeat(64),
            &"2".repeat(64),
            &"3".repeat(64),
            &"4".repeat(64),
        ]
        .map(|s| s.to_string());
        self.attachment(
            &a(401),
            &a(311),
            "report.pdf",
            "application/pdf",
            123456,
            &shas[0],
            Some("{\"pages\":12,\"author\":\"Ålice\"}"),
            Some((0u8..16).collect()),
        )
        .await?;
        self.attachment(
            &a(402),
            &a(311),
            "photo.jpg",
            "image/jpeg",
            2345678,
            &shas[1],
            Some("{\"width\":4032,\"height\":3024,\"exif\":{\"iso\":100,\"lens\":null}}"),
            None,
        )
        .await?;
        self.attachment(
            &a(403),
            &a(311),
            "empty.bin",
            "application/octet-stream",
            0,
            &shas[2],
            Some("{}"),
            Some(vec![]),
        )
        .await?;
        self.attachment(
            &a(404),
            &a(311),
            "huge.iso",
            "application/x-iso9660-image",
            5368709120,
            &shas[3],
            None,
            None,
        )
        .await?;

        // acme-purge: 2,345 messages, 100 thread replies
        self.conv(&a(206), 2, "channel", Some("acme-purge"), None, false)
            .await?;
        let purge_members: Vec<(String, String)> = vec![alice.clone(), bob.clone(), carol.clone()];
        for (k, m) in purge_members.iter().enumerate() {
            self.member(
                &a(206),
                &m.0,
                if k == 0 { "owner" } else { "member" },
                false,
            )
            .await?;
        }
        self.fill_purge(&purge_members).await?;

        // acme-drifted: 40 messages, message_count 37, last_message_seq 39
        self.conv(&a(207), 2, "channel", Some("acme-drifted"), None, false)
            .await?;
        self.member(&a(207), &a(101), "owner", false).await?;
        let db = self.now - Duration::days(10);
        for seq in 1..=40i64 {
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender: a(101),
                parent: None,
                body: Some(format!("drift {seq}")),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: db + Duration::minutes(seq),
            };
            self.msg(&a(207), &m).await?;
        }
        self.counters(&a(207), 37, 39, Some(db + Duration::minutes(39)))
            .await?;

        // DM alice-bob and group acme-ops
        let dm_key = format!("{}:{}", a(101), a(102));
        self.conv(&a(208), 2, "dm", None, Some(&dm_key), false)
            .await?;
        self.member(&a(208), &a(101), "owner", false).await?;
        self.member(&a(208), &a(102), "member", false).await?;
        let dmb = self.now - Duration::days(3);
        for seq in 1..=30i64 {
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender: if seq % 2 == 1 { a(101) } else { a(102) },
                parent: None,
                body: Some(format!("dm {seq}")),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: dmb + Duration::minutes(seq),
            };
            self.msg(&a(208), &m).await?;
        }
        self.counters(&a(208), 30, 30, Some(dmb + Duration::minutes(30)))
            .await?;
        self.conv(&a(209), 2, "group", Some("acme-ops"), None, false)
            .await?;
        self.member(&a(209), &a(101), "owner", true).await?;
        for (k, joined) in [(102u64, 1i64), (103, 2), (104, 3)] {
            let _ = joined;
            self.member(&a(209), &a(k), "member", false).await?;
        }
        let ob = self.now - Duration::days(4);
        for seq in 1..=200i64 {
            let who = [a(101), a(102), a(103), a(104)][(seq % 4) as usize].clone();
            let mut body = format!("ops {seq}");
            if seq % 40 == 0 {
                body.push_str(" @alice");
            }
            let id = self.rng.uuid();
            let m = Msg {
                id: id.clone(),
                seq,
                sender: who.clone(),
                parent: None,
                body: Some(body),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: ob + Duration::minutes(seq),
            };
            self.msg(&a(209), &m).await?;
            if seq % 40 == 0 && who != a(101) {
                self.mention(&id, &a(101)).await?;
            }
        }
        self.counters(&a(209), 200, 200, Some(ob + Duration::minutes(200)))
            .await?;
        for (k, jt) in [(102u64, 10i64), (103, 20), (104, 30)] {
            sqlx::query(
                "UPDATE memberships SET joined_at = ? WHERE conversation_id = ? AND user_id = ?",
            )
            .bind(ts(self.t(86400 * 20) + Duration::minutes(jt)))
            .bind(a(209))
            .bind(a(k))
            .execute(&mut self.c)
            .await?;
        }
        // acme-general memberships for dave (5 in total: general, thread, search, files, ops)
        self.conv(&a(210), 2, "channel", Some("acme-race"), None, false)
            .await?;
        self.member(&a(210), &a(101), "owner", false).await?;
        for k in 1..=32u64 {
            self.member(&a(210), &a(500 + k), "member", false).await?;
        }
        let rb = self.now - Duration::hours(12);
        for seq in 1..=10i64 {
            let m = Msg {
                id: self.rng.uuid(),
                seq,
                sender: a(101),
                parent: None,
                body: Some(format!("race {seq}")),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: rb + Duration::minutes(seq),
            };
            self.msg(&a(210), &m).await?;
        }
        self.counters(&a(210), 10, 10, Some(rb + Duration::minutes(10)))
            .await?;

        // ---- generated conversations (600 x scale) ------------------------------------------
        self.generated_conversations(&acme_active, &bulk_active)
            .await
    }

    async fn fill_purge(&mut self, members: &[(String, String)]) -> Result<(), sqlx::Error> {
        let conv = a(206);
        let pb = self.now - Duration::days(30);
        let mut ids: Vec<String> = Vec::new();
        let mut roots_after: Vec<usize> = Vec::new();
        for i in 0..2345i64 {
            let seq = i + 1;
            let parent = if i >= 2245 {
                Some(roots_after[(self.rng.below(roots_after.len() as u64)) as usize])
            } else {
                None
            };
            let id = self.rng.uuid();
            let sender = members[(seq as usize) % members.len()].0.clone();
            let m = Msg {
                id: id.clone(),
                seq,
                sender,
                parent: parent.map(|p| ids[p].clone()),
                body: Some(format!("purge {seq}")),
                cmid: None,
                reply_count: 0,
                edited_at: None,
                deleted_at: None,
                created: pb + Duration::minutes(seq),
            };
            self.msg(&conv, &m).await?;
            if let Some(p) = parent {
                sqlx::query("UPDATE messages SET reply_count = reply_count + 1 WHERE id = ?")
                    .bind(&ids[p])
                    .execute(&mut self.c)
                    .await?;
            } else {
                roots_after.push(ids.len());
            }
            ids.push(id.clone());
            for _ in 0..self.rng.below(4) {
                let who = &members[self.rng.below(members.len() as u64) as usize]
                    .0
                    .clone();
                let e = EMOJI[self.rng.below(EMOJI.len() as u64) as usize];
                self.reaction(&id, who, e, m.created).await?;
            }
            for _ in 0..self.rng.below(3) {
                let who = members[self.rng.below(members.len() as u64) as usize]
                    .0
                    .clone();
                self.mention(&id, &who).await?;
            }
            if self.rng.pct(100) {
                let aid = self.rng.uuid();
                let sha = self.sha();
                self.attachment(
                    &aid,
                    &id,
                    &format!("p{seq}.txt"),
                    "text/plain",
                    10,
                    &sha,
                    Some("{}"),
                    None,
                )
                .await?;
            }
            if self.rng.pct(50) {
                let at = m.created + Duration::minutes(1);
                self.edit(&id, 1, &format!("purge {seq}"), at).await?;
                sqlx::query("UPDATE messages SET edited_at = ? WHERE id = ?")
                    .bind(ts(at))
                    .bind(&id)
                    .execute(&mut self.c)
                    .await?;
            }
        }
        self.counters(&conv, 2345, 2345, Some(pb + Duration::minutes(2345)))
            .await
    }

    async fn generated_conversations(
        &mut self,
        acme: &[(String, String)],
        bulk: &[(String, String)],
    ) -> Result<(), sqlx::Error> {
        let sc = self.scale;
        let total = 600 * sc;
        let mut dm_seen: std::collections::HashSet<(String, String)> =
            std::collections::HashSet::new();
        let mut budget_msgs = 200_000 * sc as i64;
        // Zipf-ish message counts over conversations in rank order.
        let harmonic: f64 = (1..=total).map(|k| 1.0 / k as f64).sum();
        let mut channel_rank = 0u64;
        for ci in 0..total {
            let ws: i64 = if ci % 10 < 7 { 2 } else { 3 };
            let pool: &[(String, String)] = if ws == 2 { acme } else { bulk };
            let kind = match ci % 20 {
                0..=11 => "dm",
                12..=16 => "group",
                _ => "channel",
            };
            let id = self.rng.uuid();
            let members: Vec<(String, String)>;
            match kind {
                "dm" => {
                    let mut tries = 0;
                    loop {
                        let x = pool[self.rng.below(pool.len() as u64) as usize].clone();
                        let y = pool[self.rng.below(pool.len() as u64) as usize].clone();
                        tries += 1;
                        if x.0 == y.0 {
                            continue;
                        }
                        let (lo, hi) = if x.0 < y.0 {
                            (x.clone(), y.clone())
                        } else {
                            (y.clone(), x.clone())
                        };
                        if dm_seen.insert((lo.0.clone(), hi.0.clone())) || tries > 50 {
                            members = vec![lo, hi];
                            break;
                        }
                    }
                    let key = format!("{}:{}", members[0].0, members[1].0);
                    // a rare duplicate pair after 50 tries would violate the unique key: skip it
                    let exists: Option<(i64,)> =
                        sqlx::query_as("SELECT 1 FROM conversations WHERE dm_key = ?")
                            .bind(&key)
                            .fetch_optional(&mut self.c)
                            .await?;
                    if exists.is_some() {
                        continue;
                    }
                    self.conv(&id, ws, "dm", None, Some(&key), false).await?;
                }
                "group" => {
                    let k = 3 + self.rng.below(18) as usize;
                    members = self.pick(pool, k);
                    let title = format!("group-{ci}");
                    self.conv(&id, ws, "group", Some(&title), None, ci % 17 == 0)
                        .await?;
                }
                _ => {
                    channel_rank += 1;
                    let k = ((3000 / channel_rank) as usize).clamp(5, pool.len());
                    members = self.pick(pool, k);
                    let title = format!("channel-{ci}");
                    self.conv(&id, ws, "channel", Some(&title), None, false)
                        .await?;
                }
            }
            for (k, m) in members.iter().enumerate() {
                let muted = self.rng.pct(100);
                self.member(&id, &m.0, if k == 0 { "owner" } else { "member" }, muted)
                    .await?;
            }
            let share =
                (200_000.0 * sc as f64 * (1.0 / (ci as f64 + 1.0)) / harmonic).max(3.0) as i64;
            let n = share.min(budget_msgs.max(3)) as u64;
            budget_msgs -= n as i64;
            self.fill(&id, &members, n, false).await?;
            let last: (i64,) =
                sqlx::query_as("SELECT last_message_seq FROM conversations WHERE id = ?")
                    .bind(&id)
                    .fetch_one(&mut self.c)
                    .await?;
            for m in &members {
                let r = self.rng.below(last.0 as u64 + 1) as i64;
                self.set_read(&id, &m.0, r).await?;
            }
        }
        Ok(())
    }

    fn pick(&mut self, pool: &[(String, String)], k: usize) -> Vec<(String, String)> {
        let mut idx: Vec<usize> = (0..pool.len()).collect();
        let k = k.min(idx.len());
        for i in 0..k {
            let j = i + self.rng.below((idx.len() - i) as u64) as usize;
            idx.swap(i, j);
        }
        idx[..k].iter().map(|&i| pool[i].clone()).collect()
    }
}
