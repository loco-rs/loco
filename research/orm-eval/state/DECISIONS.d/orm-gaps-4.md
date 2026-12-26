# Decisions, group orm-gaps-4

| # | Decision | Reason |
|---|---|---|
| D4650 | orm-gaps-4 | The `Db` holds the names of the ledger and metadata tables: given in `ConnectOptions`, or recorded when a migrator uses them. `truncate_all` refuses a database that has such a table under an unknown name | decisions/D4650.md |
