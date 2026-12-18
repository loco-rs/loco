# Corpus app: concurrency (D1900)

Cov: a second copy loses: update and touch name the model and the attempted action; a stale destroy fails and leaves the row; a fresh one deletes it; the retry loop: a rival writes between the read and the write of the first attempt; what moves `lock_version`. Order: the call sequence, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| C01 | a second copy loses: update and touch name the model and the attempted action Cov: E.race.stale |
| C02 | a stale destroy fails and leaves the row; a fresh one deletes it Cov: E.race.stale |
| C03 | the retry loop: a rival writes between the read and the write of the first attempt Cov: E.race.lost_update, C.tx |
| C04 | what moves `lock_version`. Order: the call sequence Cov: E.race.stale |
| C05 | a record that says which version the row must hold Cov: E.race.stale |
| C06 | two tasks upsert the same keys: one row per key, every increment counted Cov: C.conc.2, E.race.unique |
| C07 | `with_lock` re-reads the row under the lock: the in-memory copy was stale Cov: C.tx, E.race.stale |
| C08 | two tasks add to one balance under `with_lock`: nothing is lost Cov: C.conc.2, E.race.lost_update, C.tx |
| C09 | session advisory locks across two connections: try, blocking, release (PostgreSQL only) Cov: C.conc.2 |
