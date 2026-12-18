# Corpus app: persistx

Cov: save: validation on, a failure, `save(validate: false)`; update vs update!; update_attribute: validation skipped, callbacks run, every pending change written; toggle!, and 6 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| Q01 | save: validation on, a failure, `save(validate: false)` Cov: E.violation.not_null |
| Q02 | update vs update! |
| Q03 | update_attribute: validation skipped, callbacks run, every pending change written |
| Q04 | toggle! |
| Q05 | increment!/decrement! without touch: `update_counters`, no callbacks, `updated_at` unchanged Cov: S.null.heavy |
| Q06 | increment!/decrement! with touch |
| Q07 | reload |
| Q08 | save of an unchanged record sends no statement Cov: S.rows.single |
| Q09 | changed and changed back; touch on an unchanged record |
| Q10 | destroyed? / persisted? / previously_new_record? are types here |
