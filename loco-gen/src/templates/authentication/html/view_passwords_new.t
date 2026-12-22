to: "assets/views/passwords/new.html"
skip_exists: true
---
{% raw %}<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Forgot your password?</title>
</head>
<body>
  <h1>Forgot your password?</h1>
  {% for kind, message in flash() %}<p class="{{ kind }}">{{ message }}</p>{% endfor %}
  <form action="/passwords" method="post">
    <p><label>Email <input type="email" name="email" autocomplete="username" required autofocus></label></p>
    <p><button type="submit">Email reset instructions</button></p>
  </form>
</body>
</html>
{% endraw %}
