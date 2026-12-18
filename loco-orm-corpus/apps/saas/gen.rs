//! saas seed (SPEC section 5): anchors plus a small deterministic bulk. Raw sqlx so the
//! generator never depends on the ORM under test. SQLite only for now.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// "2025-03-01T10:00[:SS[.ffffff]][Z]" or "2025-03-01" -> "2025-03-01 10:00:00.000000".
pub fn t(s: &str) -> String {
    let s = s.trim_end_matches('Z').replace('T', " ");
    let (d, tm) = s.split_once(' ').unwrap_or((s.as_str(), "00:00"));
    let (hms, frac) = tm.split_once('.').unwrap_or((tm, ""));
    let mut parts: Vec<&str> = hms.split(':').collect();
    while parts.len() < 3 {
        parts.push("00");
    }
    format!("{d} {}:{}:{}.{:0<6}", parts[0], parts[1], parts[2], frac)
}

fn digest(c: char, n: usize) -> String {
    std::iter::repeat_n(c, n).collect()
}

struct Iss {
    id: i64,
    project: i64,
    number: i64,
    title: String,
    status: &'static str,
    pri: i64,
    assignee: Option<i64>,
    reporter: i64,
    due: Option<&'static str>,
    est: Option<&'static str>,
    closed: Option<String>,
    lock: i64,
    deleted: Option<String>,
    created: String,
}

fn project_account(p: i64) -> i64 {
    match p {
        1..=4 => 1,
        5 | 7 => 2,
        6 => 3,
        8 => 6,
        9 => 4,
        _ => panic!("project {p}"),
    }
}

