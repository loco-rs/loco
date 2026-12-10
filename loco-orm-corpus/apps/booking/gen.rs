//! Booking seed generator over raw sqlx (CONVENTIONS section 1): anchors of SPEC 5.1 plus the
//! generated rows of 5.2, all computed with the T-rules below. Timestamps are written as the text
//! form ActiveRecord reads (`YYYY-MM-DD HH:MM:SS.ffffff`). The T-rule helpers are `pub` so the
//! steps share them (T2 is also re-implemented in `ruby/run.rb` with TZInfo).

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone};
use chrono_tz::Tz;
use sqlx::{Connection, SqliteConnection};

/// `NOW` = 2026-03-06T15:00:00Z as epoch seconds.
pub const NOW: i64 = 1_772_809_200;
pub const GRID: i64 = 900;

// ---------------------------------------------------------------------------------------------
// T-rules
// ---------------------------------------------------------------------------------------------

pub fn tz(name: &str) -> Tz {
    name.parse().expect("zone")
}

/// UTC offset (seconds) of `zone` at the instant `utc`.
pub fn off(zone: Tz, utc: i64) -> i64 {
    let n = DateTime::from_timestamp(utc, 0).unwrap().naive_utc();
    i64::from(zone.offset_from_utc_datetime(&n).fix().local_minus_utc())
}

pub fn naive_secs(n: NaiveDateTime) -> i64 {
    n.and_utc().timestamp()
}

/// T2: local date + wall-clock time to an instant (epoch seconds).
pub fn t2(zone: Tz, date: NaiveDate, time: NaiveTime) -> i64 {
    let l = naive_secs(date.and_time(time));
    let (oa, ob) = (off(zone, l - 86_400), off(zone, l + 86_400));
    let mut valid: Vec<i64> = [oa, ob]
        .into_iter()
        .filter(|o| off(zone, l - o) == *o)
        .collect();
    valid.sort_unstable();
    match valid.last() {
        Some(o) => l - o,
        None => l - oa,
    }
}

/// T3: the local wall-clock datetime of an instant.
pub fn local_of(zone: Tz, utc: i64) -> NaiveDateTime {
    DateTime::from_timestamp(utc + off(zone, utc), 0)
        .unwrap()
        .naive_utc()
}

pub fn fmt_off(secs: i64) -> String {
    let sign = if secs < 0 { '-' } else { '+' };
    let a = secs.abs();
    format!("{sign}{:02}:{:02}", a / 3600, a % 3600 / 60)
}

/// T10 display.
pub fn t10(zone: Tz, utc: i64) -> String {
    format!(
        "{}{}",
        local_of(zone, utc).format("%Y-%m-%dT%H:%M:%S"),
        fmt_off(off(zone, utc))
    )
}

/// CONVENTIONS section 3 timestamp output.
pub fn out_ts(utc: i64) -> String {
    DateTime::from_timestamp(utc, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S.000000Z")
        .to_string()
}

/// Storage text of an instant.
pub fn db_ts(utc: i64) -> String {
    DateTime::from_timestamp(utc, 0)
        .unwrap()
        .format("%Y-%m-%d %H:%M:%S.000000")
        .to_string()
}

pub fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

pub fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

/// Grid slot starts of [start, end).
pub fn slots(start: i64, end: i64) -> Vec<i64> {
    (0..)
        .map(|i| start + i * GRID)
        .take_while(|t| *t < end)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Anchor tables
// ---------------------------------------------------------------------------------------------

pub const LOCATIONS: &[(i64, &str, &str)] = &[
    (1, "New York", "America/New_York"),
    (2, "London", "Europe/London"),
    (3, "Lord Howe", "Australia/Lord_Howe"),
    (4, "Chatham", "Pacific/Chatham"),
    (5, "Kolkata", "Asia/Kolkata"),
    (6, "Sao Paulo", "America/Sao_Paulo"),
];

/// Hours template: list of (weekdays, opens, closes).
type Hours = &'static [(&'static [i16], (u32, u32), (u32, u32))];
const MF: &[i16] = &[1, 2, 3, 4, 5];
const MS: &[i16] = &[1, 2, 3, 4, 5, 6];
const ALL: &[i16] = &[1, 2, 3, 4, 5, 6, 7];

/// (id, location, name, kind, hours)
const ANCHOR_RESOURCES: &[(i64, i64, &str, &str, Hours)] = &[
    (
        1,
        1,
        "NY Chair 1",
        "staff",
        &[
            (MF, (9, 0), (12, 0)),
            (MF, (13, 0), (18, 0)),
            (&[6], (10, 0), (16, 0)),
        ],
    ),
    (2, 1, "NY Night Desk", "room", &[(ALL, (0, 0), (6, 0))]),
    (3, 2, "London Room A", "room", &[(MF, (8, 0), (20, 0))]),
    (4, 2, "London Night", "room", &[(ALL, (0, 0), (4, 0))]),
    (
        5,
        3,
        "Lord Howe Studio",
        "room",
        &[(ALL, (0, 0), (6, 0)), (ALL, (9, 0), (17, 0))],
    ),
    (6, 4, "Chatham Desk", "staff", &[(ALL, (1, 0), (6, 0))]),
    (7, 5, "Kolkata Clinic", "staff", &[(MS, (9, 30), (18, 30))]),
    (8, 6, "Sao Paulo Sala", "room", &[(MF, (9, 0), (18, 0))]),
];

