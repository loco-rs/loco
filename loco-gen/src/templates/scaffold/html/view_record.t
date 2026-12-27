to: assets/views/{{ snake_plural }}/_{{ record_partial }}.html
skip_exists: true
---
<dl>
{%- for f in fields %}
  <dt>{{ f.label }}</dt>
  <dd>{%- if f.input_kind == "checkbox" %}{% raw %}{% if item.{% endraw %}{{ f.field_name }}{% raw %} %}Yes{% else %}No{% endif %}{% endraw %}{%- else %}{% raw %}{{ item.{% endraw %}{{ f.field_name }}{% raw %} }}{% endraw %}{%- endif %}</dd>
{%- endfor %}
{%- if with_tz %}
  <dt>Created at</dt>
  <dd>{% raw %}{{ item.created_at }}{% endraw %}</dd>
  <dt>Updated at</dt>
  <dd>{% raw %}{{ item.updated_at }}{% endraw %}</dd>
{%- endif %}
</dl>
