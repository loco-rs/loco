| D6250 | repair_ports | strict loading on a new record; `strict_loading_mode` alone; `==` of a new and a stored record | [D6250](../decisions/D6250.md) |
| D6251 | repair_ports | `includes` with a reference in place of `eager_load`; three rows keep the alias | [D6251](../decisions/D6251.md) |
| D6252 | repair_ports | an include in an association's scope is read, and named again for its accessor | [D6252](../decisions/D6252.md) |
| D6253 | repair_ports | `reload` of a strict record forgets what was preloaded: known gap | [D6253](../decisions/D6253.md) |
| D6254 | repair_ports | `SCOPE.md` says what passes, from the reports of a full run | [D6254](../decisions/D6254.md) |
| D6255 | repair_ports | who names a table that is joined twice: Rails' names come from the call | [D6255](../decisions/D6255.md) |
| D6256 | repair_ports | what the association ports leave out | [D6256](../decisions/D6256.md) |
| D6257 | repair_ports | a whole call for what Rails does in parts | [D6257](../decisions/D6257.md) |
| D6261 | repair_ports | what the ports of the through and reflection rows leave out | [D6261](../decisions/D6261.md) |
| D6262 | repair_ports | an include in the scope of an association is not joined: known gap | [D6262](../decisions/D6262.md) |
| D6267 | repair_ports | a loaded relation answers what `query::Loaded` can answer | [D6267](../decisions/D6267.md) |
| D6268 | repair_ports | `where.not` is checked twice, by its text and by its other spelling | [D6268](../decisions/D6268.md) |
| D6269 | repair_ports | a value that Rails puts on the record is read beside it | [D6269](../decisions/D6269.md) |
| D6270 | repair_ports | records in place of keys, and conditions with no counterpart | [D6270](../decisions/D6270.md) |
| D6470 | repair_ports | 11 `compile-fail` rows are ports: an untyped value, or a second model, reaches them | [D6470](../decisions/D6470.md) |
| D6480 | repair_ports | tests that did not compile in one spelling and do in another | [D6480](../decisions/D6480.md) |
| D6475 | repair_ports | a value the types refuse, given the way loco-orm takes it; one known gap | [D6475](../decisions/D6475.md) |
| D6485 | repair_ports | a port does not make up what it checks | [D6485](../decisions/D6485.md) |
| D6490 | repair_ports | two rows on automatic scope inversing, a write by string name and a missing table are known gaps; an update's values are quoted by the ORM; corrects D1200, D254 and D2406 for these rows | [D6490](../decisions/D6490.md) |
