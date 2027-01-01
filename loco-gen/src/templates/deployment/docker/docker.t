to: "Dockerfile"
skip_exists: true
message: "Dockerfile generated successfully."
---
FROM rust:1.100-slim-trixie AS builder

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

# The whole program optimised at once, for size: a much smaller binary that uses
# less memory, and a longer build.
ENV CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
# The linker flag makes the binary smaller. It needs glibc 2.36, which this Debian has.
RUN cargo rustc --release --bin {{pkg_name}}-cli -- -C link-arg=-Wl,-z,pack-relative-relocs

FROM debian:trixie-slim

WORKDIR /usr/app
ENV LOCO_ENV=production
# glibc's allocator keeps more freed blocks for each thread, so that threads wait
# less for each other. It costs a little memory.
ENV GLIBC_TUNABLES=glibc.malloc.tcache_count=100

{% for path in copy_paths -%}
COPY --from=builder /usr/src/{{path}} {{path}}
{% endfor -%}
COPY --from=builder /usr/src/config config
COPY --from=builder /usr/src/target/release/{{pkg_name}}-cli {{pkg_name}}-cli

ENTRYPOINT ["/usr/app/{{pkg_name}}-cli"]
# Without arguments, the whole app; `docker run <image> db status` runs that command.
CMD ["start", "--all"]
