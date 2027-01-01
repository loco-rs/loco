# syntax=docker/dockerfile:1
# The production image. Both stages are the same Debian: the binary needs the
# glibc it was linked with, or a later one.
#   docker build -t rest_api .

FROM rust:1.100-slim-trixie AS build
WORKDIR /app
COPY . .
# The linker flag makes the binary smaller. It needs glibc 2.36, which this Debian has.
RUN cargo rustc --profile deploy --bin rest_api-cli -- -C link-arg=-Wl,-z,pack-relative-relocs
# An app without a mailer has no such folder yet.
RUN mkdir -p assets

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
# The database is a file: keep /app/storage on a volume.
ENV DATABASE_URL="sqlite:///app/storage/production.sqlite?mode=rwc"
COPY --from=build /app/target/deploy/rest_api-cli bin/rest_api-cli
COPY --chmod=755 bin/docker-entrypoint bin/docker-entrypoint
COPY config config
# The templates of mails are read from disk.
COPY --from=build /app/assets assets
RUN mkdir -p storage log && chown app:app storage log
USER app
EXPOSE 5150
ENTRYPOINT ["/app/bin/docker-entrypoint"]
