# Corpus app: validations (XF, D1850)

Cov: Rails validations on both dialects: presence, length, format, inclusion, exclusion, numericality (`greater_than`, `less_than`, `allow_nil`), uniqueness (plain, `scope`, `case_sensitive: false`, `conditions`, on a nil value), a custom validator, contexts (`on: :create`, `on: :update`, a custom `:import`), required `belongs_to`, `has_many` presence, `errors.details`, `full_messages`, and `valid?` without saving. Every attempt prints `{"ok":bool,"details":[[attribute,type],..],"full":[..]}` in the order the errors were added. Only typed values are written (`only_integer` on a string is a typed setter in Loco and cannot be tried).

| id | what |
|---|---|
| VL01 | a valid user; `valid?` then create |
| VL02 | presence of email and handle |
| VL03 | length: handle too short and too long; bio over the maximum Cov: S.str.limit |
| VL04 | format of email |
| VL05 | uniqueness of email; saving the record itself |
| VL06 | uniqueness with a scope |
| VL07 | `case_sensitive: false` on nick; case-sensitive email Cov: S.str.case |
| VL08 | uniqueness on a nil value Cov: S.null.heavy |
| VL09 | uniqueness with `conditions` |
| VL10 | numericality `greater_than`, `less_than`, `allow_nil` |
| VL11 | inclusion and exclusion |
| VL12 | a custom validator |
| VL13 | contexts: create, update, custom `:import` |
| VL14 | `belongs_to` required; `has_many` presence |
| VL15 | several failures at once; `valid?` without saving leaves no row Cov: E.violation.unique |
| VL16 | tallies |
