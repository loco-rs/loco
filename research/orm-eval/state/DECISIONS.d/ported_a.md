# Decisions, ports that check all that Rails checks

| # | Decision | Reason |
|---|---|---|
| D4900 | a column read with another type is a port | [D4900](../decisions/D4900.md) |
| D4901 | a task dropped in its `BEGIN` is the killed thread | [D4901](../decisions/D4901.md) |
| D4902 | the time of `authenticate_by` is compared as Rails compares it | [D4902](../decisions/D4902.md) |
| D4903 | `use_transactional_tests` is `na(R14)` | [D4903](../decisions/D4903.md) |
| D4904 | `Model.new` with a default scope is read from the unsaved record | [D4904](../decisions/D4904.md) |
