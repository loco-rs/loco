to: "assets/views/layouts/mailer.html.tera"
skip_exists: true
---
{% raw %}<!DOCTYPE html>
<html>
  <body>
    {% block content %}{% endblock content %}
  </body>
</html>
{% endraw %}
