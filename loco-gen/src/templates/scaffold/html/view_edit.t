to: assets/views/{{ snake_plural }}/edit.html
skip_exists: true
---
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Edit {{ human_singular }}</title>
</head>
<body>
  <h1>Edit {{ human_singular }}</h1>
  {% raw %}{% include {% endraw %}"{{ snake_plural }}/_form.html"{% raw %} %}{% endraw %}
  <p>
    <a href="/{{ snake_plural }}/{% raw %}{{ item.id }}{% endraw %}">Show</a>
    <a href="/{{ snake_plural }}">Back to {{ human_plural }}</a>
  </p>
</body>
</html>
