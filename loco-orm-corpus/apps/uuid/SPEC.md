# uuid — uuid primary keys, foreign keys and bulk writes (queue 40, D1877)

Fixed NOW 2026-03-01 12:00Z; no DB clock. Tables: `accounts` (uuid pk, `name` varchar(64), `created_at`,
`updated_at`), `posts` (uuid pk, `account_id` uuid fk -> accounts, `title` varchar(64), `created_at`,
`updated_at`). PostgreSQL only: `accounts.id` default `gen_random_uuid()`. Seed ids are fixed
(`00000000-0000-4000-8000-0000000000NN` accounts, `...-0000000001NN` posts); created_at of accounts is
2026-02-01 + NN days, so `created_at` order is the reverse of id order for accounts 1..4.

| step | covers |
|---|---|
| U01 | PG: insert without an id -> database default, lowercase 8-4-4-4-12, version 4, distinct (SQLite: skipped, Rails has no default) Cov: S.key.uuid |
| U02 | `first`/`last` with a uuid pk: key order, and `implicit_order_column = created_at` (Rails `first` orders by that column, then the key) Cov: S.key.uuid, S.sort.ties |
| U03 | uuid foreign keys: has_many / belongs_to reads, eager load, counts per account Cov: S.key.uuid, S.rel.fanout |
| U04 | `find` with a missing uuid -> `not_found`; `find_by` -> null Cov: S.key.uuid |
| U05 | `insert_all` with uuid ids: inserted count, skip-duplicates (`ON CONFLICT DO NOTHING`), order by id Cov: S.key.uuid, S.bulk.dup_in_batch |
| U06 | uuid in `where id IN`, `order(id)`, `group(account_id).count` Cov: S.key.uuid, S.in.single |
| U07 | update and delete by uuid key; duplicate pk -> `unique_violation`; unknown fk -> `foreign_key_violation` Cov: S.key.uuid, E.violation.unique, E.violation.fk |

A malformed uuid string cannot reach `find` in the typed API (`find` takes a `Uuid`); U04 parses the string first and prints
`not_found` for the parse failure, as Rails does (type cast to nil, `RecordNotFound`; verified on both adapters).
