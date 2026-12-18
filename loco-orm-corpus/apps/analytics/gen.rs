//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1). Slice 1: the anchor rows of
//! SPEC 5.1 (properties, visitors, the thirteen-event script sessionised by 2.11, goals,
//! conversions, funnel, rollups, import jobs). Bulk rows (5.2) and shapes (5.3) are a later slice.
//! Timestamps are written as `YYYY-MM-DD HH:MM:SS.ffffff` (CONVENTIONS section 2 and 7).

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Duration, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};
use std::collections::BTreeMap;

pub const NOW: &str = "2025-01-01 00:30:00.000000";
const FMT: &str = "%Y-%m-%d %H:%M:%S%.6f";

pub fn ts(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, FMT).unwrap()
}
pub fn fmt(t: NaiveDateTime) -> String {
    t.format(FMT).to_string()
}

/// (id, domain, time zone, retention days, archived_at)
type PropertyRow = (
    i64,
    &'static str,
    &'static str,
    Option<i64>,
    Option<&'static str>,
);
const PROPERTIES: &[PropertyRow] = &[
    (1, "shop.example.test", "America/Los_Angeles", None, None),
    (2, "blog.example.test", "UTC", Some(365), None),
    (
        3,
        "old.example.test",
        "Europe/Berlin",
        Some(30),
        Some("2024-06-01 00:00:00.000000"),
    ),
    (4, "empty.example.test", "Asia/Kolkata", None, None),
];

/// (id, property, device, country, screen_scale, first_seen_at)
type VisitorRow = (
    i64,
    i64,
    &'static str,
    Option<&'static str>,
    Option<f64>,
    &'static str,
);
const VISITORS: &[VisitorRow] = &[
    (
        1,
        1,
        "desktop",
        Some("US"),
        Some(1.0),
        "2024-10-01 08:00:00.000000",
    ),
    (
        2,
        1,
        "mobile",
        Some("DE"),
        Some(2.625),
        "2024-12-30 07:59:59.999999",
    ),
    (3, 1, "mobile", None, None, "2024-12-31 23:30:00.000000"),
    (
        4,
        1,
        "bot",
        Some("US"),
        Some(1.0),
        "2024-12-31 12:00:00.000000",
    ),
    (
        5,
        2,
        "tablet",
        Some("JP"),
        Some(1.5),
        "2024-11-03 08:30:00.000000",
    ),
    (
        6,
        1,
        "desktop",
        Some("FR"),
        Some(0.1),
        "2024-11-03 09:30:00.000000",
    ),
];

