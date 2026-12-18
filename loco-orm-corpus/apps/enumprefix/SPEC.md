# enumprefix (D2801)

Enum prefixes, suffixes and the options around them, on one table `gadgets` (five seeded rows). Rails side declares them as `enum` calls (`ruby/run.rb`); Loco side as typed `#[db_enum]` columns.

| column | Rails | Loco |
|---|---|---|
| `level`, `lane` | `{low: 0, high: 1}, prefix: true` on both (same labels) | `Gadget::level.eq(Level::High)`, `Gadget::lane.eq(Lane::Low)` |
| `tier` | `suffix: true` | `Gadget::tier.eq(Tier::Paid)` |
| `stage`, `grade` | `prefix: :phase`, `suffix: :medal` | the same typed form |
| `tag` | `{red: "r", blue: "b"}, suffix: true` | `#[stored("r")] #[label("red")]` |
| `sw` | `[:off, :on], default: :off` | `#[column(default, initial = off)]` |
| `opt` | `validate: { allow_nil: true }` | `from_label` is the parse; `None` is the error |
| `vis` | `scopes: false, instance_methods: false` | the same typed form |
| `strictv` | `validate: true, default: :x` | as `opt` |

| step | covers |
|---|---|
| P01 | `prefix: true`: scopes, `not_` scopes, predicates, a chain |
| P02 | `suffix: true` |
| P03 | a named prefix and a named suffix |
| P04 | the bang setters (assign and save) of five columns |
| P05 | two columns with the same labels move independently |
| P06 | a key that is not its stored text: where, mapping, raw text, `update_all` Cov: S.enum.values |
| P07 | the array form: mapping, default, scopes Cov: S.enum.values |
| P08 | `default:` and what an insert stores |
| P09 | `validate: true`: unknown label and integer are attribute errors, nothing is saved Cov: S.enum.values |
| P10 | `validate: { allow_nil: true }` Cov: S.enum.values, S.null.heavy |
| P11 | without `validate`: an unknown label raises; `scopes: false` still allows `where` Cov: S.enum.values |
| P12 | chains across prefixes, groups, plucks, `exists?` |
| P13 | `where` with symbol, string, integer, array, nil, `not` Cov: S.enum.values, S.in.empty, S.null.in_predicate |
| P14 | unsaved state: predicates, `changed`, `_was`, `_change`; reload |
| P15 | building and creating through a prefixed scope |
| P16 | `update!` with label, string and integer; assigning the held value |

Intentional differences: Rails' generated names are the typed forms (`spec:type-guaranteed:no-generated-enum-methods`). An unknown label or integer is not a value: `from_label` / `from_int` answer `None`
(Rails' `a.strictv` reads back the refused text under `validate: true`; no step prints it).
