to: "tests/fixtures/{{ table }}.yml"
skip_exists: true
message: "Fixtures for model `{{ name | singular | pascal_case }}` added in `tests/fixtures/{{ table }}.yml`."
---
# Rows every test starts with: https://loco.rs/docs/how-to/model-tests
{%- if fixtures.missing %}
# A row needs a value for: {{ fixtures.missing | join(sep=", ") }}.
#
# one:
{%- for column in fixtures.missing %}
#   {{ column }}:
{%- endfor %}
{%- else %}
{%- for row in fixtures.rows %}
{{ row.label }}:{% if not row.values %} {}{% endif %}
{%- for v in row.values %}
  {{ v.key }}: {{ v.value }}
{%- endfor %}
{%- endfor %}
{%- endif %}
