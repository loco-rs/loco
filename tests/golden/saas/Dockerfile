# syntax=docker/dockerfile:1
# The production image. Both stages are the same Debian: the binary needs the
# glibc it was linked with, or a later one.
#   docker build -t saas .

FROM rust:1.100-slim-trixie AS build
WORKDIR /app
COPY . .
# The linker flag makes the binary smaller. It needs glibc 2.36, which this Debian has.
# Templates and static files are compiled into the binary.
RUN cargo rustc --profile deploy --bin saas-cli --features loco-rs/embedded-assets -- -C link-arg=-Wl,-z,pack-relative-relocs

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
COPY --from=build /app/target/deploy/saas-cli bin/saas-cli
COPY --chmod=755 bin/docker-entrypoint bin/docker-entrypoint
COPY config config
# Translations are read from disk.
COPY assets/i18n assets/i18n
COPY assets/shared.ftl assets/shared.ftl
RUN mkdir -p storage log && chown app:app storage log
USER app
EXPOSE 5150
ENTRYPOINT ["/app/bin/docker-entrypoint"]
