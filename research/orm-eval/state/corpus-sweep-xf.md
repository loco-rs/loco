# Corpus differential sweep XF (D1837)

Base eb4004d06. Command per app: `cargo build -q -p loco-orm-corpus --bin <app>`, then
`corpus_diff.py <app>` (SQLite) and `corpus_diff.py <app> --pg postgres://orm:orm@localhost/orm_test`.
ActiveRecord 8.1.4.1 side via `BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| museum | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsdesk | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsroom | 0/0 (17 steps) | 0/0 (17 steps) | none | none |
| observatory | 0/0 (13 steps) | 0/0 (13 steps) (see note) | none | none |
| payments | 0/0 (12 steps) | 0/0 (12 steps) | none | none |
| payroll | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| recruiting | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| rentals | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| saas | 0/0 (46 steps) | 0/0 (46 steps) | none | none |
| school | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| shapes | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| social | 0/0 (44 steps) | 0/0 (44 steps) | none | none |
| stockroom | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| telemetry | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| ticketing | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| vault | 0/0 (11 steps) | 0/0 (11 steps) | none | none |
| warehouse | 0/0 (20 steps) | 0/0 (20 steps) | none | none |

Note (observatory, pg): the first run aborted in `schema` with `CREATE EXTENSION hstore` failing
(`hstore.so: undefined symbol: DatumGetHeapTupleHeader`). This was a container fault (stale loaded
server vs. package files), not a Loco divergence: `apt-get install --reinstall postgresql-16` plus
`pg_ctlcluster 16 main restart` fixed it, and the rerun gave 13 steps, 0 differences.

Setup notes: bootstrap does not install `psycopg` (needed for `--pg`); `pip install "psycopg[binary]"`.
No masking, RACY or unordered entries were added; no Loco or Ruby code changed. Every diff was 0 on first run, so no
xf_*.rs regression tests were needed.

## New apps (XF, D1837 follow-up)

| app | steps | sqlite diffs | pg diffs | what it covers |
|---|---|---|---|---|
| geodata | 16 | 0 | 0 | text[]/int[] contains/overlaps/any/update, inet/cidr within/holds/masklen, uuid, jsonb `@>`/`->>`, native enum, group/having/pluck/calculate over them; portable regions table with JSON text_at/number_at, distinct, avg. PG-only steps print `n_a: sqlite`. |
| reporting | 16 | 0 | 0 | IN / NOT IN / EXISTS / NOT EXISTS / FROM subqueries, `or`, `!`, `&`, `merge`, `rewhere`, distinct, count distinct, having, find_each / find_in_batches / in_batches (start, finish, desc), pluck and group through joins, pagination. |
| secrets | 15 (SC15 XDIFF) | 0 | 0 | deterministic, random, ignore_case and previous-scheme encrypted attributes queried (eq, in_list, group, pluck, distinct, exists, where.not) and updated (update, update_all); unique violation; serialized Hash with NULL default; store-style JSON column; filter_attributes. |

No Loco divergence was found in any of the three. Script findings while writing them (all on my side, none a masked diff):
- secrets SC04: AR `group(:tier).count` returns a Hash keyed by the decrypted value, so the clear-text legacy row and the encrypted rows ("basic") collide and the later group overwrites the earlier. The Ruby step uses `group.pluck(:tier, count)`, which returns every group.
- secrets SC06: Rails' extended deterministic queries expand only `where` / `exists?` / `find_by` (extended_deterministic_queries.rb:96-106), not `where.not`; the Loco step therefore negates `eq` on the encrypted form only, not the clear-text candidate list.
- secrets SC11: Rails' store keeps a Hash's insertion order in a text column. The Loco model uses `IndexMap` (order kept) instead of `BTreeMap`; `indexmap` added to loco-orm-corpus dependencies.
- corpus_diff.py RACY entry for `secrets` (accounts: token, tier, email, original_email, pin, recovery): random-IV ciphertext (D985) and HKDF vs PBKDF2 key derivation (D1118), the same reason as the existing vault entry. Steps compare decrypted values and lookups.

Update after the XG notice (D1838, HKDF to PBKDF2): `secrets` masks only the random-IV columns permanently; `token`, `tier`
and `email` (deterministic) stay masked in the table dump only until D1838 merges, and step SC15 compares their stored ciphertext
in the open. `corpus_diff.py` has `EXPECTED_DIFF = {("secrets","SC15"): "D1838 ..."}`: the step prints `XDIFF` and does not
fail while it differs, and fails with `XPASS` once it matches. TO FLIP when XG merges: delete the SC15 entry from EXPECTED_DIFF
and `token`, `tier`, `email` from the `secrets` RACY mask. The vault RACY entry (ssn, email masked) has the same cause and can be
flipped the same way.
