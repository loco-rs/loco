# Decisions, ports that check all that Rails checks

| # | Decision | Reason |
|---|---|---|
| D4000 | the row for a join that sets no association is `compile-fail`: a joined row has no accessor for it | [D4000](../decisions/D4000.md) |
| D4001 | six rows whose probe holds only part of what Rails checks are known gaps: `port`, and the test stops at `known_gap` | [D4001](../decisions/D4001.md) |
| D4900 | a column read with another type is a port | [D4900](../decisions/D4900.md) |
| D4901 | a task dropped in its `BEGIN` is the killed thread | [D4901](../decisions/D4901.md) |
| D4902 | the time of `authenticate_by` is compared as Rails compares it | [D4902](../decisions/D4902.md) |
| D4903 | `use_transactional_tests` is `na(R14)` | [D4903](../decisions/D4903.md) |
| D4904 | `Model.new` with a default scope is read from the unsaved record | [D4904](../decisions/D4904.md) |
| D4940 | small differences from Rails, and what stays a gap | [D4940](../decisions/D4940.md) |
| D4941 | the two scope name rows are compile-fail again | [D4941](../decisions/D4941.md) |
| D4942 | callbacks that get the database: `validate_in`, `before_add_in` and the like | [D4942](../decisions/D4942.md) |
| D4943 | a bound value keeps its Rust type in raw SQL; the error says how to cast it | [D4943](../decisions/D4943.md) |
