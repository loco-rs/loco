| # | Decision | Reason |
|---|---|---|
| D3880 | ActiveModel attributes (23 Dec) | error classes of the `am_attributes` tests: `UnknownAttributeError` is `Error::UnknownAttribute`, the error a test's own attribute writer raises is `Error::Configuration` (error classes: `oracle/mappings.d/am_attributes.toml`) | [D3880](decisions/D3880.md) |
| D3881 | ActiveModel attributes (23 Dec) | assigning, undefining or reading an attribute that the struct does not have, or keeps private, does not compile | [D3881](decisions/D3881.md) |
| D3882 | ActiveModel attributes (23 Dec) | `freeze`, `Marshal`, a shallow `dup`, `instance_variable_get` and a mutated options array are Ruby's object protocol (R09) | [D3882](decisions/D3882.md) |
| D3883 | ActiveModel attributes (23 Dec) | attributes declared at run time are `loco_orm::attributes`, callbacks on a plain type are `loco_orm::model_callbacks`, changes in place are `Tracked` | [D3883](decisions/D3883.md) |
