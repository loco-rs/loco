to: "assets/views/{{module_name}}/{{action}}.text.tera"
skip_exists: true
---
{% raw %}{% extends "layouts/mailer.text.tera" %}
{% block content %}
{% endraw %}{{subject}}
{% raw %}
{{ greeting }},
{% endblock content %}
{% endraw %}
