to: assets/views/{{ snake_plural }}/_form.html
skip_exists: true
---
<form action="/{{ snake_plural }}{% raw %}{% if item %}/{{ item.id }}{% endif %}{% endraw %}" method="post">
  {% raw %}{% if item %}<input type="hidden" name="_method" value="patch">{% endif %}{% endraw %}
{%- for f in fields %}
{%- if not f.owner %}
  <div>
    {% raw %}{% set value = old(name="{% endraw %}{{ f.field_name }}{% raw %}", default=item?.{% endraw %}{{ f.field_name }}{% raw %} | default(value={% endraw %}{{ f.form_default }}{% raw %})) %}{% endraw %}
    <label for="{{ f.field_name }}">{{ f.label }}</label>
{%- if f.is_enum %}
    <select id="{{ f.field_name }}" name="{{ f.field_name }}">
{%- if f.nullable %}
      <option value=""></option>
{%- endif %}
{%- for v in f.variants %}
      <option value="{{ v.value }}"{% raw %}{% if value == {% endraw %}"{{ v.value }}"{% raw %} %} selected{% endif %}{% endraw %}>{{ v.label }}</option>
{%- endfor %}
    </select>
{%- elif f.input_kind == "checkbox" and f.nullable %}
    <select id="{{ f.field_name }}" name="{{ f.field_name }}">
      <option value=""></option>
      <option value="true"{% raw %}{% if value == true %} selected{% endif %}{% endraw %}>Yes</option>
      <option value="false"{% raw %}{% if value == false %} selected{% endif %}{% endraw %}>No</option>
    </select>
{%- elif f.input_kind == "checkbox" %}
    <input id="{{ f.field_name }}" name="{{ f.field_name }}" type="checkbox" value="true"{% raw %}{% if value %} checked{% endif %}{% endraw %}>
{%- elif f.input_kind == "textarea" %}
    <textarea id="{{ f.field_name }}" name="{{ f.field_name }}"{% if not f.nullable %} required{% endif %}>
{%- if f.json_text and f.nullable %}{% raw %}{% if value != "" and value is not none %}{{ value | to_json }}{% endif %}{% endraw %}
{%- elif f.json_text %}{% raw %}{{ value | to_json }}{% endraw %}
{%- else %}{% raw %}{{ value }}{% endraw %}
{%- endif %}</textarea>
{%- else %}
    <input id="{{ f.field_name }}" name="{{ f.field_name }}" type="{{ f.html_type }}"{% if f.html_step %} step="{{ f.html_step }}"{% endif %} value="{% if f.html_type == "datetime-local" %}{% raw %}{% if value %}{{ value | truncate(length=19, end="") }}{% endif %}{% endraw %}{% else %}{% raw %}{{ value }}{% endraw %}{% endif %}"{% if not f.nullable %} required{% endif %}>
{%- endif %}
    {% raw %}{% for message in field_errors(name="{% endraw %}{{ f.field_name }}{% raw %}") %}<p role="alert">{{ message }}</p>{% endfor %}{% endraw %}
  </div>
{%- endif %}
{%- endfor %}
  <button type="submit">Save</button>
</form>