/// Six hour templates for generated resources.
const TEMPLATES: [Hours; 6] = [
    &[(MF, (9, 0), (17, 0))],
    &[(MS, (8, 0), (18, 0))],
    &[(ALL, (10, 0), (22, 0))],
    &[(MF, (8, 0), (12, 0)), (MF, (13, 0), (17, 0))],
    &[(ALL, (0, 0), (6, 0)), (ALL, (18, 0), (23, 45))],
    &[(&[2, 3, 4, 5, 6], (11, 0), (19, 0))],
];

/// (id, location, name, duration, buffer, price)
const ANCHOR_SERVICES: &[(i64, i64, &str, i32, i32, &str)] = &[
    (1, 1, "Haircut 45", 45, 15, "60.00"),
    (2, 1, "Quick 15", 15, 0, "20.00"),
    (3, 1, "Long 90", 90, 0, "150.00"),
    (4, 1, "Consult 60", 60, 0, "90.00"),
    (5, 2, "Consult 60", 60, 0, "75.00"),
    (6, 3, "Consult 60", 60, 0, "75.00"),
    (7, 4, "Consult 60", 60, 0, "75.00"),
    (8, 5, "Consult 60", 60, 0, "5000.00"),
    (9, 6, "Consult 60", 60, 0, "75.00"),
];

// ---------------------------------------------------------------------------------------------
// Deterministic generator
// ---------------------------------------------------------------------------------------------

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
    pub fn pct(&mut self, p: u64) -> bool {
        self.below(100) < p
    }
}

#[derive(Clone)]
struct Res {
    id: i64,
    loc: i64,
    name: String,
    kind: &'static str,
    zone: Tz,
    hours: Vec<(i16, NaiveTime, NaiveTime)>,
    anchor: bool,
}

#[derive(Clone)]
struct Svc {
    id: i64,
    loc: i64,
    name: String,
    dur: i32,
    buf: i32,
    price: String,
}

struct Bk {
    id: i64,
    res: i64,
    svc: i64,
    cust: i64,
    series: Option<i64>,
    start: i64,
    end: i64,
    local_date: NaiveDate,
    status: &'static str,
    hold: Option<i64>,
    cancelled: Option<i64>,
    price: String,
    notes: Option<String>,
    ext: Option<String>,
    created: i64,
    updated: i64,
    slots: Vec<i64>,
}

fn expand_hours(h: Hours) -> Vec<(i16, NaiveTime, NaiveTime)> {
    let mut v = Vec::new();
    for (days, o, c) in h {
        for dw in *days {
            v.push((*dw, hm(o.0, o.1), hm(c.0, c.1)));
        }
    }
    v
}

const NAMES: &[&str] = &[
    "Ana Silva",
    "Bo Chen",
    "Carla Gomez",
    "Dev Patel",
    "Eli Cohen",
    "Fay Wong",
    "Gus Lund",
    "Hana Sato",
    "Ivo Novak",
    "Jo Kim",
    "Kai Berg",
    "Lena Roth",
    "Max Frei",
    "Nia Okoye",
    "O'Brien, Pat",
    "Quinn \"Q\" Lee",
    "Rae 100%",
    "Sam_Under",
    "back\\slash",
];
const UNI_NAMES: &[&str] = &[
    "Zo\u{eb}",
    "Zoe\u{308}",
    "Ren\u{e9}e",
    "Rene\u{301}e",
    "\u{5f20}\u{4f1f}",
    "\u{645}\u{62d}\u{645}\u{62f}",
    "\u{5d3}\u{5e0}\u{5d9}\u{5d0}\u{5dc}",
    "Smile \u{1f600}",
    "Fam \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "a\u{200b}b",
    "\u{202e}rtl\u{202c}",
    "\u{1d11e} clef",
    "\u{3b1}\u{3b2}\u{3b3}",
    "Ma\u{f1}ana",
];
const ODD_TEXT: &[&str] = &[
    "",
    " ",
    "  \t ",
    "it's",
    "say \"hi\"",
    "back\\slash",
    "100% sure",
    "a_b",
    "50%_off",
    "line1\nline2",
    "\u{1f600}",
    "Caf\u{e9}",
    "Cafe\u{301}",
];

fn civil_days(a: NaiveDate, b: NaiveDate) -> i64 {
    (b - a).num_days()
}

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_with(url, seed, scale, &[]).await
}

