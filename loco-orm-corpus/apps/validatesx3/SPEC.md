# validatesx3 (D2805)

Validators across nil and blank, a validator with options, contexts, strict failures and `validates_associated`, on `teams` and `members` (name, nick, email, age, role, bio). Each attempt prints `{ok, details, full}` in the order the errors were added.

| step | covers |
|---|---|
| V01 | `allow_nil`: nil passes, `""` and `" "` are checked (length, inclusion, numericality) Cov: S.null.heavy, S.str.empty_ws |
| V02 | `allow_blank`: nil, `""`, `" "` pass (length, format) Cov: S.null.heavy, S.str.empty_ws |
| V03 | `validates_with`: a validator with options, after the attribute rules |
| V04 | `valid?(:ctx)`, `:other`, with and without a context |
| V05 | `errors.add` with a symbol, an option, text, base; `added?`, `of_kind?`, `messages` |
| V06 | `strict: true`: the raise, its message, a save and `create!` |
| V07 | `validates_associated`: a bad child, a good one, both bad, a stored owner |
| V08 | `errors.delete`, revalidating, `merge!`, `clear` |
| V09 | a second `valid?` recomputes; an update that fails leaves the row |
| V10 | uniqueness with `allow_blank` Cov: S.null.heavy, S.str.empty_ws |
| V11 | `allow_blank` with a condition and a message; `allow_nil` with `unless` |

Intentional differences: Rails' `strict: ArgumentError` and a `message:` proc have no typed counterpart (not stepped); the order of validators is the field order, then `validate = f`, then relations: the Ruby classes declare them so;
an array of contexts is one context per call.
