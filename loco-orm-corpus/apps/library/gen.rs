//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Timestamps are
//! exactly `NOW`; dates are ISO text.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";
pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const BRANCHES: &[(i64, &str, &str, &str)] = &[
    (1, "MAIN", "Main Library", "1990-05-01"),
    (2, "EAST", "East Branch", "2001-09-15"),
    (3, "ÖST", "Östra filialen", "2012-01-02"),
];

const AUTHORS: &[(i64, &str, Option<i32>)] = &[
    (1, "Ursula K. Le Guin", Some(1929)),
    (2, "Terry Pratchett", Some(1948)),
    (3, "Neil Gaiman", Some(1960)),
    (4, "Zoë Wanamaker", None),
    (5, "100% Pure_Author", Some(1975)),
    (6, "Unpublished Ann", None),
];

// (id, isbn, title, published_on)
const BOOKS: &[(i64, &str, &str, Option<&str>)] = &[
    (
        1,
        "9780441478125",
        "The Left Hand of Darkness",
        Some("1969-03-01"),
    ),
    (2, "9780575081574", "Good Omens", Some("1990-05-10")),
    (
        3,
        "9780062059994",
        "The Ocean at the End of the Lane",
        Some("2013-06-18"),
    ),
    (4, "9780061020643", "Mort", Some("1987-11-12")),
    (5, "9780380789030", "Neverwhere", None),
    (
        6,
        "9781000000006",
        "100% Off: a Sale_Story",
        Some("2020-01-01"),
    ),
    (7, "9781000000007", "Éclair & Crème", Some("2019-04-04")),
    (8, "9781000000008", "Out of Print", Some("1955-12-31")),
];

// (book, author, position)
const AUTHORSHIPS: &[(i64, i64, i32)] = &[
    (1, 1, 1),
    (2, 2, 1),
    (2, 3, 2),
    (3, 3, 1),
    (4, 2, 1),
    (5, 3, 1),
    (6, 5, 1),
    (7, 4, 1),
];

// (id, card, name, email, joined_on, balance cents)
type MemberRow = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    i64,
);
const MEMBERS: &[MemberRow] = &[
    (
        1,
        "C-001",
        "Alice Ångström",
        Some("alice@example.org"),
        "2020-01-10",
        0,
    ),
    (2, "C-002", "Bob", None, "2021-06-01", 150),
    (
        3,
        "C-003",
        "carol",
        Some("carol@example.org"),
        "2022-02-14",
        0,
    ),
    (
        4,
        "C-004",
        "Dmitri",
        Some("dmitri@example.org"),
        "2023-11-30",
        1275,
    ),
    (
        5,
        "C-005",
        "Élodie",
        Some("elodie@example.org"),
        "2024-07-07",
        0,
    ),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, code, name, on) in BRANCHES {
        sqlx::query("INSERT INTO branches (id, code, name, opened_on) VALUES (?,?,?,?)")
            .bind(id)
            .bind(code)
            .bind(name)
            .bind(on)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, born) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name, born_year) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(born)
            .execute(&mut *tx)
            .await?;
    }
    // copies: book b has (b % 3) + 1 copies, spread over branches; ids sequential
    let mut copies: Vec<(i64, i64, i64)> = vec![];
    let mut cid = 0;
    for (b, ..) in BOOKS {
        for k in 0..(b % 3 + 1) {
            cid += 1;
            copies.push((cid, *b, (b + k) % 3 + 1));
        }
    }
    for (b, isbn, title, pubd) in BOOKS {
        let n = copies.iter().filter(|x| x.1 == *b).count() as i32;
        sqlx::query("INSERT INTO books (id, isbn, title, published_on, copies_count, loans_count, lock_version) VALUES (?,?,?,?,?,0,0)")
            .bind(b).bind(isbn).bind(title).bind(pubd).bind(n).execute(&mut *tx).await?;
    }
    for (b, a, p) in AUTHORSHIPS {
        sqlx::query("INSERT INTO authorships (book_id, author_id, position) VALUES (?,?,?)")
            .bind(b)
            .bind(a)
            .bind(p)
            .execute(&mut *tx)
            .await?;
    }
    // loans on copies: (copy id, member, loaned_on-days-ago, due offset, returned)
    let on_loan = [
        (1, 1, "2026-02-01", "2026-02-15", None::<&str>),
        (3, 1, "2026-02-20", "2026-03-06", None),
        (
            4,
            2,
            "2026-01-05",
            "2026-01-19",
            Some("2026-01-25 10:00:00.000000"),
        ),
        (6, 3, "2026-02-10", "2026-02-24", None),
        (7, 4, "2026-02-27", "2026-03-13", None),
    ];
    for (id, book, branch) in &copies {
        let loaned = on_loan.iter().any(|l| l.0 == *id && l.4.is_none());
        sqlx::query("INSERT INTO copies (id, book_id, branch_id, barcode, status, acquired_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(book).bind(branch).bind(format!("BC{:05}", id))
            .bind(if loaned { "loaned" } else { "shelf" }).bind(NOW).execute(&mut *tx).await?;
    }
    for (id, card, name, email, joined, cents) in MEMBERS {
        sqlx::query("INSERT INTO members (id, card_no, name, email, joined_on, balance, active, lock_version) VALUES (?,?,?,?,?,?,1,0)")
            .bind(id).bind(card).bind(name).bind(email).bind(joined)
            .bind(format!("{}.{:02}", cents / 100, cents % 100)).execute(&mut *tx).await?;
    }
    for (i, (copy, member, loaned, due, ret)) in on_loan.iter().enumerate() {
        sqlx::query("INSERT INTO loans (id, copy_id, member_id, loaned_at, due_on, returned_at, fine) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(copy).bind(member)
            .bind(format!("{loaned} 09:00:00.000000")).bind(due).bind(ret)
            .bind(if ret.is_some() { "1.50" } else { "0.00" }).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE books SET loans_count = (SELECT COUNT(*) FROM loans l JOIN copies c ON c.id=l.copy_id WHERE c.book_id=books.id)").execute(&mut *tx).await?;
    for (i, (b, m)) in [(1, 3), (1, 4), (2, 5)].iter().enumerate() {
        sqlx::query("INSERT INTO holds (id, book_id, member_id, placed_at) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(b)
            .bind(m)
            .bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
