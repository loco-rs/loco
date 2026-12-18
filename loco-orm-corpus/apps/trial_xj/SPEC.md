# Corpus app: trial_xj

Cov: projects with their counter cache, open and live counts. Order: total by code; issues with assignee and labels preloaded (no N+1). Order: total by id; search: case-insensitive match in title or description. Order: total by id; pagination of the open issues. Order: total by id, and 9 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| T01 | projects with their counter cache, open and live counts. Order: total by code |
| T02 | issues with assignee and labels preloaded (no N+1). Order: total by id Cov: S.rel.fanout |
| T03 | search: case-insensitive match in title or description. Order: total by id Cov: S.str.case, S.str.like_meta |
| T04 | pagination of the open issues. Order: total by id Cov: S.page.boundaries |
| T05 | state machine on issue 3. Order: the call sequence |
| T06 | soft delete: scope, restore, counter cache, bulk. Order: the call sequence Cov: S.soft.deleted_mix |
| T07 | comments and the counter cache. Order: total by issue id Cov: S.rel.fanout |
| T08 | labels (habtm): push, delete, replace, set_ids, clear, and counts through the join Cov: S.dup.values, S.in.empty |
| T09 | assignees. Order: total by id / user id |
| T10 | constraint and validation errors, as labels Cov: E.violation.unique, E.violation.not_null, E.violation.fk |
| T11 | counter maintenance: move an issue between projects, reset, and a rolled-back transaction Cov: C.tx, C.tx.failed |
| T12 | columns changed by the second migration: rename, wider title, new default, new column Cov: S.schema.drift, S.col.db_default, S.ddl.populated |
| T13 | bulk updates: with and without the updated_at stamp. Order: total by id Cov: S.bulk.sizes |
