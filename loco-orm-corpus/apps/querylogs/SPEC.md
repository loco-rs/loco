# Corpus app: querylogs (XF, D1871)

Cov: `ActiveRecord::QueryLogs` tags (application, controller, action, job, custom: constant, proc, read from the context, an integer, a nil that is dropped), `prepend_comment`, the legacy and sqlcommenter formats (URL-encoded values), `cache_query_log_tags`, comment escaping, transaction statements, and relation `annotate` / `optimizer_hints` (position of the comment, escaping, repeats). Every step runs the same four statements (find, insert, update, delete of `notes`) or a transaction and prints, per statement, its first keyword, the `/* .. */` comments, and where the comment sits (`prefix`, `suffix`, or `inner` with the text around it).

| id | what |
|---|---|
| QL01 | application tag only |
| QL02 | application, controller, action: written in name order |
| QL03 | `prepend_comment` |
| QL04 | sqlcommenter format and URL encoding |
| QL05 | custom tags: constant, proc, context value, integer, nil |
| QL06 | a job context |
| QL07 | `cache_query_log_tags` against a proc that counts |
| QL08 | comments on transaction statements |
| QL09 | `annotate` on select, update_all, delete_all |
| QL10 | `annotate` escaping and repeats |
| QL11 | `optimizer_hints` |
| QL12 | `annotate` together with query logs |
| QL13 | escaping inside tag values |
| QL14 | no tag has a value: no comment |
| QL15 | final tallies |
