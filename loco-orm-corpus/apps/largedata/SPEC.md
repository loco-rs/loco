# largedata — big text and blobs, NUL bytes, unicode (D1908)

One `docs` table (`title` varchar(255), `body` text, `data` blob/bytea). Fixed NOW 2026-03-01 12:00Z.
Digests as CONVENTIONS section 3 (`{"chars", "sha256"}` for text, `{"bytes", "sha256"}` for blobs).

| step | covers |
|---|---|
| D01 | text of 0, 1, 255, 65,535, 65,536 and 1,000,000 characters (1- to 4-byte characters) round trip Cov: S.str.large_1mb, S.str.empty_ws, S.uni.astral |
| D02 | every byte value, runs of NULs, a NUL inside, an empty blob, a 1 MB blob, a NULL blob; `where data = ..` Cov: S.blob.edge |
| D03 | a 200,000-character string in `where =`, `LIKE '%needle'` and `LIKE 'prefix%'`, SQL `length` Cov: S.str.large_1mb, S.str.like_meta |
| D04 | unicode in `=`, `LIKE '%needle%'` and `length`: 4-byte emoji, combining marks, precomposed vs decomposed é, CJK, a zero-width space, a flag Cov: S.uni.astral, S.uni.normalization |
| D05 | ordering of mixed-script titles: the default collation and `lower(title)` Cov: S.str.case, S.sort.ties |
| D06 | `like` on patterns differing only in ASCII case Cov: S.str.case, S.str.like_meta |
| D07 | the case-insensitive match (Rails `matches`): `ilike` Cov: S.str.case |

## D06 and D08: `like` is the database's own LIKE (queue 79, D49 superseded on SQLite)

`D06` is Rails' `arel_table[:title].matches(pattern, nil, true)`; `D08` is a hand-written `WHERE title LIKE ?`.
Rails 8.1 renders both as a plain `LIKE` on SQLite (`arel/visitors/to_sql.rb:475`; no `GLOB` anywhere in
`activerecord/lib`), which SQLite evaluates ASCII-case-insensitively, so Rails answers `[1, 2]` for `alpha`.
Loco no longer sets `PRAGMA case_sensitive_like`, so `like` and a raw `LIKE` agree with Rails on both
dialects (PostgreSQL's `LIKE` stays case-sensitive). `D07` (`ilike` against `matches`) is 0 diffs on both.
No EXPECTED_DIFF is recorded.
