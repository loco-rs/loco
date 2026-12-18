# pool — connection pool behaviour (queue 52, D1887)

Each step builds its own small pool from the run's URL (Loco: `Db::connect_with`; ActiveRecord: an abstract class with
`establish_connection(pool:, checkout_timeout:)`). Table `things` (a seed row) only gives the pool something to read.

| step | covers |
|---|---|
| Q01 | pool of 3: counters before use, with three leases, after release Cov: C.pool |
| Q02 | `with_connection`: busy inside the block, idle after, the value read Cov: C.pool |
| Q03 | pool of 1, checkout timeout 0.25s: the second checkout fails with the timeout class and Rails' message (numbers normalised) Cov: C.pool_size_1, E.pool.exhausted |
| Q04 | six tasks over a pool of 2: all finish, never more than 2 busy, counters afterwards Cov: C.pool, C.conc.8 |
| Q05 | four tasks holding for longer than the checkout timeout over a pool of 2: two succeed, two time out Cov: E.pool.exhausted, C.conc.8 |
| Q06 | `disconnect!` then use again: the pool reconnects |
| Q07 | PG: `pg_terminate_backend` of a leased connection, `verify!`, the statement runs on a new backend Cov: E.conn.drop_mid_tx |

Q01-Q06 run on SQLite and PostgreSQL; Q07 is PostgreSQL only (SQLite: `{"n_a":"sqlite"}`).
