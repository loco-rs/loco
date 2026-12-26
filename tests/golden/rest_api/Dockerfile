# syntax=docker/dockerfile:1
# The production image, a static binary on a small runtime:
#   docker build -t rest_api .

FROM rust:1.98-alpine AS build
RUN apk add --no-cache gcc musl-dev
WORKDIR /app
COPY . .
# `console` is for `console`, `eval` and `runner` on the server.
RUN cargo build --release --bin rest_api-cli --features console

FROM alpine:3.22
RUN apk add --no-cache ca-certificates tzdata && \
    adduser -D -u 1000 app
WORKDIR /app
ENV LOCO_ENV=production
# The database is a file: keep /app/storage on a volume.
ENV DATABASE_URL="sqlite:///app/storage/production.sqlite?mode=rwc"
COPY --from=build /app/target/release/rest_api-cli bin/rest_api-cli
COPY --chmod=755 bin/docker-entrypoint bin/docker-entrypoint
COPY config config
RUN mkdir -p storage log && chown app:app storage log
USER app
EXPOSE 5150
ENTRYPOINT ["/app/bin/docker-entrypoint"]
