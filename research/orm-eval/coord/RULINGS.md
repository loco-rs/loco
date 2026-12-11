# Standing rulings for every unit (read first, keep to it)

These sum up the coordinator's rulings so far. Where older briefs disagree, this page wins.

## SPRINT MODE (from 11 Dec 09:00, D1970) — this section wins over the rest of the page

### FIX PHASE: split runs (owner's order, 11 Dec 16:40), wins over "test once"
- Each unit runs ONLY the tests for its own files, on its own machine: the conformance test targets and crates that hold its modules, on SQLite and on PostgreSQL (`ORM_PG_URL`). Skip loco_rs and the reverse-order pass. Those run only in the coordinator's final full verify.
- Loop: run your targets once, collect every failure, fix them all in one bulk pass, rerun your targets, repeat until green. Then push.
- Also fix every row listed in `research/orm-eval/coord/sprint/<unit>.txt`, and any rows the coordinator sends from the full run.
- A failure in another unit's file: leave it and tell the coordinator in one line.
- Never two cargo jobs at once on your machine. Use `CARGO_BUILD_JOBS=2` if memory is tight.
- FIX DONE needs every test binary you touched run UNFILTERED on both databases (18:50 amendment: filtered runs missed cross-unit breakage). List the failures that are not yours by file in your reply.
- When green, reply `FIX DONE <unit> <sha>` with your pass count on each database.
The owner's order: implement every remaining test now, in batches, and keep going when a few fail. Fixing comes after.
- **Scope:** every row in your area that is not a passing `port` or a justified `compile-fail`. That includes the `na` rows you or a predecessor kept. Build the missing feature and port the row. Stay `na` only for: a MySQL/Trilogy-only feature, Rust's types forbidding the input (then compile-fail), or Ruby-only machinery listed above (fork, Fiber, Marshal, ObjectSpace, autoloading, stubs of Rails internals, object_id identity).
- **Batches:** about one Rails test file per commit. Push each batch as soon as it builds and the gates pass (fmt, manifest lint, layers, banned, oracle_lint, ui_probe_lint).
- **Failures don't stop you:** give a failing new port a quick look (minutes, not hours). If it still fails, keep status `port`, append its id and a one-line note to `research/orm-eval/coord/sprint/<unit>.txt`, push, and move on. Never hide it behind a skip or `known_gap`. Run your new ports once on SQLite; PostgreSQL and perturb are checked in the fix phase.
- **Don't break the build:** the crate must compile before you push. A compile error is not a "failing test".
- **When your area is empty:** say `SPRINT DONE <unit>` in one line. The coordinator then runs one keep-going verify (`ORM_KEEP_GOING=1`) and hands out the failures as fix lists.
- **Hard means build, never park (owner, 11 Dec 12:10):** a missing feature is never a reason to stop, skip, list or ask. If it is small, build it. If it is big or unclear, spawn one planning subagent on Opus (`Agent`, model `opus`) with the failing Rails test and the relevant loco-orm code, get a concrete plan back, then implement it yourself in the same session and port the rows. Do not message the coordinator for a ruling on a missing feature; only a real conflict with another unit's code or a protected file is worth a message.
- **Never idle, batch builds (owner, 11 Dec 12:40):** never end your turn while your files hold rows that are not MySQL-only or Ruby-only; when they are empty, send `SPRINT DONE <unit>` with the count of rows still na. If you must end a turn while rows remain (waiting on a background build counts), first call `send_later` with `delay_minutes: 2` and the message "continue sprint", so you wake yourself. A conformance build costs about 10 minutes, so write 5-10 ports, then build and run them once.
- **Write all, compile only, test once (owner, 11 Dec 13:00):** stop running tests during the sprint. Build the missing features, write every remaining port in your files, and only compile-check (`cargo test -p <crate> --test <binary> --no-run`, or `cargo check --tests`) before each push. Do not run the test binaries; the coordinator runs one keep-going verify over everything and sends out fix lists. A port that does not compile is not pushed. Work in big batches: write ALL your remaining ports first, then compile once, take every error (hundreds is fine), fix them all in one pass, compile again, repeat until clean, then push. Never compile per port. The fix phase is the same: one verify, every failure at once, fixed in one pass, repeat.
- **Owners in the sprint:** XA has_many/belongs_to/associations_test and the other association files not named here. XI has_one, habtm, eager_load_includes_full_sti_class, has_one/has_many_through, inverse. XC eager/ordering rows plus its listed association rows. XD preload scheduling and the ping-pong rows. XP arel, relations_test, R12/R14 leftovers. XB persistence, misc, transactions, validations, callbacks. XE attributes (except XG's R11). XG R11, query_cache, serialization. XF R15 rows outside XE's and XB's areas. XH postgresql schema/adapter/types (R10). XL adapters/sqlite3, postgresql explain, migrations. XJ connection handling, multidb, sharding. XN fixtures and database tools. XQ R09 rows plus reflection, inheritance, delegated_type, relation_scoping. XK recorder (recordings first, on request), query_logs, and any file nobody holds.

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
