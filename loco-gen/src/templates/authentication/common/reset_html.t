to: "assets/views/passwords_mailer/reset.html.tera"
skip_exists: true
---
{% raw %}<p>
  You can reset your password on
  <a href="{{ reset_url }}">this password reset page</a>.
</p>
<p>This link will expire in 15 minutes.</p>
{% endraw %}
