# i18nerr2 (D2800)

Message catalogs, second pass (the first is `i18nerr`, D2609). Tables `posts` (`title`, `qty`, `status`, STI `kind`) and `comments`. `Post` validates `title`
(presence, length 3..10), `qty` (greater than 0) and `status` (inclusion in `draft`, `live`); `FeaturedPost < Post`; `Comment` validates `body`. Ruby builds a fresh
`I18n::Backend::Simple` per step (with the library defaults loaded first); Loco builds a `Messages` per step. Each value is `{ok, full, each}`: the full messages and
the `[attribute, message]` pairs.

| Step | Does |
|---|---|
| I01 | library defaults |
| I02 | `errors.messages.blank`, then `activerecord.errors.messages.blank` |
| I03 | `activerecord.errors.models.post.<kind>` |
| I04 | `activerecord.errors.models.post.attributes.<attr>.<kind>` with `%{count}` |
| I05 | which scope wins, removing one at a time (attribute, model, activerecord, `errors.attributes`, errors) |
| I06 | `activerecord.attributes.post.<attr>` in messages and `human_attribute_name` (with `default:`) |
| I07 | `activerecord.models.post` `one`/`other`, `model_name.human(count:)`, STI subtype |
| I08 | `errors.format`, then the model and attribute formats with `i18n_customize_full_message` on and off |
| I09 | `%{attribute}`, `%{model}`, `%{count}`, `%{value}` Cov: S.str.quoting |
| I10 | a rule's own `message:` with interpolation |
| I11 | `lookup_ancestors` for names and messages of an STI subtype |
| I12 | `base` errors, symbol and string Cov: S.null.heavy |
| I13 | a second locale: messages, format, attribute names |
| I14 | fallbacks (`en-US` to `en`, `de-AT` to `de`) |
| I15 | `messages_for`, `full_messages_for`, `added?`, `where`, `details`, `include?`, `attribute_names` |
| I16 | `generate_message` |
| I17 | `validates_associated` and a child's errors under the parent, renamed relation and nested attribute |
| I18 | `RecordInvalid#message` with the `record_invalid` override |

Intentional differences: an STI subtype is registered once with `Messages::inherits` (I07, I11); Rails' `added?(.., count:)` compares the whole options hash, which
carries `value:` for `numericality`, so the step asks only about the rules whose options are `count` alone (I15).
