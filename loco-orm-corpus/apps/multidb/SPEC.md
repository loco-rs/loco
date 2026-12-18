# Corpus app: multidb (XF, D2501)

Cov: `connects_to` with writing and reading roles over shards (default, one), `connected_to(role:, shard:, prevent_writes:)`, `while_preventing_writes`, nesting, `ReadOnlyError`, replica lag as a stale second database, and shard switching. The primary of the default shard is the run's database; the replica and shard databases are made by the run itself (SQLite: files in a temp directory; PostgreSQL: schemas `mdb_*` of the same database), identically on both sides.

| id | what |
|---|---|
| MD01 | roles: the writing database and its lagging replica Cov: C.replica |
| MD02 | a write in the reading role is refused (`ReadOnlyError`) Cov: C.replica, E.read_only_write |
| MD03 | `prevent_writes` / `while_preventing_writes` in the writing role Cov: E.read_only_write |
| MD04 | nesting: reading then writing, prevention switched off inside prevention Cov: E.read_only_write |
| MD05 | shards: default and one, with their replicas Cov: C.replica |
| MD06 | the current role, shard and prevention as seen inside each block Cov: C.replica |
| MD07 | the replica catches up Cov: C.replica |
| MD08 | the table |
