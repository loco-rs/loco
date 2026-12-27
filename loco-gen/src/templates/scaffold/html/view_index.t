to: assets/views/{{ snake_plural }}/index.html
skip_exists: true
message: "Pages for `{{ pascal_singular }}` were added to `assets/views/{{ snake_plural }}/`."
---
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{{ human_plural_title }}</title>
</head>
<body>
  <h1>{{ human_plural_title }}</h1>
  {% raw %}{% for kind, message in flash() %}<p class="{{ kind }}">{{ message }}</p>{% endfor %}{% endraw %}
  <p><a href="/{{ snake_plural }}/new">New {{ human_singular }}</a></p>
  <table>
    <thead>
      <tr>
{%- for f in fields %}
        <th>{{ f.label }}</th>
{%- endfor %}
        <th></th>
      </tr>
    </thead>
    <tbody>
      {% raw %}{% for item in page.results %}{% endraw %}
      <tr>
{%- for f in fields %}
{%- if f.field_name == title_field_name %}
        <td><a href="/{{ snake_plural }}/{% raw %}{{ item.id }}{% endraw %}">{%- if f.input_kind == "checkbox" %}{% raw %}{% if item.{% endraw %}{{ f.field_name }}{% raw %} %}Yes{% else %}No{% endif %}{% endraw %}{%- else %}{% raw %}{{ item.{% endraw %}{{ f.field_name }}{% raw %} }}{% endraw %}{%- endif %}</a></td>
{%- else %}
        <td>{%- if f.input_kind == "checkbox" %}{% raw %}{% if item.{% endraw %}{{ f.field_name }}{% raw %} %}Yes{% else %}No{% endif %}{% endraw %}{%- else %}{% raw %}{{ item.{% endraw %}{{ f.field_name }}{% raw %} }}{% endraw %}{%- endif %}</td>
{%- endif %}
{%- endfor %}
        <td><a href="/{{ snake_plural }}/{% raw %}{{ item.id }}{% endraw %}/edit">Edit</a></td>
      </tr>
      {% raw %}{% endfor %}{% endraw %}
    </tbody>
  </table>
  {% raw %}{% if page.pagination.total_pages > 1 %}
  <p>
    {% if page.pagination.page > 1 %}<a href="?page={{ page.pagination.page - 1 }}&amp;page_size={{ page.pagination.page_size }}">Previous</a>{% endif %}
    Page {{ page.pagination.page }} of {{ page.pagination.total_pages }}
    {% if page.pagination.page < page.pagination.total_pages %}<a href="?page={{ page.pagination.page + 1 }}&amp;page_size={{ page.pagination.page_size }}">Next</a>{% endif %}
  </p>
  {% endif %}{% endraw %}
</body>
</html>