/// SPEC 5.3 shapes, applied to generated rows (ids >= 1000 / non-anchor) after the base seed.
/// Unknown ids are ignored. S.time.* live in the base grid; S.sort.ties, S.key.composite2 and
/// S.rows.large_1e6 are not applied here.
async fn apply_shapes(
    tx: &mut sqlx::SqliteConnection,
    shapes: &[String],
    scale: i64,
) -> Result<(), sqlx::Error> {
    let on = |id: &str| shapes.iter().any(|s| s == id);
    if on("S.null.heavy") {
        sqlx::query(
            "UPDATE bookings SET notes = NULL, external_calendar_id = NULL WHERE id >= 1000",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE customers SET time_zone = NULL WHERE id >= 100")
            .execute(&mut *tx)
            .await?;
    }
    if on("S.str.empty_ws") {
        sqlx::query("UPDATE bookings SET notes = CASE id % 3 WHEN 0 THEN '' WHEN 1 THEN '   ' ELSE char(9) || char(10) END WHERE id >= 1000 AND id % 5 = 0").execute(&mut *tx).await?;
        sqlx::query("UPDATE closures SET reason = '' WHERE id >= 100 AND id % 2 = 0")
            .execute(&mut *tx)
            .await?;
    }
    if on("S.str.quoting") {
        sqlx::query(r#"UPDATE bookings SET notes = CASE id % 4 WHEN 0 THEN 'it''s "quoted"' WHEN 1 THEN 'back\slash' WHEN 2 THEN 'a;b--c' ELSE '''); DROP TABLE x;--' END WHERE id >= 1000 AND id % 5 = 1"#).execute(&mut *tx).await?;
        sqlx::query(
            r#"UPDATE closures SET reason = 'it''s "closed"' WHERE id >= 100 AND id % 2 = 1"#,
        )
        .execute(&mut *tx)
        .await?;
    }
    if on("S.str.like_meta") {
        sqlx::query(r"UPDATE bookings SET notes = CASE id % 3 WHEN 0 THEN '100%' WHEN 1 THEN 'a_b' ELSE '50%_off\' END WHERE id >= 1000 AND id % 5 = 2").execute(&mut *tx).await?;
    }
    let groups: [(&str, [&str; 3]); 3] = [
        (
            "S.uni.normalization",
            ["Cafe\u{301}", "Caf\u{e9}", "Stra\u{df}e"],
        ),
        (
            "S.uni.astral",
            [
                "\u{1f600} Smile",
                "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
                "\u{10348}",
            ],
        ),
        (
            "S.uni.bidi_invisible",
            ["\u{5e9}\u{5dc}\u{5d5}\u{5dd}", "a\u{200b}b", "\u{202e}rtl"],
        ),
    ];
    let names: Vec<&str> = groups
        .iter()
        .filter(|(k, _)| on(k))
        .flat_map(|(_, v)| v.iter().copied())
        .collect();
    for (i, n) in names.iter().enumerate() {
        sqlx::query("UPDATE customers SET name = ? WHERE id >= 1000 AND id % ? = ?")
            .bind(*n)
            .bind(names.len() as i64 * 7)
            .bind(i as i64)
            .execute(&mut *tx)
            .await?;
    }
    if on("S.dec.precision") {
        sqlx::query("UPDATE bookings SET price = CASE id % 2 WHEN 0 THEN '0.00' ELSE '99999999.99' END WHERE id >= 1000 AND id % 9 = 0").execute(&mut *tx).await?;
    }
    if on("S.time.dst") || on("S.time.range") || on("S.time.offset") {
        // bookings 100..: instants around the Berlin DST transitions, the year
        // boundary and fractional-offset edges (UTC storage, date-only local_date)
        let at = [
            (
                "2024-10-27 00:30:00.000000",
                "2024-10-27 01:30:00.000000",
                "2024-10-27",
            ),
            (
                "2024-10-27 01:00:00.000000",
                "2024-10-27 02:00:00.000000",
                "2024-10-27",
            ),
            (
                "2025-03-30 00:30:00.000000",
                "2025-03-30 01:30:00.000000",
                "2025-03-30",
            ),
            (
                "2025-03-30 01:00:00.000000",
                "2025-03-30 02:00:00.000000",
                "2025-03-30",
            ),
            (
                "1999-12-31 23:30:00.000000",
                "2000-01-01 00:30:00.000000",
                "2000-01-01",
            ),
            (
                "2038-01-19 03:14:07.000000",
                "2038-01-19 04:14:07.000000",
                "2038-01-19",
            ),
            (
                "2025-06-15 12:00:00.000001",
                "2025-06-15 13:00:00.000001",
                "2025-06-15",
            ),
        ];
        for (i, (st, en, ld)) in at.iter().enumerate() {
            sqlx::query("INSERT INTO bookings (id, resource_id, service_id, customer_id, series_id, starts_at, ends_at, local_date, status, hold_expires_at, cancelled_at, price, notes, external_calendar_id, lock_version, created_at, updated_at) VALUES (?, (SELECT MIN(id) FROM resources), (SELECT MIN(id) FROM services), (SELECT MIN(id) FROM customers), NULL, ?, ?, ?, 'confirmed', NULL, NULL, '10.00', NULL, NULL, 0, '2020-01-01 00:00:00.000000', '2020-01-01 00:00:00.000000')")
                .bind(100 + i as i64).bind(st).bind(en).bind(ld).execute(&mut *tx).await?;
        }
    }
    if on("S.rows.large_1e6") {
        // up to 1e6 booking_slots (composite key) hung on one generated booking
        let n = (100_000i64 * scale).min(1_000_000);
        sqlx::query("WITH RECURSIVE c(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM c WHERE i < ?) INSERT INTO booking_slots (resource_id, slot_start, booking_id) SELECT (SELECT MAX(id) FROM resources), strftime('%Y-%m-%d %H:%M:%S', '2100-01-01', '+' || (i*15) || ' minutes') || '.000000', (SELECT MIN(id) FROM bookings WHERE id >= 1000) FROM c")
            .bind(n - 1).execute(&mut *tx).await?;
    }
    if on("S.rows.empty") {
        sqlx::query("DELETE FROM waitlist_entries")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM closures WHERE id >= 100")
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub async fn seed_with(
    url: &str,
    seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    let mut rng = Rng::new(seed ^ 0xB00C);
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let now = db_ts(NOW);
    let scale = i64::from(scale.max(1));

    // ---- locations
    for (id, name, zone) in LOCATIONS {
        sqlx::query("INSERT INTO locations (id, name, time_zone, created_at, updated_at) VALUES (?,?,?,?,?)")
            .bind(id).bind(name).bind(zone).bind(&now).bind(&now).execute(&mut *tx).await?;
    }
    let zone_of_loc: HashMap<i64, Tz> = LOCATIONS.iter().map(|(i, _, z)| (*i, tz(z))).collect();

    // ---- resources
    let mut resources: Vec<Res> = Vec::new();
    for (id, loc, name, kind, hours) in ANCHOR_RESOURCES {
        resources.push(Res {
            id: *id,
            loc: *loc,
            name: (*name).into(),
            kind,
            zone: zone_of_loc[loc],
            hours: expand_hours(hours),
            anchor: true,
        });
    }
    let gen_counts = [
        (1, 3 * scale),
        (2, 3 * scale),
        (3, 4 * scale),
        (4, 4 * scale),
        (5, 4 * scale),
        (6, 4 * scale),
    ];
    let kinds = ["room", "staff", "equipment"];
    let mut gid = 100;
    for (loc, n) in gen_counts {
        for k in 0..n {
            let hours = expand_hours(TEMPLATES[((loc + k) % 6) as usize]);
            let lname = LOCATIONS[(loc - 1) as usize].1;
            resources.push(Res {
                id: gid,
                loc,
                name: format!("{lname} Gen {}", k + 1),
                kind: kinds[(k % 3) as usize],
                zone: zone_of_loc[&loc],
                hours,
                anchor: false,
            });
            gid += 1;
        }
    }
    for r in &resources {
        sqlx::query("INSERT INTO resources (id, location_id, name, kind, active, created_at, updated_at) VALUES (?,?,?,?,1,?,?)")
            .bind(r.id).bind(r.loc).bind(&r.name).bind(r.kind).bind(&now).bind(&now).execute(&mut *tx).await?;
        // weekly_hours ids follow insertion order
        for (wd, o, cl) in &r.hours {
            sqlx::query("INSERT INTO weekly_hours (resource_id, weekday, opens_at, closes_at) VALUES (?,?,?,?)")
                .bind(r.id).bind(wd).bind(o.format("%H:%M:%S").to_string()).bind(cl.format("%H:%M:%S").to_string())
                .execute(&mut *tx).await?;
        }
    }

    // ---- services
    let mut services: Vec<Svc> = ANCHOR_SERVICES
        .iter()
        .map(|(id, loc, name, dur, buf, price)| Svc {
            id: *id,
            loc: *loc,
            name: (*name).into(),
            dur: *dur,
            buf: *buf,
            price: (*price).into(),
        })
        .collect();
    let gen_svc_locs = [1, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6];
    for (k, sid) in (0..(11 * scale) as usize).zip(100..) {
        let loc = gen_svc_locs[k % 11];
        let dur = 15 * rng.range(1, 12) as i32;
        let buf = if rng.pct(30) { 15 } else { 0 };
        let price = match k {
            0 => "0.00".to_string(),
            1 => "99999999.99".to_string(),
            _ => format!("{}.{:02}", rng.range(5, 500), rng.range(0, 99)),
        };
        services.push(Svc {
            id: sid,
            loc,
            name: format!("Svc {k}"),
            dur,
            buf,
            price,
        });
    }
    for s in &services {
        sqlx::query("INSERT INTO services (id, location_id, name, duration_minutes, buffer_minutes, price, active) VALUES (?,?,?,?,?,?,1)")
            .bind(s.id).bind(s.loc).bind(&s.name).bind(s.dur).bind(s.buf).bind(&s.price).execute(&mut *tx).await?;
    }
    let by_id_svc: HashMap<i64, Svc> = services.iter().map(|s| (s.id, s.clone())).collect();

    // ---- customers
    let zones = [
        "America/New_York",
        "Europe/London",
        "Australia/Lord_Howe",
        "Pacific/Chatham",
        "Asia/Kolkata",
        "America/Sao_Paulo",
        "America/Los_Angeles",
    ];
    let mut customers: Vec<(i64, String, String, Option<String>)> = vec![
        (
            1,
            "alice@example.com".into(),
            "Alice Anchor".into(),
            Some("America/Los_Angeles".into()),
        ),
        (2, "bob@example.com".into(), "Bob Anchor".into(), None),
        (3, "zoe-nfc@example.com".into(), "Zo\u{eb}".into(), None),
        (4, "zoe-nfd@example.com".into(), "Zoe\u{308}".into(), None),
    ];
    for i in 1..=4 {
        customers.push((
            4 + i,
            format!("wait{i}@example.com"),
            format!("Waiter {i}"),
            None,
        ));
    }
    for i in 1..=32 {
        customers.push((
            8 + i,
            format!("race{i:02}@example.com"),
            format!("Racer {i}"),
            None,
        ));
    }
    let ncust = 5000 * scale;
    let first_gen = 1000;
    for k in 0..(ncust - 40) {
        let name = if rng.pct(15) {
            UNI_NAMES[rng.below(UNI_NAMES.len() as u64) as usize].to_string()
        } else {
            NAMES[rng.below(NAMES.len() as u64) as usize].to_string()
        };
        let zone = if rng.pct(40) {
            None
        } else {
            Some(zones[rng.below(7) as usize].to_string())
        };
        customers.push((first_gen + k, format!("c{k}@example.com"), name, zone));
    }
    for (id, email, name, zone) in &customers {
        sqlx::query("INSERT INTO customers (id, email, name, time_zone, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(email).bind(name).bind(zone).bind(&now).bind(&now).execute(&mut *tx).await?;
    }
    let gen_cust: Vec<i64> = (0..ncust - 40).map(|k| first_gen + k).collect();

    // ---- closures (anchors first so ids stay low)
    let mut whole: HashSet<(i64, NaiveDate)> = HashSet::new();
    let mut res_closed: HashSet<(i64, NaiveDate)> = HashSet::new();
    let mut closures: Vec<(i64, Option<i64>, NaiveDate, String)> = vec![
        (5, Some(7), d(2026, 3, 14), "Staff training".into()),
        (6, None, d(2026, 3, 9), "Municipal holiday".into()),
        (6, None, d(2026, 3, 9), "Municipal holiday".into()),
    ];
    for loc in 1..=6 {
        for y in 2023..=2028 {
            closures.push((loc, None, d(y, 1, 1), "New Year".into()));
            closures.push((loc, None, d(y, 12, 25), "Christmas".into()));
        }
    }
    let gen_res: Vec<&Res> = resources.iter().filter(|r| !r.anchor).collect();
    let target_closures = 200 * scale as usize;
    while closures.len() < target_closures {
        let r = gen_res[rng.below(gen_res.len() as u64) as usize];
        let date = d(2023, 1, 1)
            + Duration::days(rng.below(civil_days(d(2023, 1, 1), d(2028, 12, 31)) as u64) as i64);
        if res_closed.contains(&(r.id, date)) {
            continue;
        }
        let reason = ODD_TEXT[rng.below(ODD_TEXT.len() as u64) as usize].to_string();
        res_closed.insert((r.id, date));
        closures.push((r.loc, Some(r.id), date, reason));
    }
    for (loc, rid, date, _) in &closures {
        match rid {
            None => {
                whole.insert((*loc, *date));
            }
            Some(r) => {
                res_closed.insert((*r, *date));
            }
        }
    }
    for (loc, rid, date, reason) in &closures {
        sqlx::query(
            "INSERT INTO closures (location_id, resource_id, local_date, reason) VALUES (?,?,?,?)",
        )
        .bind(loc)
        .bind(rid)
        .bind(date.to_string())
        .bind(reason)
        .execute(&mut *tx)
        .await?;
    }

    // ---- series (anchors first)
    let wd_ny = 1i16;
    type SeriesRow<'a> = (
        i64,
        &'a str,
        i64,
        i64,
        i64,
        &'a str,
        i16,
        Option<i16>,
        Option<i16>,
        NaiveTime,
        NaiveDate,
        NaiveDate,
    );
    let series_rows: Vec<SeriesRow> = vec![
        (
            1,
            "anchor-weekly-ny",
            1,
            1,
            4,
            "weekly",
            1,
            Some(wd_ny),
            None,
            hm(9, 0),
            d(2026, 2, 2),
            d(2026, 4, 27),
        ),
        (
            2,
            "anchor-weekly-london",
            2,
            3,
            5,
            "weekly",
            1,
            Some(2),
            None,
            hm(9, 0),
            d(2026, 3, 17),
            d(2026, 4, 14),
        ),
        (
            3,
            "anchor-monthly-31",
            1,
            7,
            8,
            "monthly",
            1,
            None,
            Some(31),
            hm(10, 0),
            d(2026, 1, 31),
            d(2026, 12, 31),
        ),
        (
            4,
            "anchor-daily-lordhowe",
            2,
            5,
            6,
            "daily",
            1,
            None,
            None,
            hm(2, 15),
            d(2026, 10, 1),
            d(2026, 10, 7),
        ),
    ];
    for (id, label, cust, res, svc, freq, interval, wd, dom, t, s, u) in &series_rows {
        sqlx::query("INSERT INTO series (id, label, customer_id, resource_id, service_id, freq, \"interval\", weekday, day_of_month, local_start_time, starts_on, until_on, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(label).bind(cust).bind(res).bind(svc).bind(freq).bind(interval).bind(wd).bind(dom)
            .bind(t.format("%H:%M:%S").to_string()).bind(s.to_string()).bind(u.to_string()).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }
    for k in 0..(296 * scale) {
        let r = &resources[rng.below(resources.len() as u64) as usize];
        let svcs: Vec<&Svc> = services.iter().filter(|s| s.loc == r.loc).collect();
        let s = svcs[rng.below(svcs.len() as u64) as usize];
        let p = rng.below(10);
        let (freq, wd, dom) = match p {
            0 => ("daily", None, None),
            1 => ("monthly", None, Some(rng.range(1, 31) as i16)),
            _ => ("weekly", Some(rng.range(1, 7) as i16), None),
        };
        let start = d(2025, 1, 1) + Duration::days(rng.below(900) as i64);
        let until = start + Duration::days(rng.range(30, 400));
        sqlx::query("INSERT INTO series (id, label, customer_id, resource_id, service_id, freq, \"interval\", weekday, day_of_month, local_start_time, starts_on, until_on, created_at, updated_at) VALUES (?,NULL,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(100 + k).bind(gen_cust[rng.below(gen_cust.len() as u64) as usize]).bind(r.id).bind(s.id).bind(freq)
            .bind(rng.range(1, 3)).bind(wd).bind(dom)
            .bind(hm(rng.range(8, 17) as u32, 15 * rng.range(0, 3) as u32).format("%H:%M:%S").to_string())
            .bind(start.to_string()).bind(until.to_string()).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }

    // ---- bookings
    let res_by_id: HashMap<i64, &Res> = resources.iter().map(|r| (r.id, r)).collect();
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    let mut bookings: Vec<Bk> = Vec::new();

    let anchor_bk = |bookings: &mut Vec<Bk>,
                     taken: &mut HashSet<(i64, i64)>,
                     id: i64,
                     res: i64,
                     svc: i64,
                     cust: i64,
                     start: i64,
                     status: &'static str,
                     hold: Option<i64>,
                     ext: Option<&str>,
                     series: Option<i64>,
                     created: i64| {
        let s = &by_id_svc[&svc];
        let r = res_by_id[&res];
        let end = start + i64::from(s.dur) * 60;
        let occ = slots(start, end + i64::from(s.buf) * 60);
        let live = !matches!(status, "cancelled" | "expired");
        if live {
            for t in &occ {
                assert!(taken.insert((res, *t)), "anchor slot collision {id}");
            }
        }
        bookings.push(Bk {
            id,
            res,
            svc,
            cust,
            series,
            start,
            end,
            local_date: local_of(r.zone, start).date(),
            status,
            hold,
            cancelled: None,
            price: s.price.clone(),
            notes: None,
            ext: ext.map(Into::into),
            created,
            updated: created,
            slots: if live { occ } else { vec![] },
        });
    };
    let ny = tz("America/New_York");
    let ldn = tz("Europe/London");
    let kol = tz("Asia/Kolkata");
    anchor_bk(
        &mut bookings,
        &mut taken,
        1,
        1,
        1,
        1,
        t2(ny, d(2026, 3, 9), hm(10, 0)),
        "confirmed",
        None,
        Some("anchor:ny-mon-10"),
        None,
        NOW,
    );
    anchor_bk(
        &mut bookings,
        &mut taken,
        2,
        1,
        2,
        2,
        t2(ny, d(2026, 3, 10), hm(14, 0)),
        "held",
        Some(NOW - 300),
        Some("anchor:ny-stale-hold"),
        None,
        NOW,
    );
    anchor_bk(
        &mut bookings,
        &mut taken,
        3,
        1,
        2,
        2,
        t2(ny, d(2026, 3, 10), hm(15, 0)),
        "held",
        Some(NOW + 600),
        Some("anchor:ny-live-hold"),
        None,
        NOW,
    );
    anchor_bk(
        &mut bookings,
        &mut taken,
        4,
        1,
        4,
        1,
        t2(ny, d(2026, 3, 11), hm(9, 0)),
        "confirmed",
        None,
        Some("anchor:ny-cancel-me"),
        None,
        NOW,
    );
    anchor_bk(
        &mut bookings,
        &mut taken,
        5,
        3,
        5,
        2,
        t2(ldn, d(2026, 3, 31), hm(9, 0)),
        "confirmed",
        None,
        Some("anchor:london-collide"),
        None,
        NOW,
    );
    for (i, h) in [9, 11, 15].iter().enumerate() {
        anchor_bk(
            &mut bookings,
            &mut taken,
            6 + i as i64,
            3,
            5,
            2,
            t2(ldn, d(2026, 4, 3), hm(*h, 0)),
            "confirmed",
            None,
            Some(&format!("anchor:gf-{}", i + 1)),
            None,
            NOW,
        );
    }
    anchor_bk(
        &mut bookings,
        &mut taken,
        9,
        7,
        8,
        1,
        t2(kol, d(2028, 2, 29), hm(10, 0)),
        "confirmed",
        None,
        Some("anchor:leap-1"),
        None,
        NOW,
    );
    anchor_bk(
        &mut bookings,
        &mut taken,
        10,
        7,
        8,
        1,
        t2(kol, d(2028, 2, 29), hm(14, 30)),
        "confirmed",
        None,
        Some("anchor:leap-2"),
        None,
        NOW,
    );
    // second 01:00 on 2026-11-01 in New York = 06:00Z
    let second_one = naive_secs(d(2026, 11, 1).and_time(hm(6, 0)));
    anchor_bk(
        &mut bookings,
        &mut taken,
        11,
        2,
        4,
        1,
        second_one,
        "confirmed",
        None,
        Some("anchor:overlap-night"),
        None,
        NOW,
    );
    // weekly-ny occurrences before NOW: completed, series 1, alice
    let mut id = 13;
    let mut date = d(2026, 2, 2);
    while date <= d(2026, 4, 27) {
        let t = t2(ny, date, hm(9, 0));
        if t < NOW {
            anchor_bk(
                &mut bookings,
                &mut taken,
                id,
                1,
                4,
                1,
                t,
                "completed",
                None,
                None,
                Some(1),
                t - 86_400 * 7,
            );
            id += 1;
        }
        date += Duration::days(7);
    }
    // alice: 21 more completed + 4 no_show; bob: 6 completed (NY Chair 1, past, quick services)
    let weekday_on_or_after = |mut dt: NaiveDate| {
        while dt.weekday().number_from_monday() > 5 {
            dt += Duration::days(1);
        }
        dt
    };
    let mut base = d(2025, 10, 1);
    for i in 0..25 {
        let dt = weekday_on_or_after(base);
        base = dt + Duration::days(2);
        let status = if i % 6 == 5 { "no_show" } else { "completed" };
        let t = t2(ny, dt, hm(14, 0));
        anchor_bk(
            &mut bookings,
            &mut taken,
            id,
            1,
            2,
            1,
            t,
            status,
            None,
            None,
            None,
            t - 86_400 * 3,
        );
        id += 1;
    }
    let mut base = d(2025, 12, 1);
    for _ in 0..6 {
        let dt = weekday_on_or_after(base);
        base = dt + Duration::days(2);
        let t = t2(ny, dt, hm(15, 0));
        anchor_bk(
            &mut bookings,
            &mut taken,
            id,
            1,
            2,
            2,
            t,
            "completed",
            None,
            None,
            None,
            t - 86_400 * 3,
        );
        id += 1;
    }
    assert!(id < 100, "anchor booking ids overflow: {id}");
    let anchor_cust_count = bookings
        .iter()
        .filter(|b| b.cust == 1 && b.start < NOW)
        .count();
    assert_eq!(anchor_cust_count, 30);

    // DST transition days per zone (local dates whose UTC offset changes inside the day)
    let mut dst_days: HashMap<i64, Vec<NaiveDate>> = HashMap::new();
    for (loc, zone) in &zone_of_loc {
        let mut v = Vec::new();
        let mut dt = d(2023, 1, 1);
        while dt <= d(2028, 12, 31) {
            let a = off(*zone, naive_secs(dt.and_time(hm(0, 0))) - 18 * 3600);
            let b = off(
                *zone,
                naive_secs((dt + Duration::days(1)).and_time(hm(0, 0))) - 18 * 3600,
            );
            if a != b {
                v.push(dt);
            }
            dt += Duration::days(1);
        }
        dst_days.insert(*loc, v);
    }

    let cutoff = d(2026, 3, 1);
    let total = 60_000 * scale as usize;
    let tie_instant = best_tie_instant(&resources);
    let mut next_id = 1000;

    // 50 bookings with the same starts_at on different resources (as many as are open then)
    let mut ties = 0;
    for r in &resources {
        if ties >= 50 {
            break;
        }
        let svc = services
            .iter()
            .find(|s| s.loc == r.loc && s.dur == 60 && s.buf == 0)
            .unwrap();
        if let Some(()) = try_place(r, svc, tie_instant, &whole, &res_closed, &mut taken) {
            let occ = slots(tie_instant, tie_instant + i64::from(svc.dur + svc.buf) * 60);
            for t in &occ {
                taken.insert((r.id, *t));
            }
            let cust = gen_cust[rng.below(gen_cust.len() as u64) as usize];
            bookings.push(Bk {
                id: next_id,
                res: r.id,
                svc: svc.id,
                cust,
                series: None,
                start: tie_instant,
                end: tie_instant + i64::from(svc.dur) * 60,
                local_date: local_of(r.zone, tie_instant).date(),
                status: "completed",
                hold: None,
                cancelled: None,
                price: svc.price.clone(),
                notes: None,
                ext: None,
                created: tie_instant - 86_400 * 5,
                updated: tie_instant - 86_400 * 5,
                slots: occ,
            });
            next_id += 1;
            ties += 1;
        }
    }

    let mut attempts = 0u64;
    while attempts < 50_000_000 {
        if (next_id - 1000) as usize >= total {
            break;
        }
        attempts += 1;
        let r = &resources[rng.below(resources.len() as u64) as usize];
        let dt = if rng.pct(2) && !dst_days[&r.loc].is_empty() {
            let v = &dst_days[&r.loc];
            v[rng.below(v.len() as u64) as usize]
        } else {
            d(2023, 1, 1)
                + Duration::days(
                    rng.below(civil_days(d(2023, 1, 1), d(2028, 12, 31)) as u64 + 1) as i64,
                )
        };
        if r.anchor && dt >= cutoff {
            continue;
        }
        if whole.contains(&(r.loc, dt)) || res_closed.contains(&(r.id, dt)) {
            continue;
        }
        let wd = dt.weekday().number_from_monday() as i16;
        let rows: Vec<_> = r.hours.iter().filter(|h| h.0 == wd).collect();
        if rows.is_empty() {
            continue;
        }
        let (_, o, cl) = rows[rng.below(rows.len() as u64) as usize];
        let (open_t, close_t) = (t2(r.zone, dt, *o), t2(r.zone, dt, *cl));
        let svcs: Vec<&Svc> = services.iter().filter(|s| s.loc == r.loc).collect();
        let svc = svcs[rng.below(svcs.len() as u64) as usize];
        let need = i64::from(svc.dur + svc.buf) * 60;
        let hour = match rng.below(100) {
            0..=34 => rng.range(10, 11),
            35..=69 => rng.range(14, 15),
            _ => rng.range(0, 23),
        } as u32;
        let t = t2(r.zone, dt, hm(hour, 15 * rng.below(4) as u32));
        if t < open_t || t + need > close_t {
            continue;
        }
        let past = t < NOW;
        let status: &'static str = if past {
            match rng.below(100) {
                0..=87 => "completed",
                88..=91 => "no_show",
                _ => "cancelled",
            }
        } else {
            match rng.below(100) {
                0..=91 => "confirmed",
                92..=98 => "cancelled",
                _ => "held",
            }
        };
        let live = status != "cancelled";
        let occ = slots(t, t + need);
        if live && occ.iter().any(|s| taken.contains(&(r.id, *s))) {
            continue;
        }
        if live {
            for s in &occ {
                taken.insert((r.id, *s));
            }
        }
        let lead = rng.range(3600, 45 * 86_400);
        let created = (t - lead).min(NOW);
        let cancelled = if status == "cancelled" {
            Some(created.max(t - 86_400).min(NOW))
        } else {
            None
        };
        let hold = if status == "held" {
            Some(NOW + 60 * rng.range(1, 60))
        } else {
            None
        };
        let notes = if dt >= d(2025, 1, 1) && rng.pct(2) {
            Some(ODD_TEXT[rng.below(ODD_TEXT.len() as u64) as usize].to_string())
        } else {
            None
        };
        bookings.push(Bk {
            id: next_id,
            res: r.id,
            svc: svc.id,
            cust: gen_cust[rng.below(gen_cust.len() as u64) as usize],
            series: None,
            start: t,
            end: t + i64::from(svc.dur) * 60,
            local_date: local_of(r.zone, t).date(),
            status,
            hold,
            cancelled,
            price: svc.price.clone(),
            notes,
            ext: None,
            created,
            updated: cancelled.unwrap_or(created),
            slots: if live { occ } else { vec![] },
        });
        next_id += 1;
    }

    let mut bk_stmt_rows = 0u64;
    for b in &bookings {
        let ts = |x: i64| db_ts(x);
        sqlx::query("INSERT INTO bookings (id, resource_id, service_id, customer_id, series_id, starts_at, ends_at, local_date, status, hold_expires_at, cancelled_at, price, notes, external_calendar_id, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,0,?,?)")
            .bind(b.id).bind(b.res).bind(b.svc).bind(b.cust).bind(b.series).bind(ts(b.start)).bind(ts(b.end))
            .bind(b.local_date.to_string()).bind(b.status).bind(b.hold.map(ts)).bind(b.cancelled.map(ts))
            .bind(&b.price).bind(&b.notes).bind(&b.ext).bind(ts(b.created)).bind(ts(b.updated))
            .execute(&mut *tx).await?;
        for s in &b.slots {
            sqlx::query(
                "INSERT INTO booking_slots (resource_id, slot_start, booking_id) VALUES (?,?,?)",
            )
            .bind(b.res)
            .bind(ts(*s))
            .bind(b.id)
            .execute(&mut *tx)
            .await?;
            bk_stmt_rows += 1;
        }
    }
    let _ = bk_stmt_rows;

    // ---- waitlist (anchors first)
    let wl = [
        (hm(9, 0), hm(11, 0)),
        (hm(10, 0), hm(10, 0)),
        (hm(13, 0), hm(17, 0)),
        (hm(9, 0), hm(17, 0)),
    ];
    for (i, (e, l)) in wl.iter().enumerate() {
        sqlx::query("INSERT INTO waitlist_entries (id, resource_id, customer_id, service_id, local_date, earliest, latest, position, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(1 + i as i64).bind(1).bind(5 + i as i64).bind(1).bind(d(2026, 3, 9).to_string())
            .bind(e.format("%H:%M:%S").to_string()).bind(l.format("%H:%M:%S").to_string()).bind(1 + i as i64).bind(&now)
            .execute(&mut *tx).await?;
    }
    let mut wl_id = 100;
    let mut made = 0;
    let target = 496 * scale;
    let mut group = 0;
    while made < target {
        let r = gen_res[rng.below(gen_res.len() as u64) as usize];
        let dt = d(2026, 3, 7) + Duration::days(rng.below(400) as i64 + group % 3);
        group += 1;
        let n = rng.range(1, 3).min(target - made);
        let svcs: Vec<&Svc> = services.iter().filter(|s| s.loc == r.loc).collect();
        let mut used: HashSet<i64> = HashSet::new();
        for pos in 1..=n {
            let cust = loop {
                let cu = gen_cust[rng.below(gen_cust.len() as u64) as usize];
                if used.insert(cu) {
                    break cu;
                }
            };
            let e = hm(rng.range(8, 12) as u32, 0);
            let l = hm(rng.range(12, 18) as u32, 0);
            let r_ok = sqlx::query("INSERT OR IGNORE INTO waitlist_entries (id, resource_id, customer_id, service_id, local_date, earliest, latest, position, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
                .bind(wl_id).bind(r.id).bind(cust).bind(svcs[rng.below(svcs.len() as u64) as usize].id).bind(dt.to_string())
                .bind(e.format("%H:%M:%S").to_string()).bind(l.format("%H:%M:%S").to_string()).bind(pos).bind(&now)
                .execute(&mut *tx).await?;
            if r_ok.rows_affected() == 1 {
                wl_id += 1;
                made += 1;
            }
        }
    }
    apply_shapes(&mut tx, shapes, scale).await?;
    tx.commit().await?;
    Ok(())
}

/// The instant on 2025-06-10 (15-minute steps) at which the most resources are open for an hour.
fn best_tie_instant(resources: &[Res]) -> i64 {
    let base = naive_secs(d(2025, 6, 10).and_time(hm(0, 0)));
    let mut best = (0usize, base);
    for k in 0..96 {
        let t = base + k * GRID;
        let n = resources.iter().filter(|r| open_for(r, t, 3600)).count();
        if n > best.0 {
            best = (n, t);
        }
    }
    best.1
}

fn open_for(r: &Res, t: i64, len: i64) -> bool {
    let local = local_of(r.zone, t);
    let dt = local.date();
    let wd = dt.weekday().number_from_monday() as i16;
    r.hours
        .iter()
        .filter(|h| h.0 == wd)
        .any(|(_, o, c)| t >= t2(r.zone, dt, *o) && t + len <= t2(r.zone, dt, *c))
}

fn try_place(
    r: &Res,
    svc: &Svc,
    t: i64,
    whole: &HashSet<(i64, NaiveDate)>,
    res_closed: &HashSet<(i64, NaiveDate)>,
    taken: &mut HashSet<(i64, i64)>,
) -> Option<()> {
    let dt = local_of(r.zone, t).date();
    if whole.contains(&(r.loc, dt)) || res_closed.contains(&(r.id, dt)) {
        return None;
    }
    let need = i64::from(svc.dur + svc.buf) * 60;
    if !open_for(r, t, need) {
        return None;
    }
    if slots(t, t + need)
        .iter()
        .any(|s| taken.contains(&(r.id, *s)))
    {
        return None;
    }
    Some(())
}
