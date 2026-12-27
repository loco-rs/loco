# Model-edit rebuild harness

Two standalone crates with the same 30 models (columns, relations). `run.sh [RUNS]` builds once,
then times `cargo build -j2` after three edits to `src/item15.rs` (comment, add column, rename),
restoring the file between runs. Dev profile matches generated apps (line-tables-only, deps opt-level 1).
`loco-harness/Cargo.toml` has an absolute `path` to `loco-orm`; adjust paths and target dirs in `run.sh`.

Results (4 cores, 3 runs each, seconds):

| edit | SeaORM 2.0.4 | loco-orm (HEAD 2649ff032) |
|---|---|---|
| comment | 1.31 / 1.35 / 1.39 | 2.87 / 2.82 / 3.03 |
| add column | 1.57 / 1.43 / 1.46 | 2.98 / 3.06 / 3.11 |
| rename | 1.56 / 1.47 / 1.47 | 3.06 / 3.10 / 3.14 |
