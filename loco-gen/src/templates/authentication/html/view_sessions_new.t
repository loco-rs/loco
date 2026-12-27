to: "assets/views/sessions/new.html"
skip_exists: true
---
{% raw %}<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Sign in</title>
</head>
<body>
  <h1>Sign in</h1>
  {% for kind, message in flash() %}<p class="{{ kind }}">{{ message }}</p>{% endfor %}
  <form action="/session" method="post">
    {% if return_to %}<input type="hidden" name="return_to" value="{{ return_to }}">{% endif %}
    <p><label>Email <input type="email" name="email" autocomplete="username" required autofocus></label></p>
    <p><label>Password <input type="password" name="password" autocomplete="current-password" required maxlength="1024"></label></p>
    <p><button type="submit">Sign in</button></p>
  </form>
  <p><a href="/passwords/new">Forgot password?</a></p>
</body>
</html>
{% endraw %}