struct Ev {
    visitor: i64,
    at: &'static str,
    name: &'static str,
    path: &'static str,
    referrer_host: Option<&'static str>,
    utm: Option<(&'static str, &'static str, Option<&'static str>)>,
    revenue: Option<&'static str>,
    duration_ms: Option<i64>,
    value_int: Option<i64>,
    props: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
const fn ev(
    visitor: i64,
    at: &'static str,
    name: &'static str,
    path: &'static str,
    referrer_host: Option<&'static str>,
    utm: Option<(&'static str, &'static str, Option<&'static str>)>,
    revenue: Option<&'static str>,
    duration_ms: Option<i64>,
    value_int: Option<i64>,
    props: Option<&'static str>,
) -> Ev {
    Ev {
        visitor,
        at,
        name,
        path,
        referrer_host,
        utm,
        revenue,
        duration_ms,
        value_int,
        props,
    }
}

fn script() -> Vec<Ev> {
    vec![
        ev(
            1,
            "2024-10-01 08:00:00.000000",
            "pageview",
            "/",
            Some("google.com"),
            None,
            None,
            None,
            None,
            None,
        ),
        ev(
            1,
            "2024-10-01 08:05:00.000000",
            "pageview",
            "/pricing",
            None,
            None,
            None,
            None,
            None,
            None,
        ),
        ev(
            1,
            "2024-10-01 08:06:00.000000",
            "signup",
            "/signup",
            None,
            None,
            None,
            None,
            None,
            Some(r#"{"plan":"pro"}"#),
        ),
        ev(
            1,
            "2024-12-31 23:59:59.999999",
            "pageview",
            "/blog/2024",
            Some("news.ycombinator.com"),
            Some(("hn", "social", Some("launch"))),
            None,
            None,
            None,
            None,
        ),
        ev(
            1,
            "2025-01-01 00:00:00.000000",
            "purchase",
            "/checkout",
            None,
            None,
            Some("49.9900"),
            Some(120000),
            None,
            None,
        ),
        ev(
            2,
            "2024-12-30 07:59:59.999999",
            "pageview",
            "/Pricing",
            None,
            Some(("newsletter", "email", None)),
            None,
            None,
            None,
            None,
        ),
        ev(
            2,
            "2024-12-30 09:00:00.000000",
            "pageview",
            "/pricing",
            None,
            None,
            None,
            None,
            None,
            None,
        ),
        ev(
            3,
            "2024-12-31 23:30:00.000000",
            "pageview",
            "/100%_off",
            None,
            None,
            None,
            None,
            Some(i64::MAX),
            None,
        ),
        ev(
            3,
            "2024-12-31 23:31:00.000000",
            "purchase",
            "/checkout",
            None,
            None,
            Some("0.0001"),
            None,
            Some(i64::MIN),
            None,
        ),
        ev(
            4,
            "2024-12-31 12:00:00.000000",
            "pageview",
            "/",
            None,
            None,
            None,
            None,
            None,
            None,
        ),
        ev(
            5,
            "2024-11-03 08:30:00.000000",
            "pageview",
            "/post",
            None,
            None,
            None,
            None,
            None,
            None,
        ),
        ev(
            6,
            "2024-11-03 09:30:00.000000",
            "pageview",
            "/café",
            Some("t.co"),
            None,
            None,
            None,
            None,
            Some(r#"{"ref":"x","note":"ünï"}"#),
        ),
        ev(
            6,
            "2024-11-03 09:45:00.000000",
            "purchase",
            "/checkout",
            None,
            None,
            Some("1234567890.1235"),
            None,
            None,
            None,
        ),
    ]
}

/// Scaled integer of a 4-place decimal string ("49.9900" -> 499900).
pub fn scaled(d: &str) -> i64 {
    let (i, f) = d.split_once('.').unwrap_or((d, ""));
    let f = format!("{f:0<4}");
    format!("{i}{}", &f[..4]).parse().unwrap()
}
pub fn unscale(v: i64) -> String {
    format!("{}.{:04}", v / 10000, v % 10000)
}

struct Visit {
    id: i64,
    property: i64,
    visitor: i64,
    started: NaiveDateTime,
    last: NaiveDateTime,
    events: Vec<usize>,
}

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let now = ts(NOW);
    let events = script();
    let prop_of: BTreeMap<i64, i64> = VISITORS.iter().map(|v| (v.0, v.1)).collect();

    let mut tx = c.begin().await?;
    for (id, dom, tz, ret, arch) in PROPERTIES {
        sqlx::query("INSERT INTO properties (id, domain, name, time_zone, currency, retention_days, public, archived_at, created_at, updated_at) VALUES (?,?,?,?,'USD',?,0,?,?,?)")
            .bind(id).bind(dom).bind(dom.split('.').next().unwrap()).bind(tz).bind(ret).bind(arch).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }

    // sessionisation (SPEC 2.11)
    let mut visits: Vec<Visit> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let at = ts(e.at);
        let idx = visits
            .iter()
            .rposition(|v| v.visitor == e.visitor && at - v.last <= Duration::minutes(30));
        match idx {
            Some(k) => {
                visits[k].last = at;
                visits[k].events.push(i);
            }
            None => visits.push(Visit {
                id: visits.len() as i64 + 1,
                property: prop_of[&e.visitor],
                visitor: e.visitor,
                started: at,
                last: at,
                events: vec![i],
            }),
        }
    }

    for v in VISITORS {
        let mine: Vec<&Visit> = visits.iter().filter(|x| x.visitor == v.0).collect();
        let last = mine.iter().map(|x| x.last).max().unwrap();
        sqlx::query("INSERT INTO visitors (id, property_id, anonymous_id, first_seen_at, last_seen_at, country_code, device, screen_scale, visits_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(v.0).bind(v.1).bind(format!("00000000-0000-4000-8000-{:012}", v.0)).bind(v.5).bind(fmt(last))
            .bind(v.3).bind(v.2).bind(v.4).bind(mine.len() as i64).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }

    let device_of: BTreeMap<i64, &str> = VISITORS.iter().map(|v| (v.0, v.2)).collect();
    let country_of: BTreeMap<i64, Option<&str>> = VISITORS.iter().map(|v| (v.0, v.3)).collect();
    for v in &visits {
        let first = &events[v.events[0]];
        let lastev = &events[*v.events.last().unwrap()];
        let closed = now - v.last > Duration::minutes(30);
        let pageviews = v
            .events
            .iter()
            .filter(|&&i| events[i].name == "pageview")
            .count() as i64;
        let n = v.events.len() as i64;
        let rev: i64 = v
            .events
            .iter()
            .filter_map(|&i| events[i].revenue)
            .map(scaled)
            .sum();
        let (u1, u2, u3) = first
            .utm
            .map_or((None, None, None), |u| (Some(u.0), Some(u.1), u.2));
        let ended = closed.then(|| fmt(v.last));
        let dur = closed.then(|| (v.last - v.started).num_seconds());
        let bounced = closed.then_some(pageviews == 1 && n == 1);
        sqlx::query("INSERT INTO visits (id, property_id, visitor_id, started_at, ended_at, landing_path, exit_path, referrer_host, utm_source, utm_medium, utm_campaign, pageviews, events_count, duration_s, bounced, revenue, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(v.id).bind(v.property).bind(v.visitor).bind(fmt(v.started)).bind(&ended)
            .bind(first.path).bind(lastev.path).bind(first.referrer_host).bind(u1).bind(u2).bind(u3)
            .bind(pageviews).bind(n).bind(dur).bind(bounced).bind(unscale(rev)).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
        for &i in &v.events {
            let e = &events[i];
            let at = ts(e.at);
            let (u1, u2, u3) = e
                .utm
                .map_or((None, None, None), |u| (Some(u.0), Some(u.1), u.2));
            sqlx::query("INSERT INTO events (id, property_id, visit_id, visitor_id, name, occurred_at, occurred_on, received_at, path, referrer_host, utm_source, utm_medium, utm_campaign, country_code, device, duration_ms, revenue, value_int, properties, is_bot) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
                .bind(i as i64 + 1).bind(v.property).bind(v.id).bind(v.visitor).bind(e.name).bind(fmt(at))
                .bind(at.format("%Y-%m-%d").to_string()).bind(fmt(at + Duration::seconds(2)))
                .bind(e.path).bind(e.referrer_host).bind(u1).bind(u2).bind(u3)
                .bind(country_of[&e.visitor]).bind(device_of[&e.visitor]).bind(e.duration_ms)
                .bind(e.revenue).bind(e.value_int).bind(e.props).bind(e.visitor == 4)
                .execute(&mut *tx).await?;
        }
    }

    // goals (property 1)
    for (id, kind, pat, name, disp) in [
        (1, "pageview", Some("/checkout"), None, "Checkout"),
        (2, "event", None, Some("purchase"), "Purchase"),
        (3, "pageview", Some("/blog/%"), None, "Blog"),
        (4, "pageview", Some(r"/100\%\_off"), None, "Promo page"),
        (5, "event", None, Some("signup"), "Signup"),
    ] {
        sqlx::query("INSERT INTO goals (id, property_id, kind, path_pattern, event_name, display_name, created_at, updated_at) VALUES (?,1,?,?,?,?,?,?)")
            .bind(id).bind(kind).bind(pat).bind(name).bind(disp).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }
    // conversions: first matching non-bot event per visit (analytics.38); pageview goals match
    // name = 'pageview' and path LIKE pattern ESCAPE '\'
    let like = |pat: &str, path: &str| -> bool {
        let p: Vec<char> = pat.chars().collect();
        let s: Vec<char> = path.chars().collect();
        fn m(p: &[char], s: &[char]) -> bool {
            match p.first() {
                None => s.is_empty(),
                Some('%') => (0..=s.len()).any(|k| m(&p[1..], &s[k..])),
                Some('\\') if p.len() > 1 => !s.is_empty() && s[0] == p[1] && m(&p[2..], &s[1..]),
                Some('_') => !s.is_empty() && m(&p[1..], &s[1..]),
                Some(c) => !s.is_empty() && s[0] == *c && m(&p[1..], &s[1..]),
            }
        }
        m(&p, &s)
    };
    let goal_defs: [(i64, bool, &str); 5] = [
        (1, true, "/checkout"),
        (2, false, "purchase"),
        (3, true, "/blog/%"),
        (4, true, r"/100\%\_off"),
        (5, false, "signup"),
    ];
    let mut cid = 0;
    for (gid, is_path, pat) in goal_defs {
        for v in visits.iter().filter(|v| v.property == 1) {
            let hit = v
                .events
                .iter()
                .map(|&i| &events[i])
                .filter(|e| e.visitor != 4)
                .find(|e| {
                    if is_path {
                        e.name == "pageview" && like(pat, e.path)
                    } else {
                        e.name == pat
                    }
                });
            if let Some(e) = hit {
                cid += 1;
                sqlx::query("INSERT INTO goal_conversions (id, goal_id, visit_id, converted_at, revenue) VALUES (?,?,?,?,?)")
                    .bind(cid).bind(gid).bind(v.id).bind(fmt(ts(e.at))).bind(e.revenue).execute(&mut *tx).await?;
            }
        }
    }

    sqlx::query("INSERT INTO funnels (id, property_id, name, window_minutes, created_at, updated_at) VALUES (1,1,'Checkout funnel',60,?,?)")
        .bind(NOW).bind(NOW).execute(&mut *tx).await?;
    for (id, pos, goal) in [(1, 1, 3), (2, 2, 1), (3, 3, 2)] {
        sqlx::query("INSERT INTO funnel_steps (id, funnel_id, position, goal_id, created_at, updated_at) VALUES (?,1,?,?,?,?)")
            .bind(id).bind(pos).bind(goal).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }

    // rollups of property 1 for every UTC day before NOW's day (non-bot events)
    let today = now.format("%Y-%m-%d").to_string();
    let mut roll: BTreeMap<(String, &str, String), i64> = BTreeMap::new();
    let mut vis_day: BTreeMap<String, std::collections::BTreeSet<i64>> = BTreeMap::new();
    let mut vor_day: BTreeMap<String, std::collections::BTreeSet<i64>> = BTreeMap::new();
    for (i, e) in events.iter().enumerate() {
        if prop_of[&e.visitor] != 1 || e.visitor == 4 {
            continue;
        }
        let day = e.at[..10].to_string();
        if day >= today {
            continue;
        }
        let vid = visits.iter().find(|v| v.events.contains(&i)).unwrap().id;
        vis_day.entry(day.clone()).or_default().insert(vid);
        vor_day.entry(day.clone()).or_default().insert(e.visitor);
        if e.name == "pageview" {
            *roll
                .entry((day.clone(), "pageviews", String::new()))
                .or_default() += 1;
            *roll
                .entry((day.clone(), "pageviews", format!("path:{}", e.path)))
                .or_default() += 1;
        }
        if let Some(r) = e.revenue {
            *roll
                .entry((day.clone(), "revenue", String::new()))
                .or_default() += scaled(r);
            *roll
                .entry((day.clone(), "revenue", format!("path:{}", e.path)))
                .or_default() += scaled(r);
        }
    }
    for (d, s) in &vis_day {
        roll.insert((d.clone(), "visits", String::new()), s.len() as i64);
    }
    for (d, s) in &vor_day {
        roll.insert((d.clone(), "visitors", String::new()), s.len() as i64);
    }
    for ((day, metric, dim), val) in &roll {
        sqlx::query("INSERT INTO daily_rollups (property_id, day, metric, dimension, value, updated_at) VALUES (1,?,?,?,?,?)")
            .bind(day).bind(metric).bind(dim).bind(val).bind(NOW).execute(&mut *tx).await?;
    }

    sqlx::query("INSERT INTO import_jobs (id, property_id, source, status, total_rows, imported_rows, cursor, error, started_at, finished_at, created_at, updated_at) VALUES (1,2,'csv','completed',500,500,NULL,NULL,?,?,?,?), (2,2,'ga4','failed',10000,4000,'4000','row 4001: invalid timestamp',?,NULL,?,?), (3,1,'legacy','queued',NULL,0,NULL,NULL,NULL,NULL,?,?)")
        .bind(NOW).bind(NOW).bind(NOW).bind(NOW).bind(NOW).bind(NOW).bind(NOW).bind(NOW).bind(NOW)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
