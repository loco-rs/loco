| D4600 | A count is of records under any eager load that can repeat them, in one statement | decisions/D4600.md |
| D4601 | `count` reads the one selected column, `size` counts rows | decisions/D4601.md |
| D4602 | A `select(..)` under the `eager_load` of a `has_many` returns one row per record | decisions/D4602.md |
| D4603 | `n_plus_one_only` goes on through a single row, and every read of a collection is strict (reverses part of D2807) | decisions/D4603.md |
| D4604 | A model's `strict_loading_by_default` wins over the process-wide default | decisions/D4604.md |
| D4605 | Strict loading is off for a fixture's record | decisions/D4605.md |
| D4606 | A schema cache dump of another schema version is ignored | decisions/D4606.md |
| D4607 | `InfinitableZoned` holds PostgreSQL's infinities, a type without one refuses them | decisions/D4607.md |
| D4608 | A blank annotation or optimizer hint writes nothing | decisions/D4608.md |
