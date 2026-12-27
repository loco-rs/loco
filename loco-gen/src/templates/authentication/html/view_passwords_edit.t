to: "assets/views/passwords/edit.html"
skip_exists: true
---
{% raw %}<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Update your password</title>
</head>
<body>
  <h1>Update your password</h1>
  {% for kind, message in flash() %}<p class="{{ kind }}">{{ message }}</p>{% endfor %}
  <form action="/passwords/{{ token }}" method="post">
    <input type="hidden" name="_method" value="patch">
    <p><label>New password <input type="password" name="password" autocomplete="new-password" required maxlength="1024"></label></p>
    <p><label>Repeat new password <input type="password" name="password_confirmation" autocomplete="new-password" required maxlength="1024"></label></p>
    <p><button type="submit">Save</button></p>
  </form>
</body>
</html>
{% endraw %}
