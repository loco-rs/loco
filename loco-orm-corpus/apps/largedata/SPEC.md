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

## Open on SQLite: D06 and D08 (D49), pending queue 79

`D06` is Rails' `arel_table[:title].matches(pattern, nil, true)` (case-sensitive); `D08` is a hand-written
`WHERE title LIKE ?`. Rails 8.1 renders both as a plain `LIKE` on SQLite (`arel/visitors/to_sql.rb:475`; there
is no `GLOB` anywhere in `activerecord/lib`), which SQLite evaluates ASCII-case-insensitively, so Rails answers
`[1, 2]` for `alpha`. Loco opens every SQLite connection with `PRAGMA case_sensitive_like = ON`
(`driver/sqlite.rs:40`, the D49 mechanism), so both its `like` helper and a raw `LIKE` string are
case-sensitive: `[1]`. PostgreSQL has no difference (`LIKE` is case-sensitive on both; D06 and D08 are 0 diffs).
`D07` (`ilike` against `matches`) is 0 diffs on both.

Pending queue 79: D49 is superseded on SQLite (ruling 16:06, D1908): `like` becomes plain `LIKE` and the
`case_sensitive_like` pragma goes, after which D06 and D08 agree. No EXPECTED_DIFF is recorded.
