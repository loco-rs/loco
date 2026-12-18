# Corpus app: trial_xj

Cov: projects with their counter cache, open and live counts. Order: total by code; issues with assignee and labels preloaded (no N+1). Order: total by id; search: case-insensitive match in title or description. Order: total by id; pagination of the open issues. Order: total by id, and 9 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| T01 | projects with their counter cache, open and live counts. Order: total by code |
| T02 | issues with assignee and labels preloaded (no N+1). Order: total by id |
| T03 | search: case-insensitive match in title or description. Order: total by id |
| T04 | pagination of the open issues. Order: total by id |
| T05 | state machine on issue 3. Order: the call sequence |
| T06 | soft delete: scope, restore, counter cache, bulk. Order: the call sequence |
| T07 | comments and the counter cache. Order: total by issue id |
| T08 | labels (habtm): push, delete, replace, set_ids, clear, and counts through the join |
| T09 | assignees. Order: total by id / user id |
| T10 | constraint and validation errors, as labels |
| T11 | counter maintenance: move an issue between projects, reset, and a rolled-back transaction |
| T12 | columns changed by the second migration: rename, wider title, new default, new column |
| T13 | bulk updates: with and without the updated_at stamp. Order: total by id |
