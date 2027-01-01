# syntax=docker/dockerfile:1
# The production image. Both stages are the same Debian: the binary needs the
# glibc it was linked with, or a later one.
#   docker build -t {{settings.package_name}} .

{% if settings.asset and settings.asset.kind in ["client", "inertia"] -%}
FROM node:22-alpine AS frontend
WORKDIR /app/frontend
COPY frontend/package*.json ./
RUN npm install
COPY frontend ./
RUN npm run build

{% endif -%}
FROM rust:1.100-slim-trixie AS build
WORKDIR /app
COPY . .
# The linker flag makes the binary smaller. It needs glibc 2.36, which this Debian has.
{%- if settings.asset and settings.asset.kind == "server" %}
# Templates and static files are compiled into the binary.
RUN cargo rustc --profile deploy --bin {{settings.module_name}}-cli --features loco-rs/embedded-assets -- -C link-arg=-Wl,-z,pack-relative-relocs
{%- else %}
RUN cargo rustc --profile deploy --bin {{settings.module_name}}-cli -- -C link-arg=-Wl,-z,pack-relative-relocs
# An app without a mailer has no such folder yet.
RUN mkdir -p assets
{%- endif %}

FROM debian:trixie-slim
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates tzdata && \
    rm -rf /var/lib/apt/lists/* && \
    useradd --uid 1000 --create-home app
WORKDIR /app
ENV LOCO_ENV=production
# glibc's allocator keeps more freed blocks for each thread, so that threads wait
# less for each other. It costs a little memory.
ENV GLIBC_TUNABLES=glibc.malloc.tcache_count=100
{%- if settings.db and settings.db.kind == "sqlite" %}
# The database is a file: keep /app/storage on a volume.
ENV DATABASE_URL="sqlite:///app/storage/production.sqlite?mode=rwc"
{%- endif %}
{%- if settings.background and settings.background.queue_kind == "Sqlite" %}
{%- if settings.db and settings.db.kind == "sqlite" %}{% else %}
ENV QUEUE_URL="sqlite:///app/storage/queue.sqlite?mode=rwc"
{%- endif %}
{%- endif %}
COPY --from=build /app/target/deploy/{{settings.module_name}}-cli bin/{{settings.module_name}}-cli
COPY --chmod=755 bin/docker-entrypoint bin/docker-entrypoint
COPY config config
{%- if settings.asset and settings.asset.kind == "server" %}
# Translations are read from disk.
COPY assets/i18n assets/i18n
COPY assets/shared.ftl assets/shared.ftl
{%- elif settings.asset and settings.asset.kind in ["client", "inertia"] %}
COPY --from=frontend /app/frontend/dist frontend/dist
{%- endif %}
{%- if settings.asset and settings.asset.kind == "server" %}{% else %}
# The templates of mails are read from disk.
COPY --from=build /app/assets assets
{%- endif %}
RUN mkdir -p storage log && chown app:app storage log
USER app
EXPOSE 5150
ENTRYPOINT ["/app/bin/docker-entrypoint"]
