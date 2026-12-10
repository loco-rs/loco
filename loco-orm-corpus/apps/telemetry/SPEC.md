# telemetry (KPI 16, D1036)

IoT telemetry: devices, bulk `insert_many` of readings, upserts on the latest state, time-bucket
aggregates, retention deletes, JSON payloads. Written from the guide alone. Conventions: `apps/CONVENTIONS.md`.

Tables: `devices`, `readings` (unique `(device_id, metric, recorded_at)`, JSON `payload`), `device_states`
(one row per device). Seed: 5 devices, 432 readings (devices 1 to 3, every 10 minutes back from NOW).

| Step | What |
|---|---|
| T01 | `insert_many` 500 rows, then count/sum/min/max |
| T02 | `insert_many` with a payload on some rows and none on others |
| T03 | `upsert` latest state: `set(count, count + excluded(count))`, last value, `greatest` of last seen |
| T04 | `upsert_many` by serial, `update_all_columns`, a repeated serial in the list |
| T05 | hourly `date_trunc` buckets with count/min/max/sum |
| T06 | daily `date()` buckets, `having count > 70` |
| T07 | `json_text(payload, "unit")` filter and group |
| T08 | retention `delete_all` by cutoff |
| T09 | device `delete`, cascade to readings and state |
| T10 | `insert_many` of 6000 rows (past the bind limit) |
| T11 | `insert_many` with one duplicate key: error label, nothing written |
| T12 | `upsert(..).ignore().returning(db)` on a conflicting and a fresh key |
| T13 | `lag` window deltas |
| T14 | `left_join(Device::readings)` count per device |
