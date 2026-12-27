| D5100 | compile_fail_rows | what a compile-fail probe has to show; the lint reads all errors and has a reviewed list (`ui_probe_lint.py`, `ui_probe_absent.toml`) | [D5100](../decisions/D5100.md) |
| D5101 | compile_fail_rows | 51 compile-fail rows whose probe called an invented method are `na` | [D5101](../decisions/D5101.md) |
| D5102 | compile_fail_rows | 33 compile-fail rows are ports | [D5102](../decisions/D5102.md) |
| D6200 | transactions | the state of a record after a rollback is asked of its `Saved` | [D6200](../decisions/D6200.md) |
| D6201 | transactions | a create that fails returns no record; the kept draft is asked | [D6201](../decisions/D6201.md) |
| D6203 | transactions | `with_transaction_isolation_level` for every pool; two compile-fail rows are ports | [D6203](../decisions/D6203.md) |
| D6204 | transactions | a block straight in a test's transaction may name an isolation level | [D6204](../decisions/D6204.md) |
| D6205 | transactions | callbacks on a model without a key are a known gap | [D6205](../decisions/D6205.md) |
| D6206 | transactions | what the rows on transactions compare | [D6206](../decisions/D6206.md) |