pub async fn seed(url: &str, _seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, _seed, _scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys=ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;

    // accounts
    type ARowsRow<'a> = (
        i64,
        &'a str,
        &'a str,
        &'a str,
        i64,
        Option<i64>,
        Option<&'a str>,
        Option<&'a str>,
        &'a str,
        &'a str,
    );
    let a_rows: [ARowsRow; 6] = [
        (
            1,
            "Acme Corp",
            "acme",
            "business",
            0,
            Some(50),
            None,
            None,
            r#"{"features":{"beta_board":false,"sso":true},"legacy_theme":"dark","week_start":1}"#,
            "2019-04-02T09:00",
        ),
        (
            2,
            "Globex",
            "globex",
            "team",
            0,
            Some(10),
            None,
            None,
            "{}",
            "2020-01-15T12:00",
        ),
        (
            3,
            "Solo Studio",
            "solo",
            "free",
            0,
            Some(3),
            Some("2025-03-24T00:00"),
            None,
            r#"{"features":{}}"#,
            "2025-02-24T08:00",
        ),
        (
            4,
            "Defunct Ltd",
            "defunct",
            "team",
            2,
            Some(5),
            None,
            Some("2025-02-08T15:30"),
            "{}",
            "2021-05-05T05:05:05",
        ),
        (
            5,
            "Suspended Inc",
            "suspended",
            "team",
            1,
            Some(5),
            None,
            None,
            "{}",
            "2022-02-22T22:22:22",
        ),
        (
            6,
            "Overflow Labs",
            "overflow",
            "enterprise",
            0,
            None,
            None,
            None,
            "{}",
            "2023-07-01",
        ),
    ];
    for (id, name, sub, plan, status, seats, trial, deleted, settings, created) in a_rows {
        sqlx::query("INSERT INTO accounts (id,name,subdomain,plan,status,seats_limit,trial_ends_at,billing_email,settings,deleted_at,created_at,updated_at) VALUES (?,?,?,?,?,?,?,NULL,?,?,?,?)")
            .bind(id).bind(name).bind(sub).bind(plan).bind(status).bind(seats)
            .bind(trial.map(t)).bind(settings).bind(deleted.map(t)).bind(t(created)).bind(t(created))
            .execute(&mut *tx).await?;
    }

    // users
    let users: [(i64, &str, &str, Option<char>); 9] = [
        (1, "alice@acme.test", "Alice Archer", Some('a')),
        (2, "bob@acme.test", "Bob Baker", Some('b')),
        (3, "carol@globex.test", "Carol Chen", Some('c')),
        (4, "Dave@Example.TEST", "Dave Diaz", Some('d')),
        (5, "erin@solo.test", "Erin Ek", None),
        (6, "frank@acme.test", "Frank Ford", Some('f')),
        (7, "gina@defunct.test", "Gina Gold", Some('g')),
        (8, "hank@acme.test", "Hank Hill", Some('h')),
        (9, "ivy@overflow.test", "Ivy Ito", Some('i')),
    ];
    for (id, email, name, d) in users {
        let created = format!("2019-04-02 {:02}:00:00.000000", 9 + id);
        let dig = d.map(|ch| format!("$2a$12${}", digest(ch, 53)));
        sqlx::query("INSERT INTO users (id,email,name,password_digest,locale,time_zone,last_sign_in_at,sign_in_count,created_at,updated_at) VALUES (?,?,?,?,NULL,?,NULL,?,?,?)")
            .bind(id).bind(email).bind(name).bind(dig)
            .bind(if id == 1 { "America/New_York" } else { "Etc/UTC" })
            .bind(if id == 1 { 41i64 } else { 0 })
            .bind(&created).bind(&created)
            .execute(&mut *tx).await?;
    }
    // shape users: case-folding pair (SQLite lower() is ASCII-only)
    for (id, email, name) in [
        (100i64, "JOSÉ@acme.test", "José Upper"),
        (101, "josé@acme.test", "José Lower"),
    ] {
        sqlx::query("INSERT INTO users (id,email,name,password_digest,locale,time_zone,last_sign_in_at,sign_in_count,created_at,updated_at) VALUES (?,?,?,NULL,NULL,'Etc/UTC',NULL,0,?,?)")
            .bind(id).bind(email).bind(name).bind(t("2024-01-01")).bind(t("2024-01-01"))
            .execute(&mut *tx).await?;
    }

    // memberships: (id, account, user, role, deleted_at, accepted?)
    type MRow<'a> = (i64, i64, i64, &'a str, Option<&'a str>, bool);
    let m: [MRow; 12] = [
        (1, 1, 1, "owner", None, true),
        (2, 1, 2, "admin", None, true),
        (3, 1, 4, "member", None, true),
        (4, 1, 6, "member", Some("2025-01-15T10:00"), true),
        (5, 1, 8, "guest", None, true),
        (6, 2, 3, "owner", None, true),
        (7, 2, 1, "member", None, true),
        (8, 3, 5, "owner", None, true),
        (9, 4, 7, "owner", None, true),
        (10, 5, 7, "owner", None, true),
        (11, 6, 9, "owner", None, true),
        (12, 2, 2, "member", None, false),
    ];
    for (id, acc, user, role, del, accepted) in m {
        let created = format!("2024-01-01 00:{:02}:00.000000", id);
        sqlx::query("INSERT INTO memberships (id,account_id,user_id,role,invited_by_id,accepted_at,deleted_at,created_at,updated_at) VALUES (?,?,?,?,NULL,?,?,?,?)")
            .bind(id).bind(acc).bind(user).bind(role)
            .bind(if accepted { Some(created.clone()) } else { None })
            .bind(del.map(t)).bind(&created).bind(&created)
            .execute(&mut *tx).await?;
    }

    // projects: (id, account, key, name, lead, position, archived, deleted)
    type PRow<'a> = (
        i64,
        i64,
        &'a str,
        &'a str,
        Option<i64>,
        i64,
        Option<&'a str>,
        Option<&'a str>,
    );
    let p: [PRow; 9] = [
        (1, 1, "OPS", "Operations", Some(2), 1, None, None),
        (2, 1, "WEB", "Website", None, 2, None, None),
        (
            3,
            1,
            "OLD",
            "Legacy",
            Some(1),
            9,
            None,
            Some("2024-06-01T00:00"),
        ),
        (4, 1, "OLD", "Old Reboot", Some(1), 3, None, None),
        (5, 2, "OPS", "Globex Ops", Some(3), 1, None, None),
        (6, 3, "SOLO", "Only Project", Some(5), 1, None, None),
        (7, 2, "ARC", "Archive", None, 2, Some("2024-01-01"), None),
        (8, 6, "MAX", "Max numbers", Some(9), 1, None, None),
        (9, 4, "DEF", "Defunct work", Some(7), 1, None, None),
    ];
    for (id, acc, key, name, lead, pos, arch, del) in p {
        let created = format!("2024-02-{:02} 00:00:00.000000", 1 + id);
        sqlx::query("INSERT INTO projects (id,account_id,key,name,description,lead_id,position,issues_count,next_issue_number,archived_at,deleted_at,created_at,updated_at) VALUES (?,?,?,?,NULL,?,?,0,1,?,?,?,?)")
            .bind(id).bind(acc).bind(key).bind(name).bind(lead).bind(pos)
            .bind(arch.map(t)).bind(del.map(t)).bind(&created).bind(&created)
            .execute(&mut *tx).await?;
    }

    // issues
    let mut issues: Vec<Iss> = Vec::new();
    #[allow(clippy::too_many_arguments)]
    let mut a = |id: i64,
                 project: i64,
                 number: i64,
                 title: &str,
                 status: &'static str,
                 pri: i64,
                 assignee: Option<i64>,
                 reporter: i64,
                 due: Option<&'static str>,
                 est: Option<&'static str>,
                 closed: Option<&str>,
                 lock: i64,
                 deleted: Option<&str>,
                 created: &str| {
        issues.push(Iss {
            id,
            project,
            number,
            title: title.to_string(),
            status,
            pri,
            assignee,
            reporter,
            due,
            est,
            closed: closed.map(t),
            lock,
            deleted: deleted.map(t),
            created: t(created),
        });
    };
    a(
        1,
        1,
        1,
        "Login fails with SSO",
        "open",
        0,
        Some(2),
        1,
        Some("2025-03-07"),
        Some("3.0"),
        None,
        0,
        None,
        "2025-03-01T10:00:00",
    );
    a(
        2,
        1,
        2,
        "Upgrade database",
        "done",
        2,
        Some(2),
        1,
        None,
        Some("5.0"),
        Some("2025-03-05T12:00"),
        2,
        None,
        "2025-02-20T09:00",
    );
    a(
        3,
        1,
        3,
        "Write runbook",
        "in_progress",
        1,
        Some(4),
        2,
        Some("2025-03-20"),
        Some("2.5"),
        None,
        3,
        None,
        "2025-02-21T09:00",
    );
    a(
        4,
        1,
        4,
        "Duplicate of OPS-1",
        "wontfix",
        2,
        None,
        2,
        None,
        None,
        Some("2025-03-02T08:00"),
        1,
        Some("2025-03-02T08:00"),
        "2025-03-01T11:00",
    );
    a(
        5,
        5,
        1,
        "Login fails with SSO",
        "open",
        0,
        Some(3),
        3,
        None,
        None,
        None,
        0,
        None,
        "2025-03-01T10:00",
    );
    a(
        6,
        6,
        1,
        "Only issue",
        "open",
        2,
        None,
        5,
        None,
        None,
        None,
        0,
        None,
        "2025-02-25T08:00",
    );
    a(
        7,
        3,
        1,
        "Old thing",
        "open",
        2,
        None,
        1,
        None,
        None,
        None,
        0,
        Some("2024-06-01T00:00"),
        "2024-02-10",
    );
    a(
        8,
        1,
        5,
        "Get 50%_off coupon",
        "open",
        3,
        None,
        1,
        Some("2025-03-09"),
        None,
        None,
        0,
        None,
        "2025-03-09T06:30",
    );
    a(
        9,
        1,
        6,
        "Get 50 percent off",
        "open",
        3,
        None,
        1,
        Some("2025-03-08"),
        None,
        None,
        0,
        None,
        "2025-03-09T07:30",
    );
    a(
        10,
        1,
        7,
        "50x off banner",
        "blocked",
        2,
        None,
        2,
        None,
        Some("1.0"),
        None,
        0,
        None,
        "2025-03-10T04:30",
    );
    a(
        11,
        2,
        1,
        "Edge of day",
        "open",
        2,
        Some(1),
        1,
        None,
        None,
        None,
        0,
        None,
        "2025-03-10T03:59:59.999999",
    );
    a(
        12,
        2,
        2,
        "Before the day",
        "open",
        2,
        Some(1),
        1,
        None,
        None,
        None,
        0,
        None,
        "2025-03-09T04:59:59.999999",
    );
    a(
        13,
        4,
        1,
        "Reboot plan",
        "open",
        1,
        Some(2),
        1,
        None,
        Some("0.0"),
        None,
        0,
        None,
        "2025-01-05",
    );
    a(
        14,
        9,
        1,
        "Defunct issue",
        "open",
        2,
        Some(7),
        7,
        None,
        None,
        None,
        0,
        None,
        "2023-01-01",
    );

    // shape issues in A1 project 2 (ids 100..): strings, decimals, dates, microseconds
    let long500 = "x".repeat(500);
    let shapes: [(&str, &'static str, Option<&'static str>, &str); 11] = [
        ("", "open", None, "2025-01-10T10:00:00.000001"),
        ("   ", "open", None, "2025-01-10T10:00:00.999999"),
        ("it's", "open", Some("0.1"), "2025-03-09T06:59:59.999999"),
        ("back\\slash", "open", Some("9999.9"), "2025-03-09T07:00:00"),
        ("100%", "open", Some("1234.5"), "2025-03-09T07:00:00.000001"),
        ("a_b", "open", None, "2025-03-30T00:59:59.999999"),
        ("Jose\u{301} NFD", "open", None, "2025-03-30T01:00:00"),
        ("Jos\u{e9} NFC", "open", None, "2025-10-26T00:59:59"),
        ("\u{1F469}\u{200D}\u{1F4BB} emoji \u{645}\u{631}\u{62D}\u{628}\u{627} zero\u{200B}width", "open", None, "2025-10-26T01:00:00"),
        (&long500, "open", None, "2025-11-02T05:59:59"),
        ("Edge dates", "open", None, "2025-11-02T06:00:00"),
    ];
    for (i, (title, status, est, created)) in shapes.iter().enumerate() {
        a(
            100 + i as i64,
            2,
            3 + i as i64,
            title,
            status,
            2,
            None,
            1,
            None,
            *est,
            None,
            0,
            None,
            created,
        );
    }

    // bulk A1 issues (ids 1000..1119): tie groups of 10 by created_at
    let pri_cycle = [2, 2, 3, 1, 2, 0, 2, 4, 2, 3];
    let st_cycle: [&'static str; 20] = [
        "open",
        "open",
        "in_progress",
        "done",
        "open",
        "blocked",
        "open",
        "wontfix",
        "done",
        "in_progress",
        "open",
        "open",
        "done",
        "open",
        "in_progress",
        "open",
        "done",
        "wontfix",
        "open",
        "open",
    ];
    let assg = [
        Some(1),
        Some(2),
        None,
        Some(4),
        Some(8),
        None,
        Some(2),
        Some(1),
    ];
    let mut next = [(1i64, 8i64), (2, 14), (4, 2)];
    for i in 0..120i64 {
        let (proj, slot) = match i % 5 {
            0..=2 => (1, 0),
            3 => (2, 1),
            _ => (4, 2),
        };
        let number = next[slot].1;
        next[slot].1 += 1;
        let status = st_cycle[(i % 20) as usize];
        let group = i / 10;
        let created = format!(
            "2024-06-{:02} {:02}:00:00.000000",
            1 + group,
            8 + (group % 8)
        );
        let closed = if status == "done" || status == "wontfix" {
            Some(created.clone())
        } else {
            None
        };
        let deleted = if i % 25 == 24 {
            Some(created.clone())
        } else {
            None
        };
        let due = match i % 7 {
            0 => Some("2025-03-01"),
            3 => Some("2025-03-12"),
            5 => Some("2024-12-31"),
            _ => None,
        };
        let est = match i % 4 {
            0 => Some("1.5"),
            2 => Some("8.0"),
            _ => None,
        };
        issues.push(Iss {
            id: 1000 + i,
            project: proj,
            number,
            title: format!("Bulk issue {i}"),
            status,
            pri: pri_cycle[(i % 10) as usize],
            assignee: assg[(i % 8) as usize],
            reporter: 1 + (i % 2),
            due,
            est,
            closed,
            lock: 0,
            deleted,
            created,
        });
    }
    let _ = next;

    for i in &issues {
        let acc = project_account(i.project);
        sqlx::query("INSERT INTO issues (id,account_id,project_id,number,title,body,status,priority,assignee_id,reporter_id,due_on,estimate_points,closed_at,lock_version,deleted_at,created_at,updated_at) VALUES (?,?,?,?,?,NULL,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(i.id).bind(acc).bind(i.project).bind(i.number).bind(&i.title).bind(i.status).bind(i.pri)
            .bind(i.assignee).bind(i.reporter).bind(i.due).bind(i.est).bind(&i.closed).bind(i.lock)
            .bind(&i.deleted).bind(&i.created).bind(&i.created)
            .execute(&mut *tx).await?;
    }

    // labels
    let labels: [(i64, i64, &str, &str); 5] = [
        (1, 1, "bug", "#d73a4a"),
        (2, 1, "feature", "#a2eeef"),
        (3, 2, "bug", "#d73a4a"),
        (4, 1, "needs-triage", "#cccccc"),
        (5, 1, "ünïcödé 🚀", "#123456"),
    ];
    for (id, acc, name, color) in labels {
        sqlx::query("INSERT INTO labels (id,account_id,name,color,created_at,updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(acc).bind(name).bind(color).bind(t("2024-03-01")).bind(t("2024-03-01"))
            .execute(&mut *tx).await?;
    }
    for (iss, lab) in [(1i64, 1i64), (1, 4), (3, 2), (8, 2), (5, 3)] {
        sqlx::query("INSERT INTO issue_labels (issue_id,label_id,created_at) VALUES (?,?,?)")
            .bind(iss)
            .bind(lab)
            .bind(t("2025-03-01T10:00"))
            .execute(&mut *tx)
            .await?;
    }
    // bulk labels on A1 bulk issues (labels 1, 2, 4, 5)
    for i in 0..120i64 {
        for (k, lab) in [(0i64, 1i64), (1, 2), (2, 4), (3, 5)] {
            if (i + k * 3) % 5 == k % 5 && (i % 3 != 2) && (i / 2 + k) % 3 == 0 {
                sqlx::query("INSERT OR IGNORE INTO issue_labels (issue_id,label_id,created_at) VALUES (?,?,?)")
                    .bind(1000 + i).bind(lab).bind(t("2025-03-01T10:00"))
                    .execute(&mut *tx).await?;
            }
        }
    }

    // comments: (id, issue, author, body, deleted, created)
    type CmRow<'a> = (i64, i64, Option<i64>, &'a str, Option<&'a str>, &'a str);
    let cm: [CmRow; 5] = [
        (
            1,
            1,
            Some(1),
            "Seeing this on Safari.",
            None,
            "2025-03-01T10:05",
        ),
        (
            2,
            1,
            Some(2),
            "Repro'd — it's the \"SameSite\" cookie.",
            None,
            "2025-03-01T10:05",
        ),
        (
            3,
            1,
            None,
            "(author account removed)",
            None,
            "2025-03-01T11:00",
        ),
        (
            4,
            1,
            Some(1),
            "wrong thread",
            Some("2025-03-01T11:01"),
            "2025-03-01T11:00:30",
        ),
        (
            5,
            3,
            Some(2),
            "Draft in the wiki.",
            None,
            "2025-02-22T09:00",
        ),
    ];
    for (id, issue, author, body, del, created) in cm {
        sqlx::query("INSERT INTO comments (id,account_id,issue_id,author_id,body,edited_at,deleted_at,created_at,updated_at) VALUES (?,1,?,?,?,NULL,?,?,?)")
            .bind(id).bind(issue).bind(author).bind(body).bind(del.map(t)).bind(t(created)).bind(t(created))
            .execute(&mut *tx).await?;
    }

    // api_keys: (id, account, name, digit, scopes, last_used, expires, revoked, created)
    type KeysRow<'a> = (
        i64,
        i64,
        &'a str,
        char,
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
        Option<&'a str>,
        &'a str,
    );
    let keys: [KeysRow; 8] = [
        (
            1,
            1,
            "CI",
            '1',
            "read, write ,admin",
            Some("2025-03-09T15:30"),
            None,
            None,
            "2024-01-01",
        ),
        (
            2,
            1,
            "Old",
            '2',
            "read",
            None,
            None,
            Some("2024-12-01"),
            "2024-01-01",
        ),
        (
            3,
            1,
            "Expiring",
            '3',
            "read,write",
            None,
            Some("2025-03-10T15:30"),
            None,
            "2024-01-01",
        ),
        (4, 5, "Susp", '4', "read", None, None, None, "2024-01-01"),
        (
            5,
            2,
            "stale",
            '5',
            "read",
            Some("2024-11-10T15:30"),
            None,
            None,
            "2024-01-01",
        ),
        (
            6,
            2,
            "never used",
            '6',
            "read",
            None,
            None,
            None,
            "2024-06-01",
        ),
        (
            7,
            2,
            "fresh",
            '7',
            "write,read",
            Some("2025-03-05T15:30"),
            None,
            None,
            "2024-01-01",
        ),
        (8, 4, "dead", '8', "read", None, None, None, "2024-01-01"),
    ];
    for (id, acc, name, ch, scopes, last, exp, rev, created) in keys {
        let dig = digest(ch, 64);
        sqlx::query("INSERT INTO api_keys (id,account_id,name,token_digest,prefix,scopes,created_by_id,last_used_at,expires_at,revoked_at,created_at,updated_at) VALUES (?,?,?,?,?,?,NULL,?,?,?,?,?)")
            .bind(id).bind(acc).bind(name).bind(&dig).bind(&dig[..8]).bind(scopes)
            .bind(last.map(t)).bind(exp.map(t)).bind(rev.map(t)).bind(t(created)).bind(t(created))
            .execute(&mut *tx).await?;
    }

    // invitations
    type InvRow<'a> = (i64, i64, &'a str, &'a str, char, i64, &'a str);
    let inv: [InvRow; 4] = [
        (
            1,
            1,
            "newbie@acme.test",
            "member",
            'a',
            1,
            "2025-03-17T15:30",
        ),
        (2, 1, "late@acme.test", "member", 'b', 1, "2025-03-09T15:30"),
        (
            3,
            2,
            "racer@globex.test",
            "member",
            'c',
            3,
            "2025-03-17T15:30",
        ),
        (
            4,
            2,
            "dave@example.test",
            "guest",
            'd',
            3,
            "2025-03-17T15:30",
        ),
    ];
    for (id, acc, email, role, ch, by, exp) in inv {
        sqlx::query("INSERT INTO invitations (id,account_id,email,role,token,invited_by_id,expires_at,accepted_at,created_at,updated_at) VALUES (?,?,?,?,?,?,?,NULL,?,?)")
            .bind(id).bind(acc).bind(email).bind(role).bind(digest(ch, 32)).bind(by).bind(t(exp))
            .bind(t("2025-03-01")).bind(t("2025-03-01"))
            .execute(&mut *tx).await?;
    }

    // audit events: (id, account, actor_type, actor_id, action, type, id, changes, created)
    type Ev = (
        i64,
        Option<i64>,
        &'static str,
        Option<i64>,
        &'static str,
        Option<&'static str>,
        Option<i64>,
        Option<&'static str>,
        &'static str,
    );
    let ev: [Ev; 5] = [
        (
            1,
            Some(1),
            "User",
            Some(1),
            "issue.created",
            Some("Issue"),
            Some(1),
            Some(r#"{"title":[null,"Login fails with SSO"]}"#),
            "2025-03-01T10:00",
        ),
        (
            2,
            Some(1),
            "ApiKey",
            Some(1),
            "issue.updated",
            Some("Issue"),
            Some(1),
            Some(r#"{"priority":[2,0]}"#),
            "2025-03-01T10:30",
        ),
        (
            3,
            Some(1),
            "System",
            None,
            "issue.labeled",
            Some("Issue"),
            Some(1),
            None,
            "2025-03-01T10:30",
        ),
        (
            4,
            None,
            "System",
            None,
            "platform.maintenance",
            None,
            None,
            Some(r#"{"window":null}"#),
            "2025-03-02T00:00",
        ),
        (
            5,
            Some(1),
            "User",
            Some(2),
            "membership.removed",
            Some("Membership"),
            Some(4),
            Some(r#"{"deleted_at":[null,"2025-01-15T10:00:00.000000Z"]}"#),
            "2025-01-15T10:00",
        ),
    ];
    for (id, acc, at, aid, action, ty, tid, ch, created) in ev {
        sqlx::query("INSERT INTO audit_events (id,account_id,actor_type,actor_id,action,auditable_type,auditable_id,audited_changes,ip_address,request_id,created_at) VALUES (?,?,?,?,?,?,?,?,NULL,NULL,?)")
            .bind(id).bind(acc).bind(at).bind(aid).bind(action).bind(ty).bind(tid).bind(ch).bind(t(created))
            .execute(&mut *tx).await?;
    }
    // bulk audit: one issue.created per bulk issue (ties by created_at), plus old rows for the purge
    let mut aid = 1000i64;
    for i in 0..120i64 {
        let iss = issues.iter().find(|x| x.id == 1000 + i).unwrap();
        sqlx::query("INSERT INTO audit_events (id,account_id,actor_type,actor_id,action,auditable_type,auditable_id,audited_changes,ip_address,request_id,created_at) VALUES (?,1,'User',?,'issue.created','Issue',?,?,?,?,?)")
            .bind(aid).bind(iss.reporter).bind(iss.id)
            .bind(format!(r#"{{"title":[null,"Bulk issue {i}"]}}"#))
            .bind(if i % 3 == 0 { Some("10.0.0.1") } else { None })
            .bind(if i % 3 == 0 { Some(format!("00000000-0000-4000-8000-{:012}", i)) } else { None })
            .bind(&iss.created)
            .execute(&mut *tx).await?;
        aid += 1;
    }
    for i in 0..30i64 {
        let (acc, action) = if i % 6 == 5 {
            (None, "platform.legacy")
        } else {
            (Some(1i64), "legacy.event")
        };
        sqlx::query("INSERT INTO audit_events (id,account_id,actor_type,actor_id,action,auditable_type,auditable_id,audited_changes,ip_address,request_id,created_at) VALUES (?,?,'User',?,?,NULL,NULL,NULL,NULL,NULL,?)")
            .bind(aid).bind(acc).bind(1i64 + (i % 2)).bind(action)
            .bind(t(&format!("2023-{:02}-{:02}T12:00", 1 + (i % 12), 1 + (i % 28))))
            .execute(&mut *tx).await?;
        aid += 1;
    }

    // counters last (invariants 04, 05); project 8 sits at the int maximum
    sqlx::query("UPDATE projects SET issues_count = (SELECT COUNT(*) FROM issues i WHERE i.project_id = projects.id AND i.deleted_at IS NULL), next_issue_number = COALESCE((SELECT MAX(i.number) FROM issues i WHERE i.project_id = projects.id), 0) + 1")
        .execute(&mut *tx).await?;
    sqlx::query("UPDATE projects SET next_issue_number = 2147483647 WHERE id = 8")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
