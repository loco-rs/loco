# validationsx2 — numericality, length, format and conditional options (XC, D2200)

`items` with one rule set per column: length (min/max, is), numericality (odd, even, other_than, greater_than, bounds),
format with and without, a rule gated by `if:` (`when = f` in Loco), and `presence` on `[create, special]`. Every attempt
prints `{"ok","details","full"}` in the order the errors were added. `validates_associated` is `errors.associated` (va_features, D221);
`only_integer` on a string is a type error here.
