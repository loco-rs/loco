# Nondeterminism candidates for round 1

Rows that differed once and matched on a repeat. `round.toml` says a row that fails once in N
repeats is a failure and is never retried to green, so each entry here is a candidate for the
round-1 repeat run, not an accepted flake.

| app | step | dialect | seen | note |
|---|---|---|---|---|
| asyncx2 | B03 | sqlite or pg | `kpi12_apps` with 3 parallel corpus_diff jobs | reads `pending?` on a query running in the background; the answer depends on scheduling under load. The kpi12 gate retries an unexpected difference once and prints every retry as `kpi12_apps: RETRIED ...`. |
