to: assets/views/{{ action.page }}
skip_exists: true
---
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{{ action.title }}</title>
</head>
<body>
  <h1>{{ action.controller }}#{{ action.name }}</h1>
  <p>Find me in assets/views/{{ action.page }}</p>
</body>
</html>
