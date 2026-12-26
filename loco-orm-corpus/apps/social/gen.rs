//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! SPEC section 5: the anchor rows of 5.1, then bulk rows from id 1000 (5.3) and the shapes of
//! 5.4 that the reads need (ties, deep reply chain, sixth-digit precision, LIKE metacharacters).
//! Timestamps are written as `YYYY-MM-DD HH:MM:SS.ffffff` (CONVENTIONS section 7).

#[path = "../seedvary.rs"]
mod seedvary;

use std::collections::{HashMap, HashSet};

use chrono::{Duration, NaiveDate, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};

type UserRow = (
    i64,
    String,
    Option<String>,
    bool,
    bool,
    Option<NaiveDateTime>,
);

pub fn ts(d: NaiveDateTime) -> String {
    d.format(if d.and_utc().timestamp_subsec_micros() == 0 {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d %H:%M:%S%.6f"
    })
    .to_string()
}

fn dt(y: i32, m: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, mi, s)
        .unwrap()
}

pub fn now() -> NaiveDateTime {
    dt(2025, 7, 1, 0, 0, 0)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// SPEC 2.13: `(hashtags, mention names)`, both lowercased, deduplicated, in order.
pub fn parse(body: &str) -> (Vec<String>, Vec<String>) {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let cs: Vec<char> = body.chars().collect();
    let (mut tags, mut ments) = (Vec::<String>::new(), Vec::<String>::new());
    for (i, &c) in cs.iter().enumerate() {
        if (c != '#' && c != '@') || (i > 0 && word(cs[i - 1])) {
            continue;
        }
        let max = if c == '#' { 100 } else { 30 };
        let run: String = cs[i + 1..]
            .iter()
            .take_while(|&&x| word(x))
            .take(max)
            .collect();
        if run.is_empty() {
            continue;
        }
        let low = run.to_ascii_lowercase();
        let list = if c == '#' { &mut tags } else { &mut ments };
        if !list.contains(&low) {
            list.push(low);
        }
    }
    (tags, ments)
}

struct P {
    id: i64,
    author: i64,
    body: Option<String>,
    created: NaiveDateTime,
    reply_to: Option<i64>,
    root: Option<i64>,
    repost_of: Option<i64>,
    quote_of: Option<i64>,
    vis: i64,
    deleted: Option<NaiveDateTime>,
}

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let mut rng = Rng(seed ^ 0x50C1A1);
    let nowd = now();

    // ---- users -------------------------------------------------------------------------
    let mut uname: HashMap<String, i64> = HashMap::new();
    let mut users: Vec<UserRow> = vec![
        (1, "alice".into(), Some("Alice".into()), false, true, None),
        (
            2,
            "Bob_99".into(),
            Some("Bob 🦀".into()),
            false,
            false,
            None,
        ),
        (3, "carol".into(), None, true, false, None),
        (4, "dave".into(), Some("Dave".into()), false, false, None),
        (5, "eve".into(), Some("Eve".into()), false, false, None),
        (
            6,
            "frank".into(),
            Some("Frank".into()),
            false,
            false,
            Some(dt(2025, 1, 1, 0, 0, 0)),
        ),
        (7, "grace".into(), Some("Grace".into()), false, false, None),
        (
            8,
            "bob_9".into(),
            Some("Bob Nine".into()),
            false,
            false,
            None,
        ),
        (
            9,
            "zoe_fan".into(),
            Some("Zoë 💜".into()),
            false,
            false,
            None,
        ),
    ];
    let nbulk = 1000 * i64::from(scale);
    users.push((
        100,
        "a_b".into(),
        Some("A underscore B".into()),
        false,
        false,
        None,
    ));
    users.push((101, "aXb".into(), Some("A X B".into()), false, false, None));
    let mut private: HashSet<i64> = HashSet::from([3]);
    let mut suspended: HashSet<i64> = HashSet::from([6]);
    for k in 0..nbulk {
        let id = 1000 + k;
        let display = match k % 10 {
            0 => None,
            1 => Some(format!("Üser \u{202e}{k}\u{202c}")),
            2 => Some(format!("e\u{0301}mile {k} 🦀")),
            _ => Some(format!("User {k}")),
        };
        let sus = k % 100 == 7;
        if k % 20 == 0 {
            private.insert(id);
        }
        if sus {
            suspended.insert(id);
        }
        users.push((
            id,
            format!("user_{id}"),
            display,
            k % 20 == 0,
            k % 200 == 3,
            sus.then(|| dt(2025, 2, 1, 0, 0, 0)),
        ));
    }
    for (id, name, display, pr, ver, sus) in &users {
        let created = dt(2018, 5, 1, 0, 0, 0) + Duration::days(*id % 2000);
        sqlx::query("INSERT INTO users (id, username, display_name, bio, private, verified, followers_count, following_count, posts_count, suspended_at, last_seen_at, created_at, updated_at) VALUES (?,?,?,NULL,?,?,0,0,0,?,NULL,?,?)")
            .bind(id).bind(name).bind(display).bind(pr).bind(ver)
            .bind(sus.map(ts)).bind(ts(created)).bind(ts(created))
            .execute(&mut *tx).await?;
        uname.insert(name.to_ascii_lowercase(), *id);
    }
    let bulk_ids: Vec<i64> = (0..nbulk).map(|k| 1000 + k).collect();
    let pick_user = |r: &mut Rng, skew: i32| -> i64 {
        let u = r.unit().powi(skew);
        1000 + ((u * nbulk as f64) as i64).min(nbulk - 1)
    };

    // ---- blocks ------------------------------------------------------------------------
    let mut blocks: HashSet<(i64, i64)> = HashSet::from([(3, 5), (7, 2)]);
    for _ in 0..200 * scale {
        let (a, b) = (pick_user(&mut rng, 1), pick_user(&mut rng, 1));
        if a != b {
            blocks.insert((a, b));
        }
    }
    let blocked =
        |a: i64, b: i64, set: &HashSet<(i64, i64)>| set.contains(&(a, b)) || set.contains(&(b, a));
    let mut block_rows: Vec<(i64, i64)> = blocks.iter().copied().collect();
    block_rows.sort_unstable();
    for (a, b) in &block_rows {
        sqlx::query("INSERT INTO blocks (blocker_id, blocked_id, created_at) VALUES (?,?,?)")
            .bind(a)
            .bind(b)
            .bind(ts(dt(2024, 6, 1, 0, 0, 0)))
            .execute(&mut *tx)
            .await?;
    }

    // ---- follows -----------------------------------------------------------------------
    // (follower, followee, accepted)
    let anchor_follows: [(i64, i64, bool); 12] = [
        (1, 2, true),
        (2, 1, true),
        (1, 3, true),
        (4, 3, false),
        (4, 1, true),
        (5, 1, true),
        (7, 1, true),
        (2, 4, true),
        (4, 2, true),
        (1, 6, true),
        (9, 1, true),
        (8, 2, true),
    ];
    let mut follows: Vec<(i64, i64, bool)> = anchor_follows.to_vec();
    let mut seen: HashSet<(i64, i64)> = follows.iter().map(|f| (f.0, f.1)).collect();
    let push = |f: i64,
                t: i64,
                acc: bool,
                follows: &mut Vec<(i64, i64, bool)>,
                seen: &mut HashSet<(i64, i64)>| {
        if f != t && !blocked(f, t, &blocks) && seen.insert((f, t)) {
            follows.push((f, t, acc));
        }
    };
    // user 1 follows twenty public bulk users (the S.sort.ties authors)
    let tie_authors: Vec<i64> = bulk_ids
        .iter()
        .copied()
        .filter(|u| !private.contains(u) && !suspended.contains(u))
        .take(20)
        .collect();
    for &u in &tie_authors {
        push(1, u, true, &mut follows, &mut seen);
    }
    let celebrity = 1000;
    for &u in &bulk_ids {
        if u % 10 < 3 && u != celebrity {
            let acc = !private.contains(&celebrity);
            push(u, celebrity, acc, &mut follows, &mut seen);
        }
    }
    let mut guard = 0;
    while follows.len() < 20_000 * scale as usize && guard < 10_000_000 {
        guard += 1;
        let (f, t) = (pick_user(&mut rng, 2), pick_user(&mut rng, 3));
        let acc = !(private.contains(&t) && rng.below(2) == 0);
        push(f, t, acc, &mut follows, &mut seen);
    }
    let mut fid = 0;
    for (f, t, acc) in &follows {
        fid += 1;
        let created = dt(2024, 1, 1, 0, 0, 0) + Duration::hours(fid);
        sqlx::query("INSERT INTO follows (id, follower_id, followee_id, status, accepted_at, created_at) VALUES (?,?,?,?,?,?)")
            .bind(fid).bind(f).bind(t).bind(if *acc { "accepted" } else { "pending" })
            .bind(acc.then(|| ts(created + Duration::hours(1)))).bind(ts(created))
            .execute(&mut *tx).await?;
    }

    // ---- mutes -------------------------------------------------------------------------
    let mut mutes: Vec<(i64, i64, Option<NaiveDateTime>)> = vec![
        (1, 4, None),
        (1, 7, Some(nowd - Duration::days(1))),
        (2, 8, Some(nowd + Duration::days(1))),
    ];
    let mut mseen: HashSet<(i64, i64)> = mutes.iter().map(|m| (m.0, m.1)).collect();
    for k in 0..300 * scale as i64 {
        let (a, b) = (pick_user(&mut rng, 1), pick_user(&mut rng, 1));
        if a == b || !mseen.insert((a, b)) {
            continue;
        }
        let exp = match k % 5 {
            0 => Some(nowd - Duration::days(1 + k % 30)),
            1 => Some(nowd + Duration::days(1 + k % 30)),
            _ => None,
        };
        mutes.push((a, b, exp));
    }
    for (i, (u, m, e)) in mutes.iter().enumerate() {
        sqlx::query("INSERT INTO mutes (id, user_id, muted_user_id, expires_at, created_at) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1).bind(u).bind(m).bind(e.map(ts)).bind(ts(dt(2025, 1, 1, 0, 0, 0)))
            .execute(&mut *tx).await?;
    }

    // ---- posts -------------------------------------------------------------------------
    let t = |d: u32, h: u32| dt(2025, 6, 30, h, 0, 0) + Duration::days(i64::from(d));
    let mut posts: Vec<P> = Vec::new();
    let anchor = |id,
                  author,
                  h,
                  body: Option<&str>,
                  reply_to,
                  root,
                  repost_of,
                  quote_of,
                  vis,
                  deleted: Option<NaiveDateTime>| P {
        id,
        author,
        body: body.map(String::from),
        created: t(0, h),
        reply_to,
        root,
        repost_of,
        quote_of,
        vis,
        deleted,
    };
    posts.push(anchor(
        1,
        1,
        10,
        Some("Hello #Rust and #rust world @Bob_99"),
        None,
        None,
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        2,
        2,
        11,
        Some("Replying @alice"),
        Some(1),
        Some(1),
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        3,
        1,
        12,
        Some("Nested reply #Threads"),
        Some(2),
        Some(1),
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        4,
        3,
        12,
        Some("Private thoughts"),
        None,
        None,
        None,
        None,
        1,
        None,
    ));
    posts.push(anchor(5, 2, 12, None, None, None, Some(1), None, 0, None));
    posts.push(anchor(
        6,
        4,
        13,
        Some("Quoting this #rust"),
        None,
        None,
        None,
        Some(1),
        0,
        None,
    ));
    posts.push(anchor(
        7,
        5,
        14,
        None,
        None,
        None,
        None,
        None,
        0,
        Some(t(0, 15)),
    ));
    posts.push(anchor(
        8,
        6,
        15,
        Some("I am suspended"),
        None,
        None,
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        9,
        1,
        16,
        Some("Only for @dave"),
        None,
        None,
        None,
        None,
        2,
        None,
    ));
    posts.push(anchor(
        10,
        7,
        17,
        Some("a#b is no tag, email@x.test is no mention"),
        None,
        None,
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        11,
        9,
        18,
        Some("Emoji 🦀🦀 and combining e\u{301}"),
        None,
        None,
        None,
        None,
        0,
        None,
    ));
    posts.push(anchor(
        12,
        4,
        19,
        Some("Reply to deleted"),
        Some(7),
        Some(7),
        None,
        None,
        0,
        None,
    ));
    // shape: S.tree.self_ref_50, a reply chain of depth 200 under post 100 (ids 100..300)
    let tree_start = dt(2025, 6, 1, 0, 0, 0);
    for i in 0..=200i64 {
        let author = if i % 2 == 0 { 2 } else { 4 };
        posts.push(P {
            id: 100 + i,
            author,
            body: Some(format!("chain {i}")),
            created: tree_start + Duration::minutes(i),
            reply_to: (i > 0).then_some(99 + i),
            root: (i > 0).then_some(100),
            repost_of: None,
            quote_of: None,
            vis: 0,
            deleted: None,
        });
    }
    // shape: S.sort.ties, 200 posts by user 1's followees sharing one created_at
    for i in 0..200i64 {
        posts.push(P {
            id: 400 + i,
            author: tie_authors[(i as usize) % tie_authors.len()],
            body: Some(format!("tie {i}")),
            created: dt(2025, 6, 29, 9, 0, 0),
            reply_to: None,
            root: None,
            repost_of: None,
            quote_of: None,
            vis: 0,
            deleted: None,
        });
    }
    // shape: S.time.precision, created_at differing only in the sixth fraction digit
    for i in 0..4i64 {
        posts.push(P {
            id: 600 + i,
            author: 2,
            body: Some(format!("micro {i}")),
            created: dt(2025, 6, 29, 8, 0, 0) + Duration::microseconds(i + 1),
            reply_to: None,
            root: None,
            repost_of: None,
            quote_of: None,
            vis: 0,
            deleted: None,
        });
    }
    // shape: S.str.empty_ws, S.uni.astral: empty, whitespace-only and a 500-scalar emoji body
    posts.push(P {
        id: 610,
        author: 9,
        body: Some(String::new()),
        created: dt(2025, 6, 28, 1, 0, 0),
        reply_to: None,
        root: None,
        repost_of: None,
        quote_of: None,
        vis: 0,
        deleted: None,
    });
    posts.push(P {
        id: 611,
        author: 9,
        body: Some("   ".into()),
        created: dt(2025, 6, 28, 2, 0, 0),
        reply_to: None,
        root: None,
        repost_of: None,
        quote_of: None,
        vis: 0,
        deleted: None,
    });
    posts.push(P {
        id: 612,
        author: 9,
        body: Some("🦀".repeat(500)),
        created: dt(2025, 6, 28, 3, 0, 0),
        reply_to: None,
        root: None,
        repost_of: None,
        quote_of: None,
        vis: 0,
        deleted: None,
    });

    // bulk posts, ids from 1000
    let nposts = 20_000 * i64::from(scale);
    let mut cand: Vec<(i64, Option<i64>)> = Vec::new(); // (id, root) of non-repost, non-deleted bulk posts
    let mut rep_seen: HashSet<(i64, i64)> = HashSet::new();
    let span_old = (nowd - Duration::days(90) - dt(2018, 5, 1, 0, 0, 0)).num_seconds();
    for k in 0..nposts {
        let id = 1000 + k;
        let author = pick_user(&mut rng, 2);
        let created = if rng.below(2) == 0 {
            nowd - Duration::seconds(rng.below(90 * 86400) as i64 + 1)
        } else {
            dt(2018, 5, 1, 0, 0, 0) + Duration::seconds(rng.below(span_old as u64) as i64)
        };
        let roll = rng.below(100);
        let mut p = P {
            id,
            author,
            body: None,
            created,
            reply_to: None,
            root: None,
            repost_of: None,
            quote_of: None,
            vis: if rng.below(20) == 0 { 1 } else { 0 },
            deleted: None,
        };
        let words = ["rust", "orm", "sql", "loco", "tags", "crab", "feed"];
        let mut text = format!("post {k} about {}", words[rng.below(7) as usize]);
        if rng.below(4) == 0 {
            text += &format!(" #tag{}", rng.below(500 * u64::from(scale)));
        }
        if rng.below(8) == 0 {
            text += &format!(" @user_{}", pick_user(&mut rng, 1));
        }
        if rng.below(30) == 0 {
            text += " #rust";
        }
        if roll < 25 && !cand.is_empty() {
            let (pid, proot) = cand[rng.below(cand.len() as u64) as usize];
            p.reply_to = Some(pid);
            p.root = Some(proot.unwrap_or(pid));
            p.body = Some(text);
        } else if roll < 35 && !cand.is_empty() {
            let (pid, _) = cand[rng.below(cand.len() as u64) as usize];
            if rep_seen.insert((author, pid)) {
                p.repost_of = Some(pid);
            } else {
                p.body = Some(text);
            }
        } else if roll < 38 && !cand.is_empty() {
            p.quote_of = Some(cand[rng.below(cand.len() as u64) as usize].0);
            p.body = Some(text);
        } else if roll >= 98 {
            p.deleted = Some(created + Duration::hours(1));
        } else {
            p.body = Some(text);
        }
        if p.repost_of.is_none() && p.deleted.is_none() {
            cand.push((id, p.root));
        }
        posts.push(p);
    }
    // FK order: parents first (reply_to/root/repost_of/quote_of point at lower ids except anchors 12 -> 7)
    posts.sort_by_key(|p| p.id);
    let mut tag_ids: HashMap<String, i64> = HashMap::new();
    let mut tag_rows: Vec<(i64, String, NaiveDateTime)> = Vec::new();
    let mut post_tags: Vec<(i64, i64)> = Vec::new();
    let mut mention_rows: Vec<(i64, i64, NaiveDateTime)> = Vec::new();
    for p in &posts {
        sqlx::query("INSERT INTO posts (id, author_id, body, reply_to_id, root_id, repost_of_id, quote_of_id, visibility, likes_count, replies_count, reposts_count, deleted_at, edited_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,0,0,0,?,NULL,?,?)")
            .bind(p.id).bind(p.author).bind(&p.body).bind(p.reply_to).bind(p.root).bind(p.repost_of)
            .bind(p.quote_of).bind(p.vis).bind(p.deleted.map(ts)).bind(ts(p.created)).bind(ts(p.created))
            .execute(&mut *tx).await?;
        if let (Some(body), None) = (&p.body, p.deleted) {
            let (tags, ments) = parse(body);
            for name in tags {
                let next = tag_ids.len() as i64;
                let id = *tag_ids.entry(name.clone()).or_insert_with(|| {
                    let id = if next < 2 { next + 1 } else { 1000 + next };
                    tag_rows.push((id, name.clone(), p.created));
                    id
                });
                post_tags.push((p.id, id));
            }
            for m in ments {
                if let Some(&uid) = uname.get(&m)
                    && uid != p.author
                {
                    mention_rows.push((p.id, uid, p.created));
                }
            }
        }
    }
    for (id, name, created) in &tag_rows {
        sqlx::query("INSERT INTO hashtags (id, name, posts_count, created_at) VALUES (?,?,0,?)")
            .bind(id)
            .bind(name)
            .bind(ts(*created))
            .execute(&mut *tx)
            .await?;
    }
    for (p, h) in &post_tags {
        sqlx::query("INSERT INTO post_hashtags (post_id, hashtag_id) VALUES (?,?)")
            .bind(p)
            .bind(h)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (p, u, created)) in mention_rows.iter().enumerate() {
        sqlx::query("INSERT INTO mentions (id, post_id, user_id, created_at) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(p)
            .bind(u)
            .bind(ts(*created))
            .execute(&mut *tx)
            .await?;
    }

    // ---- likes -------------------------------------------------------------------------
    let post_info: HashMap<i64, (i64, NaiveDateTime)> = posts
        .iter()
        .map(|p| (p.id, (p.author, p.created)))
        .collect();
    let mut likes: Vec<(i64, i64)> = vec![
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 1),
        (1, 2),
        (4, 2),
        (1, 6),
        (9, 1),
        (2, 6),
    ];
    let mut lseen: HashSet<(i64, i64)> = likes.iter().copied().collect();
    let nlikes = likes.len() + 60_000 * scale as usize;
    let mut guard = 0;
    let bulk_posts: Vec<i64> = posts
        .iter()
        .filter(|p| p.id >= 1000)
        .map(|p| p.id)
        .collect();
    while likes.len() < nlikes && guard < 10_000_000 {
        guard += 1;
        let u = pick_user(&mut rng, 1);
        let pid = bulk_posts
            [((rng.unit().powi(3) * bulk_posts.len() as f64) as usize).min(bulk_posts.len() - 1)];
        let author = post_info[&pid].0;
        if u != author && !blocked(u, author, &blocks) && lseen.insert((u, pid)) {
            likes.push((u, pid));
        }
    }
    let mut notes: Vec<(i64, i64, &str, Option<i64>, NaiveDateTime)> = Vec::new();
    for (i, (u, pid)) in likes.iter().enumerate() {
        let (author, pc) = post_info[pid];
        let created = (pc + Duration::minutes(i as i64 + 1)).min(nowd - Duration::minutes(1));
        sqlx::query("INSERT INTO likes (id, user_id, post_id, created_at) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(u)
            .bind(pid)
            .bind(ts(created))
            .execute(&mut *tx)
            .await?;
        if author != *u {
            notes.push((author, *u, "like", Some(*pid), created));
        }
    }
    // ---- notifications -----------------------------------------------------------------
    for (fid, (f, tt, acc)) in follows.iter().enumerate() {
        let created = dt(2024, 1, 1, 0, 0, 0) + Duration::hours(fid as i64 + 1);
        notes.push((
            *tt,
            *f,
            if *acc { "follow" } else { "follow_request" },
            None,
            created,
        ));
    }
    for p in &posts {
        let actor = p.author;
        let mut push = |recipient: i64, kind: &'static str| {
            if recipient != actor {
                notes.push((recipient, actor, kind, Some(p.id), p.created));
            }
        };
        if let Some(r) = p.reply_to
            && let Some(&(a, _)) = post_info.get(&r)
        {
            push(a, "reply");
        }
        if let Some(r) = p.repost_of {
            push(post_info[&r].0, "repost");
        }
        if let Some(r) = p.quote_of {
            push(post_info[&r].0, "quote");
        }
    }
    for (p, u, _) in &mention_rows {
        let (author, created) = post_info[p];
        if author != *u {
            notes.push((*u, author, "mention", Some(*p), created));
        }
    }
    notes.sort_by(|a, b| (a.4, a.0, a.1, a.2).cmp(&(b.4, b.0, b.1, b.2)));
    for (i, (rec, actor, kind, post, created)) in notes.iter().enumerate() {
        let read = (*created < dt(2025, 6, 30, 12, 0, 0) && (rec_is_anchor(*rec) || i % 10 < 7))
            .then(|| ts(dt(2025, 6, 30, 20, 0, 0)));
        sqlx::query("INSERT INTO notifications (id, recipient_id, actor_id, kind, post_id, read_at, created_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(rec).bind(actor).bind(kind).bind(post).bind(read).bind(ts(*created))
            .execute(&mut *tx).await?;
    }

    // ---- counters and timeline (SPEC 5.2, 5.3) -----------------------------------------
    for sql in [
        "UPDATE users SET followers_count = (SELECT COUNT(*) FROM follows f WHERE f.followee_id = users.id AND f.status = 'accepted'), following_count = (SELECT COUNT(*) FROM follows f WHERE f.follower_id = users.id AND f.status = 'accepted'), posts_count = (SELECT COUNT(*) FROM posts p WHERE p.author_id = users.id AND p.deleted_at IS NULL)",
        "UPDATE posts SET likes_count = (SELECT COUNT(*) FROM likes l WHERE l.post_id = posts.id), replies_count = (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id AND r.deleted_at IS NULL), reposts_count = (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = posts.id)",
        "UPDATE hashtags SET posts_count = (SELECT COUNT(*) FROM post_hashtags ph WHERE ph.hashtag_id = hashtags.id)",
        "INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) SELECT p.author_id, p.id, p.author_id, p.created_at FROM posts p WHERE p.deleted_at IS NULL",
        "INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) SELECT f.follower_id, p.id, p.author_id, p.created_at FROM posts p JOIN follows f ON f.followee_id = p.author_id AND f.status = 'accepted' WHERE p.deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = f.follower_id AND b.blocked_id = p.author_id) OR (b.blocker_id = p.author_id AND b.blocked_id = f.follower_id)) AND (p.visibility <> 2 OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = p.id AND m.user_id = f.follower_id))",
        "DELETE FROM timeline_entries WHERE (user_id, post_id) IN (SELECT user_id, post_id FROM (SELECT user_id, post_id, ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY created_at DESC, post_id DESC) AS rn FROM timeline_entries) WHERE rn > 800)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

fn rec_is_anchor(id: i64) -> bool {
    id < 1000
}
