# lockingx (D2600)

Row-lock clauses and nesting beyond `locks` (D1846): `lock("FOR UPDATE SKIP LOCKED")`, `NOWAIT`, `FOR NO KEY UPDATE`,
`FOR KEY SHARE` text per adapter; SKIP LOCKED and NOWAIT between two connections (PostgreSQL; SQLite has no row
locks); `with_lock` nested inside `with_lock` (the statements it sends); an optimistic lock on a custom column
(`locking_column = :rev`). Table `items`. Rails wins.

| Step | Does | Out |
|---|---|---|
| L01 | the lock clause at the end of the SELECT, per adapter | `{clause: text or null}` per mode |
| L02 | SKIP LOCKED while another connection holds row 1 Cov: C.conc.2, E.race.double_claim | ids (PG), unsupported (SQLite) |
| L03 | NOWAIT while another connection holds row 1 Cov: C.conc.2, E.lock_timeout | error label (PG) |
| L04 | nested `with_lock`: the statements sent Cov: C.tx | head of each statement |
| L05 | `locking_column = :rev`: bump on update, stale second writer, delete Cov: E.race.stale, E.race.lost_update | `{rev, label}` |
