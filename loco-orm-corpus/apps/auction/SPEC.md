# auction

KPI 16 maturity round (CW). Tables: `users`, `auctions` (reserve price, `lock_version`, counter
caches `bids_count` and `watchers_count`), `bids` (unique per auction and amount), `watchings`
(HABTM join, composite key). Seed (`gen.rs`): 8 users, 12 auctions; auction `i` ends at
`NOW + (i-6)h`, has a reserve when `i` is even, and `i%4+1` bids. `NOW` = 2026-03-01T12:00:00Z.

## Steps
- A01 open listing (`ends_at > NOW`), A02 due (`ends_at <= NOW`), A03 auto-close sweep: sold when
  the reserve is met (no reserve: any bid), else unsold.
- A04 sequential bids (placed, too low, equal, closed); A05 stale write raises `stale`.
- A06 watchers through the join, add and remove move `watchers_count`; A07 `reset_counters`.
- A08 top bid per auction; A09 per-user counter vs rows; A10 delete a bid moves `bids_count`.
- R01 16 racing bidders with `lock_version` retries; R02 the same under `SELECT .. FOR UPDATE`;
  R03 8 racing watchers (join rows and counter agree). Racer values are outcome-independent.

Checked against `invariants.sql` and the reference expectations above on SQLite and PostgreSQL
(three runs each). `corpus_diff` not run: the ActiveRecord gems are not installed (D1021).
