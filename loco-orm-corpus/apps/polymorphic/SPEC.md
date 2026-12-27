# polymorphic: polymorphic associations and delegated types (queue 34, D1873)

Comments on articles, videos and photos (`subject`, stored type names `Article`, `Video`, `Pic`: Rails `polymorphic_name`
override on Photo), badges with a custom `foreign_type` (`holder_kind`), and delegated-type entries (messages, notices).
Not in `inheritance` apps (XJ's trial_xj is an issue tracker; museum has one polymorphic note).

| step | covers |
|---|---|
| P01 | stored type values: default, `polymorphic_name` override, custom `foreign_type` |
| P02 | `includes(:subject)` across three types: records and one SELECT per type Cov: S.rel.poly_unknown |
| P03 | `where(subject: record)` and `where(subject: [a, b])` across types Cov: S.rel.poly_unknown |
| P04 | `has_many as:` read, inverse set without a query |
| P05 | `has_one as:` with `dependent: :destroy`, `has_many as:` dependent |
| P06 | `joins(:subject)` is refused (`EagerLoadPolymorphicError`; no typed form, compile error) |
| P07 | `delegated_type` queries: scopes, predicates, class, id |
| P08 | counts per type |
| P09 | `inverse_of`: the owner is set on the loaded children without a query |
| P10 | create a comment through the typed key, reload it, and round-trip the key through JSON (last step: it adds a row) |
