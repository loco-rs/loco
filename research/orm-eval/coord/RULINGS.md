# Standing rulings for every unit (read first, keep to it)

These sum up the coordinator's rulings so far. Where older briefs disagree, this page wins.

## What a row may become
- **Port** when Loco can observe what the Rails test checks: a value, an SQL text, an error, a count, an id being equal or different. "Rails internals", "Ruby-only" or "no model yet" is not a reason by itself: build the model or feature and port it (D205).
- **Compile-fail** (probe + recorded .stderr) only when Rust's types reject the input itself: a runtime setter Loco doesn't have, shared mutable objects, mutation through `&`. A probe without its .stderr is not done.
- **na** only with a written reason that names the Rust-forced difference or the missing database (MySQL/Trilogy), or Ruby-only machinery with nothing observable (fork, Fiber, Marshal, ObjectSpace, autoloading, stubs of Rails internals, object_id identity).
- **Rails wins** on behaviour and on error types and messages, unless Rust forces otherwise. Loco-only conveniences that Rails refuses (for example delete_all through a CTE) become Rails' refusal.
- No trace? Ask XK (the recorder) to record it, including isolated tests (ORACLE_NO_ISOLATION=1 / ORACLE_ISOLATION_CARRY=1). Never set a row aside for a missing trace.
- Every check observes a real value: nothing "asserted by construction", no comparing Loco's output with itself, no skip helpers, no trivially passing rows (check you are on the id Rails actually runs, e.g. the `_2` variant).

## Before you take a row
- Look at its status in the latest base first. If another unit holds the file, leave it. List the files you take in your report.
- Owners right now: XC relations_test 1894-1981 and query ordering/eager; XF merging/mutation; XP arel R03 + relations_test outside 1894-1981; XE arel other reasons; XI has_one/has_many_through + inverse; XA other association files; XJ connection handling/multidb/sharding; XN multidb-typed + database tools; XD connection_pool; XH postgresql schema/adapter/enum/uuid/serial + schema cache; XL adapters/sqlite3 + postgresql explain; XG query_cache, attributes R11; XB persistence/misc/transactions/validations/callbacks non-R09 na; XK recorder + query_logs + long tail; XQ Ruby-only rows + deprecated associations.

## Before you push
1. `cargo fmt --all` last, every time.
2. Gates: `python3 scripts/orm/manifest.py lint`, `python3 scripts/orm/layers.py`, `bash scripts/orm/banned.sh`, `python3 scripts/orm/oracle_lint.py`, `python3 scripts/orm/ui_probe_lint.py`.
3. Layering: sqlx only in loco-orm/src/driver/, sea-query only in render/. A lower layer never imports a higher one (exec must not use database_url, for example). Fix the code, never layers.py.
4. Your new rows pass on SQLite and PostgreSQL and fail under ORACLE_PERTURB=1.
5. Protected files (oracle traces, mappings.toml, reasons.toml, scripts/orm/*, state/api-index.txt) change only in their own commit with a decision file. Ask the coordinator first.

## How to work cheaply
- Build and test only the targets you touched (`cargo test -p loco-orm-conformance --test <target> <filter>`). Never run the full workspace; the coordinator runs the full verify.
- Builds: CARGO_BUILD_JOBS=2. Wait on a long build with ONE background command that ends when the build ends (`run_in_background: true`), not a streaming monitor, and do other work meanwhile.
- Read only what you need: grep, then read the lines.

## Talking to the coordinator
- Just push. The coordinator merges every unit branch once an hour without being asked.
- Send a message only to ask for a ruling, or to report a blocker. Keep it to five lines.
- Keep working until your list is empty; then say so in one line.
- Handover: when told to, write research/orm-eval/coord/handover/<unit>.md (one page: branch tip, what is in progress, rows left with their files, open questions), commit, push, reply `HANDOVER <unit> <sha>`, and stop.
