to: "assets/views/{{module_name}}/{{action}}.html.tera"
skip_exists: true
---
{% raw %}{% extends "layouts/mailer.html.tera" %}
{% block content %}
{% endraw %}<h1>{{subject}}</h1>
{% raw %}<p>{{ greeting }},</p>
{% endblock content %}
{% endraw %}
