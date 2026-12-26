[alias]
loco = "run --"
{%- if settings.os == "windows" %}
loco-tool = "run --bin tool --"
{% else %}
loco-tool = "run --"
{%- endif %}

playground = "run --example playground"
{%- if settings.asset and settings.asset.kind == "server" %}

# Where the `embedded-assets` feature finds `assets/`, wherever the target
# directory is.
[env]
LOCO_APP_DIR = { value = ".", relative = true }
{%- endif %}

# https://github.com/rust-lang/rust/issues/141626
# (can be removed once link.exe is fixed)
[target.x86_64-pc-windows-msvc]
linker = "rust-lld"

# Faster builds on nightly (optional, not part of the default setup). Uncomment, then use `cargo +nightly`.
# Parallel front end, and the Cranelift backend for dependencies:
#
# [build]
# rustflags = ["-Zthreads=8"]
#
# [unstable]
# codegen-backend = true
# [profile.dev]
# codegen-backend = "cranelift"
# [profile.dev.package."*"]
# codegen-backend = "llvm"
