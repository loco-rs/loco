# Gaps, group persistence

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| persistence | `sti-blank-discriminator` (reopened; GAPS-PP closed it over a model without the family): persistence__inheritance__test_class_with_blank_sti_name | a row whose `type` is blank (`"  "`) cannot be read through its STI model: every read that meets it is `Error::Decode`. Rails reads it as the base class | blank text decodes as `None` for the base's `Option<Kind>` | §6.1 |
