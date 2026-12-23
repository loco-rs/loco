# syntax=docker/dockerfile:1
# The production image, a static binary on a small runtime:
#   docker build -t lightweight .

FROM rust:1.98-alpine AS build
RUN apk add --no-cache gcc musl-dev
WORKDIR /app
COPY . .
RUN cargo build --release --bin lightweight-cli

FROM alpine:3.22
RUN apk add --no-cache ca-certificates tzdata && \
    adduser -D -u 1000 app
WORKDIR /app
ENV LOCO_ENV=production
COPY --from=build /app/target/release/lightweight-cli bin/lightweight-cli
COPY --chmod=755 bin/docker-entrypoint bin/docker-entrypoint
COPY config config
RUN mkdir -p storage log && chown app:app storage log
USER app
EXPOSE 5150
ENTRYPOINT ["/app/bin/docker-entrypoint"]
