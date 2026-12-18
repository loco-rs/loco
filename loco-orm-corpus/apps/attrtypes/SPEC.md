# Attrtypes corpus app (D1909)
Table `items(id, price, tags, weight, code)` with custom attribute types. Rails registers its types (`ActiveRecord::Type.register(:cents, CentsType)`, `attribute :price, :cents`); Loco has no registry: the type is a Rust type implementing `AttributeType` and the field is `Attr<T>`. `Type.lookup(:cents)` is the type itself (`Attr::<CentsAttr>::cast`, `CentsAttr::serialize`). Steps T01..T14 follow CONVENTIONS.

| step | covers |
|---|---|
| T01, T02 | `cast` of user input; `serialize` and `deserialize` to and from the column |
| T03, T04 | a row read through the types, whole and plucked; user input written serialized |
| T05 | where values go through the type (`where(price: "12.34")`, a list, a text) Cov: S.dec.precision, S.in.single |
| T06, T07 | an assignment that casts to the stored value is no change; the type's own `changed?` (`AttributeType::changed`, case-blind) |
| T08 | a changed value: Rails mutates in place and `changed_in_place?` detects it; here copy, edit, set, dirty-checked (D1420) |
| T09 | an attribute over a column of another type (`attribute :weight, :integer` over a float): read, write, nil Cov: S.null.heavy, S.float.special |
| T10 | defaults go through the type Cov: S.col.db_default |
| T11, T12 | a virtual attribute (`#[transient]`): default, assignment, names; named in `where` it is a column that is not there |
| T13, T14 | a plucked expression or select alias is typed by the attribute of its name: `typed_as::<CentsAttr, _>(..)`, `as_db(..)` for the stored value, `cast::<String, _>(..)` for a string alias |

Not mirrored: in-place mutation of a loaded value (`tags << "y"`) is not a Rust form (records are values); `changed_in_place?` as a type hook is therefore not needed: an edited copy is compared with `AttributeType::changed` (default `!=`) when it is set.
