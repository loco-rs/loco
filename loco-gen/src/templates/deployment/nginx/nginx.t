to: "nginx/default.conf"
skip_exists: true
message: "Nginx generated successfully."
---
# Any other host name stops here, so it never reaches the app under yours.
# Remove this block if your nginx already has a default server on port 80.
server {
  listen 80 default_server;
  server_name _;
  return 444;
}

server {
  listen 80;
  server_name ~^(?<subdomain>\w*)\.{{domain}}$;

  location / {
      if ($http_x_subdomain = "") {
          set $http_x_subdomain $subdomain;
      }
      proxy_set_header X-Subdomain $http_x_subdomain;
      # The app answers for its own host name, not for the address proxied to.
      # To have it see the subdomain's name instead ($http_host), list
      # `.{{domain}}` in `server.hosts`.
      proxy_set_header Host {{domain}};
      proxy_pass http://127.0.0.1:{{port}}/;
  }
}

server {
  listen 80;
  server_name {{domain}};

  location / {
      # The browser's own Host, which form posts are checked against.
      proxy_set_header Host $http_host;
      proxy_pass http://127.0.0.1:{{port}}/;
  }
}
