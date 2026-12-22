to: "assets/views/passwords_mailer/reset.text.tera"
skip_exists: true
---
{% raw %}You can reset your password on
{{ reset_url }}

This link will expire in 15 minutes.
{% endraw %}
