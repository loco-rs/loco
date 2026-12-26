# Gaps, group ports_d4350

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | `deprecated-association-location`: associations__deprecation__test_report_raises_an_error_in_raise_mode, associations__deprecation__test_report_raises_an_error_in_raise_mode_2, associations__deprecation__test_report_publishes_an_active_support_notification_in_notify_mode, associations__deprecation__test_report_warns_in_warn_mode, associations__deprecation__test_report_warns_in_warn_mode_2 | the report of a deprecated association does not name the application line that used it (Rails ends the message with `(path:line in method)`, and `backtrace` lists the callers) | `#[track_caller]` on the association reads, and `AssociationUse::location` | - |
