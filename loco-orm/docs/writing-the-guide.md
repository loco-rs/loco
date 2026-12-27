# Writing the guide

Every page of `docs/guide` but the index is a doctest (`cargo test -p loco-orm --features guide --doc`).

Pick the page by topic (the table in `index.md`), never `querying.md` by default: reading and expressions go to `querying.md`; association declarations and loading to `associations-loading.md`; creating, updating and deleting to `writes.md`; callbacks and validations to `callbacks-and-validations.md`; STI, keys, enums, numeric and serialized types to `models-and-types.md`; PostgreSQL-only types and operators to `pg-types.md`; connections, pools, schema, dump, tasks and the SQL log to `connections-and-schema.md`; encryption to `encryption.md`; cross-context workloads to `../differential-tests.md`. Number the section with the next free number: one more than the highest number in that table. Append it at the end of the page, as `## N. Title`, and add its row to that table.
