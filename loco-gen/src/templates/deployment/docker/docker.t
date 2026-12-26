to: "Dockerfile"
skip_exists: true
message: "Dockerfile generated successfully."
---
FROM rust:1.95.0-slim-trixie AS builder

WORKDIR /usr/src/

COPY . .

{% if is_client_side_rendering -%}
RUN apt-get update && apt-get install -y curl ca-certificates

# Install Node.js using the latest available version from NodeSource.
# In production, replace "setup_current.x" with a specific version
# to avoid unexpected breaking changes in future releases.
RUN curl -fsSL https://deb.nodesource.com/setup_current.x | bash - && \
    apt-get install -y nodejs
RUN cd frontend && npm install && npm run build
{% endif -%}

{% if has_console -%}
# `console` is for `console`, `eval` and `runner` on the server.
{% endif -%}
# The linker flag saves 1 MB of memory. It needs glibc 2.36, which this Debian has.
RUN cargo rustc --release --bin {{pkg_name}}-cli{% if has_console %} --features console{% endif %} -- -C link-arg=-Wl,-z,pack-relative-relocs

FROM debian:trixie-slim

WORKDIR /usr/app

{% for path in copy_paths -%}
COPY --from=builder /usr/src/{{path}} {{path}}
{% endfor -%}
COPY --from=builder /usr/src/config config
COPY --from=builder /usr/src/target/release/{{pkg_name}}-cli {{pkg_name}}-cli

ENTRYPOINT ["/usr/app/{{pkg_name}}-cli"]
# Without arguments, the whole app; `docker run <image> db status` runs that command.
CMD ["start", "--all"]
