# i18nerr (D2609)

Locale lookups for names and validation messages. Loco's typed `Messages` catalog (D221) against Rails'
I18n backend with the same keys. One table `posts` (`title`, `views`, `kind`); `Post` has `presence` and
`length(min 5)` on `title`, `numericality(greater_than: 0)` on `views`. No rows needed. Rails wins.

| Step | Does | Out |
|---|---|---|
| E01 | `human_attribute_name`, `model_name.human`: defaults, then `activerecord.attributes.post.title` and `activerecord.models.post` | names |
| E02 | message lookup order: attribute, model, record-wide, global, built-in | messages |
| E03 | `full_messages` with attribute name overrides | full messages |
| E04 | `errors.messages.record_invalid` | the exception text |
| E05 | `%{attribute}`, `%{count}` and `%{value}` in a custom message Cov: S.str.quoting | messages |
