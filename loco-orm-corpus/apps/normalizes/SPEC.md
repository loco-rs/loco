# Corpus app: normalizes (D1890)

Cov: every normalizer runs on create (several attributes, nullable ones included); a changeset normalizes; writing a value that normalizes to the stored one changes nothing; finders compare with the normalized value; `normalize_value_for`, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| N01 | every normalizer runs on create (several attributes, nullable ones included) |
| N02 | a changeset normalizes; writing a value that normalizes to the stored one changes nothing |
| N03 | finders compare with the normalized value |
| N04 | `normalize_value_for` |
| N05 | uniqueness is checked on the normalized value; a row nobody normalized is not matched |
| N06 | bulk writes normalize too (Rails' normalizes decorates the attribute type) |
| N07 | rows read from the database are not normalized |
| N08 | `apply_to_nil: true`: an explicit nil goes through the normalizer, an unset attribute does not |
| N09 | `encrypts :tax_id, deterministic: true` with `normalizes`: the normalized value is encrypted, |
