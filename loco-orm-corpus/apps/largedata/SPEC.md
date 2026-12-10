# largedata — big text and blobs, NUL bytes, unicode (D1908)

One `docs` table (`title` varchar(255), `body` text, `data` blob/bytea). Fixed NOW 2026-03-01 12:00Z.
Digests as CONVENTIONS section 3 (`{"chars", "sha256"}` for text, `{"bytes", "sha256"}` for blobs).

| step | covers |
|---|---|
| D01 | text of 0, 1, 255, 65,535, 65,536 and 1,000,000 characters (1- to 4-byte characters) round trip |
| D02 | every byte value, runs of NULs, a NUL inside, an empty blob, a 1 MB blob, a NULL blob; `where data = ..` |
| D03 | a 200,000-character string in `where =`, `LIKE '%needle'` and `LIKE 'prefix%'`, SQL `length` |
| D04 | unicode in `=`, `LIKE '%needle%'` and `length`: 4-byte emoji, combining marks, precomposed vs decomposed é, CJK, a zero-width space, a flag |
| D05 | ordering of mixed-script titles: the default collation and `lower(title)` |
| D06 | `like` on patterns differing only in ASCII case |
| D07 | the case-insensitive match (Rails `matches`): `ilike` |

## Proposed EXPECTED_DIFF (SQLite, D06 only)

Loco's `like` is case-sensitive on both dialects (D49). Rails' hand-written `LIKE` is case-insensitive on SQLite
(ASCII only) and case-sensitive on PostgreSQL, so `D06` differs on SQLite and matches on PostgreSQL. The
case-insensitive form, `ilike` against Arel's `matches`, matches on both dialects (D07). Ordering is the
adapter's collation on both sides, so D05 matches.
