to: assets/views/{{ snake_plural }}/show.html
skip_exists: true
---
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{{ human_singular_title }}</title>
</head>
<body>
  <h1>{{ human_singular_title }}</h1>
  {% raw %}{% for kind, message in flash() %}<p class="{{ kind }}">{{ message }}</p>{% endfor %}{% endraw %}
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
  <p>
    <a href="/{{ snake_plural }}/{% raw %}{{ item.id }}{% endraw %}/edit">Edit</a>
    <a href="/{{ snake_plural }}">Back to {{ human_plural }}</a>
  </p>
  <form action="/{{ snake_plural }}/{% raw %}{{ item.id }}{% endraw %}" method="post">
    <input type="hidden" name="_method" value="delete">
    <button type="submit">Delete</button>
  </form>
</body>
</html>
