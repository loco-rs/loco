# Rust dev-build / edit-loop speedups: state of the art (Dec 2026) for Loco

Scope: techniques for the edit, compile and run loop on stable Rust 1.98, with a note on which a framework
can ship as defaults. "Stable" below means it works on stable 1.98 with no `-Z`. Where a source could not
confirm 2026 status, the entry says so.

---

## 1. Linkers

| Linker | Status | Enable | Gain | Caveats |
|---|---|---|---|---|
| **rust-lld** (bundled) | **Default on `x86_64-unknown-linux-gnu` since 1.90.0 (18 Sep 2025)**. Other Linux targets (aarch64 etc.) still use the system `cc`/BFD unless configured; the 2026 Cargo guide still says so. | Nothing on x86_64 Linux. Opt out: `rustflags = ["-Clinker-features=-lld"]` | Large on incremental (link dominated); the Rust blog's numbers were roughly 7x faster linking on some benchmarks, and up to about 40% faster incremental builds overall | Some reports of `cc not found` and musl static-pie warnings |
| **mold** | Stable, Linux only (macOS `sold` is unmaintained or unneeded; no Windows) | `.cargo/config.toml`: `[target.x86_64-unknown-linux-gnu] linker = "clang"`, `rustflags = ["-C","link-arg=-fuse-ld=mold"]` (GCC 12+ can use `-fuse-ld=mold` directly) | mold README (Aug 2026, self-reported): 4.9x lld at the median. Independent (MaskRay, Apr 2026, clang debug link): lld 4.58 s, mold 2.46 s, wild 1.57 s | Needs to be installed. Hard dependency in a generated app breaks everyone who doesn't have it |
| **wild** | v0.11 (Oct 2026). Linux ELF production ready; Mach-O in progress and **not** enabled; incremental linking is a 2026+ roadmap item (Rust Innovation Lab), not shipped | `linker = "clang"`, `rustflags = ["-Clink-arg=-fuse-ld=/abs/path/to/wild"]` (or `--ld-path=wild`) | Fastest measured ELF linker (see above) | Same install problem as mold; Linux only |
| **macOS ld-prime** | Apple's default since Xcode 15; rustc on macOS uses it via `cc` | Nothing | Bevy and Chromium both say ld-prime beats lld on Apple Silicon for local builds; keep the default | Intel Macs: no ld-prime gains per Chromium |
| **Windows rust-lld** | Stable | `[target.x86_64-pc-windows-msvc] linker = "rust-lld.exe"` | Much faster than `link.exe` (Bevy recommends it) | Occasional incompatibility with C deps |

**Framework default?** On x86_64 Linux and macOS the fast linker is already the default, so do nothing. A
generated `.cargo/config.toml` could ship rust-lld for Windows MSVC and aarch64-linux, since rust-lld ships
with rustup and needs no install. mold and wild should be documented or offered as an opt-in `loco doctor`
hint, never hard-wired.

Sources: https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable · https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/ ·
https://maskray.me/blog/2026-04-12-recent-lld-elf-performance-improvements · https://phoronix.com/news/Wild-0.11-Released ·
https://raw.githubusercontent.com/wild-linker/wild/main/README.md · https://bevy.org/learn/quick-start/getting-started/setup/ ·
https://chromium.googlesource.com/chromium/src.git/+/main/docs/apple_platform_linkers.md · https://doc.rust-lang.org/cargo/guide/build-performance.html

## 2. Cranelift codegen backend
- **Nightly only** in Dec 2026 (`rustup component add rustc-codegen-cranelift-preview --toolchain nightly`).
  Available for Linux and x86_64 and aarch64 macOS; Windows is "more involved".
- Enable (nightly): `.cargo/config.toml` `[unstable] codegen-backend = true`, then `[profile.dev] codegen-backend = "cranelift"`
  and `[profile.dev.package."*"] codegen-backend = "llvm"`, so only your crate uses Cranelift and deps stay LLVM and cached.
- Gain: the 2026 project goal (Feb 2026, Zed) measured about 5% faster than LLVM with `debuginfo=none` and about 12% with
  `line-tables-only`. On rustc-perf crates it ranged from 0 to 30% (average 10 to 15%). Bevy claims about 30%. The 2026 goal targets 2x
  (daemon caching, JIT); it is funded, but none of that is delivered yet.
- Caveats: panic unwinding is experimental and unsupported on macOS and Windows (`panic=abort` default), some
  bugs remain (e.g. `mod_init_funcs`, issue 1588), and the output code is slower. The 2025h2 goal said it "cannot currently be
  recommended for serious local development".
- **Note for Loco:** it only speeds up *codegen*. Our bottleneck is typeck/borrowck (frontend), so expected gain on the
  model-edit loop is small. **Do not ship. At most document it for nightly users.**

Sources: https://goals.rust-lang.org/2026/improve-cg_clif-performance.html · https://goals.rust-lang.org/2025h2/production-ready-cranelift.html ·
https://doc.rust-lang.org/cargo/guide/build-performance.html · https://bevy.org/learn/quick-start/getting-started/setup/

## 3. Parallel frontend (`-Zthreads`)
- **Not stable in 1.98.** Enabled by default on **nightly since nightly-2026-11-14** with 2 frontend threads (secondary
  reports; thread count via `-Zthreads=N`, Phoronix also cites `--jobs-frontend=`). Stable remains sequential. No stable
  version is committed; the 2026 project goal plan is a test suite, then Cargo integration, a rustc-perf benchmark and a stabilization report.
- Gain (secondary reports, verify): about 22% off `cargo check` wall time at 2 threads and about 44% at 8 on a single crate. The 2023
  blog reported up to 50% on some crates and nothing on others. The Cargo guide says to use at most 8 threads.
- Enable (nightly): `[build] rustflags = ["-Zthreads=8"]`.
- **This is the only technique that directly attacks our cost** (frontend typeck/borrowck of many bodies parallelizes
  per body). However, it's nightly only, so **can't ship**. Re-check when stabilization is announced (likely 2027).

Sources: https://goals.rust-lang.org/2026/parallel-front-end.html · https://www.phoronix.com/news/Rust-Nightly-Parallel-Frontend ·
https://www.fosslinux.com/164234/rusts-parallel-frontend-is-now-default-on-nightly.htm · https://blog.rust-lang.org/2023/11/09/parallel-rustc/

## 4. Debug info
- Cargo's dev default is still `debug = true` (full) in 1.98. A planned change to line-tables-only plus a `debugging` profile has
  **not** shipped (kobzol, May 2025, "timeline unclear"; the Cargo source has it gated).
- Stable snippet from the Cargo build-performance guide:
  ```toml
  [profile.dev]
  debug = "line-tables-only"          # keeps file:line in backtraces
  [profile.dev.package."*"]
  debug = false                       # deps: no debuginfo
  [profile.debugging]                 # `cargo run --profile debugging` for gdb/lldb sessions
  inherits = "dev"
  debug = true
  ```
- Gain: line-tables-only is 2 to 30% fewer cycles on rustc-perf (2025 survey post). `debug = false` is 30 to 40% faster on some
  incremental benchmarks *with lld* (kobzol), and more with BFD. Anecdotes: incremental 16.6 s to 14.2 s, 11.2 s to 10.0 s.
- Effect is on codegen and **link** (less DWARF to write and link), not typeck. Backtraces keep line numbers. Debugger variable
  inspection is lost (hence the `debugging` profile).
- `split-debuginfo`: macOS default is already `unpacked` (big incremental win there). On Linux the default is `off`. `unpacked`
  (.dwo) is stable on Linux and reduces link input; Zed uses `split-debuginfo = "unpacked"`. Low risk, modest gain.
- `strip`: irrelevant for dev link time (it strips after linking). Don't bother.
- **Framework default: YES.** Ship the snippet above in generated `Cargo.toml`. It is stable, cross-platform and reversible.

Sources: https://doc.rust-lang.org/cargo/guide/build-performance.html · https://kobzol.github.io/rust/rustc/2025/05/20/disable-debuginfo-to-improve-rust-compile-times ·
https://blog.rust-lang.org/2025/09/10/rust-compiler-performance-survey-2025-results · https://internals.rust-lang.org/t/feedback-request-performance-improvements-from-reducing-debug-info/21825/1 ·
https://doc.rust-lang.org/cargo/reference/profiles.html

## 5. Profile tweaks
- **Optimize deps, not the app** (stable): `[profile.dev.package."*"] opt-level = 1..3`. This costs only on the *clean* build (deps
  cached afterwards) and gives faster runtime (argon2/bcrypt hashing, regex, serde in tests). It does not change the edit loop. Bevy recommends
  `opt-level = 3` for deps. For a web app, `opt-level = 1` for deps is a reasonable compromise on clean build time (59 s
  baseline would grow). Make it opt-in or measure first.
- **codegen-units**: default 256 for incremental dev. Zed set `codegen-units = 16` and measured an incremental rebuild of gpui going from 29-32 s
  to 22 s, and editor from 13 s to 11 s. It is project dependent and helps when many tiny CGUs dominate. Worth measuring on a Loco app, but not a blind default.
- **incremental**: on by default for dev; keep. (Turn off in CI, especially with sccache.)
- **share-generics**: rustc enables generic sharing by default for non-optimized builds (opt-level 0/1); the `-Zshare-generics=y`
  flag only matters to force it with optimized deps (Bevy's nightly config). Nightly-only flag, so don't ship.
- **hint-mostly-unused** (`[profile.dev.package.X] hint-mostly-unused = true`): still nightly
  (`-Zprofile-hint-mostly-unused`). It helps clean builds of huge API crates (aws-sdk, windows), not the edit loop.

Sources: https://git.secluded.site/zed/commit/d46e494bd9ff2260e950f7a78ef8641af58d7fc9 · https://bevy.org/learn/quick-start/getting-started/setup/ ·
https://blog.rust-lang.org/inside-rust/2025/07/15/call-for-testing-hint-mostly-unused

## 6. Dynamic linking of the framework (Bevy `dynamic_linking`)
- Mechanism: `bevy_dylib` is a `crate-type = ["dylib"]` crate that re-exports `bevy_internal`. The `bevy` facade does
  `#[allow(unused_imports)] use bevy_dylib;` under the feature, so the final binary links one `.so/.dylib/.dll`
  instead of statically linking a huge rlib graph. The gain is **link time** (PR #808 claimed about 2x incremental).
- Pitfalls: must not ship (needs `libstd-*.so` and `libbevy_dylib.so` at runtime). Windows hits "too many exported symbols"
  (65k export limit) unless opt-levels change. `cargo test --doc` needs the target libdir on PATH. You must rebuild when toggling, and the
  feature must be removed for release (hence `--features bevy/dynamic_linking` on the CLI rather than in Cargo.toml). Generic code is
  still monomorphized in the user crate, so it gives no typeck saving.
- For a web framework: possible (`loco-dylib` crate), but the gain is only the link step. On x86_64 Linux with rust-lld and macOS
  ld-prime, linking a ~60 s-clean web app is typically well under 1 s, so the expected gain is **< 0.5 s per edit** and doesn't
  address the 10 s typeck cost. Plus there is Windows pain. **Avoid** (or opt-in for later, if measurements show link > 1 s).

Sources: https://docs.rs/bevy_dylib · https://github.com/bevyengine/bevy/pull/808 · https://bevy.org/learn/quick-start/getting-started/setup/

## 7. Hot patching / hot reload
- **Dioxus `subsecond`** (0.7.x, stable toolchain, driven by `dx serve --hotpatch`): calls go through a jump table and
  "ThinLink" (built into dioxus-cli) compiles the changed code and links a patch against the running binary's addresses. It claims
  < 500 ms. It supports Linux, macOS, Windows, Android, iOS sim and wasm. `dioxus-devtools::serve_subsecond` wraps an **axum** router.
  - Limits that matter for Loco: **only the "tip" crate (the one with `main.rs`) is patched; workspace crates are ignored,
    and "projects where main.rs imports a lib.rs don't patch sensibly"**. Loco apps are lib + bin, so this would need restructuring.
    **Struct layout changes are unsupported** (crash if old instances are used), so adding a model column (a struct change) is exactly
    the unsupported case. New statics never drop, thread-locals reset, and generic-forwarding edits cascade. It's experimental.
  - It requires `dx` CLI. `cargo-hot` (0.1.1) is a standalone port that says of itself "very broken, will eat your laundry".
- **cdylib route reload** (`axum-hotreload`): routes in a `cdylib`, the server reloads it. One forum user reported 30-50 s down to about 1 s with
  1000 routes, but has bugs, Windows file locking, and ABI/struct hazards. Not a framework default.
- **Restart-based (robust) loop:** `cargo watch` / `watchexec` / `bacon` plus **`systemfd` + `listenfd`** keep the listening socket
  open across restarts so requests block instead of failing (suggested by bjorn3). This is cheap and reliable, and fits `cargo loco start --watch`.
- Recommendation: don't build on subsecond for model edits (struct changes). Offer socket-preserving watch-restart as the
  dev loop. Revisit subsecond for handler-body-only edits once it supports lib+bin.

Sources: https://docs.rs/subsecond/latest/subsecond/ · https://docs.rs/crate/dioxus-devtools/0.7.8/source/src/lib.rs ·
https://docs.rs/crate/cargo-hot/latest · https://users.rust-lang.org/t/rust-development-builds-became-unbearably-slow-then-i-found-a-way-to-get-1-second-rebuilds/142042 ·
https://users.rust-lang.org/t/how-to-have-the-fastest-possible-incremental-compilation-using-axum/133402

## 8. Proc-macro cost
- **Expansion is not incremental on stable.** Every rustc invocation of a crate re-runs *all* proc macros in it (parse,
  expand, then hash HIR), whichever file changed. Derive caching exists only on nightly: `-Zcache-proc-macros` (PR #145354,
  tracking #151364), derive macros only, and the compiler doesn't check purity. The 2025 survey lists it as a fix in progress.
  So `#[model]` is an **attribute** macro and gets no caching even on nightly.
- Consequence: the comment-edit cost (4 s vs 1.4 s) is consistent with whole-crate re-expansion plus hashing of a large generated
  output, followed by green queries. Cutting generated token volume directly cuts this fixed per-build cost.
- Measuring: `RUSTFLAGS="-Zmacro-stats" cargo +nightly build` (or `cargo +nightly rustc -- -Zmacro-stats`) prints lines and bytes
  per macro. Nethercote: on a 100 kLOC project expansion more than tripled the code, and trimming macros gave about 20% compile time.
  serde `Deserialize` on a 2-field struct is 159 lines (8.6 KB), against 23 for `Serialize`. Bevy's `derive(Reflect)` was about 27k lines and 1.5 MB in one
  crate and was cut by 39% by removing redundancy. A 2022 serde PR shrinking derives saved up to 30% on stress tests.
- Techniques for macro authors:
  1. **Emit the minimum**: move logic into generic library code (blanket impls and generic fns in loco-orm) and have the macro emit
     only *data* (consts, a field table, one impl that points to it). Every emitted fn body is typeck'd, borrowck'd and codegen'd per model.
  2. **Fewer impls per model**: one `impl Model for Post` with associated consts or types, instead of N per-column types each with M trait impls.
  3. Avoid emitting `impl From/Into/Debug/Display/Serialize/...` per column. These enlarge `trait_impls_of` of heavily used traits (see §9).
  4. Generate `#[doc(hidden)]` helpers as `const` tables rather than fns where possible.
  5. Keep the macro crate's own deps small (syn without `full` if possible). This is a clean-build cost only.
  - **watt** (proc macros as wasm, from dtolnay) reduces the macro crate's *compile* cost (clean build), not expansion or downstream cost.
  It is effectively unmaintained. "Precompiled macros" were tried with the serde_derive binary in 2023 and reverted after community backlash. **Not worth it.**
- Lessons: diesel's `table!` emits a module per table with a unit struct per column and many impls (the same pattern as ours).
  Diesel compile times are known to grow with schema size, which is why `diesel` has `32/64/128-column-tables` features to limit impls.
  SeaORM `DeriveEntityModel` emits one `Column` **enum** per entity (variants, not types), with impls on the enum once. That is likely
  the reason the SeaORM app edits cheaply: adding a column adds an enum variant, with no new types and no new impls. sqlx's `query!`
  costs are at expansion (DB or offline JSON), not per type.

Sources: https://doc.rust-lang.org/unstable-book/compiler-flags/cache-proc-macros.html · https://rust.googlesource.com/rust/+/81cc29a4258299631930d09db050213bd00a08c5 ·
https://nnethercote.github.io/2025/06/26/how-much-code-does-that-proc-macro-generate.html · https://blog.rust-lang.org/2025/09/10/rust-compiler-performance-survey-2025-results ·
https://internals.rust-lang.org/t/caching-of-proc-macro-expansions/21466?page=2
(The diesel and SeaORM structure notes come from knowledge of the crates' public output, not a fetched source. Verify with `cargo expand` if this matters.)

## 9. Incremental invalidation by trait impls (the core Loco problem)
**Mechanism (rustc query system):**
- Trait selection for an obligation `T: Trait` calls `tcx.trait_impls_of(Trait)`, which returns *all* impls of that trait (local plus
  upstream) as `TraitImpls { blanket_impls, non_blanket_impls: map<SimplifiedType, Vec<DefId>> }` (rustc_middle/ty/trait_def.rs).
  The query result is hashed as a whole, so its dependents record a dependency on the whole list, not on the one bucket they looked at.
- Red-green: if a query's fingerprint changes, every dependent query re-executes. "Early cutoff" only happens when the *result*
  hash is unchanged. Adding `impl SomeTrait for NewColumnType` changes `trait_impls_of(SomeTrait)` and turns it red, and then **every
  `typeck(body)` that resolved any `SomeTrait` obligation re-runs**, together with `mir_borrowck` and the rest of the downstream chain, even
  when the body never mentions the new type. rustc's own UI test `tests/ui/dep-graph/dep-graph-trait-impl.rs` asserts this
  (`rustc_then_this_would_need(typeck)` for fns that use the trait). `dep-graph-trait-impl-two-traits-same-method.rs`
  shows method probing also depends on impls of *other* traits with the same method name.
- Worst offenders are traits that nearly every body touches: `From`/`Into` (every `?` desugars to `From::from`),
  `Debug`/`Display` (format_args), `Clone`, `Copy`, `Send`/`Sync`/`Sized` auto-trait checks (async handlers), `IntoFuture`,
  `IntoIterator`, serde traits, axum `IntoResponse`/`FromRequestParts`, and any ORM trait used in every query
  (`ColumnTrait`, `Expr` operator traits such as `eq` and `ge`). A per-column marker type with impls of the ORM operator traits invalidates
  every body that builds a query. That matches the measured 10 s.
- Inherent impls: `crate_inherent_impls` is a monolithic query, but `inherent_impls(type)` is a per-type projection that firewalls
  it (rustc-dev-guide "projection query pattern"). So adding an *associated const to an existing inherent impl* invalidates only
  bodies that use that type's inherent items, which is much narrower.
- Upstream impls behave the same in downstream crates (`implementations_of_trait` from crate metadata is folded into
  `trait_impls_of`), so moving the generated impls into a separate crate does **not** isolate dependents that use the same trait.
- Public issue tracker: no single issue titled this way was found. Related: rust-lang/rust#135514 (coherence and incremental),
  rustc-dev-guide incremental chapter. The 2026 "Incremental Systems Rethought" goal (AWS-sponsored, funding TBD) is the long-term fix.

**Patterns that avoid it (stable today):**
1. **One generic column type, not N new types.** E.g. `pub struct Col<M, T, const IDX: u16>(PhantomData<(M,T)>)` defined in
   loco-orm with all operator, `Debug`, `Copy` and similar impls written once as blanket impls over `<M, T, IDX>`. The macro emits only
   `impl Post { pub const title: Col<Post, String, 3> = Col::new(); }` (associated consts). Adding a column adds an associated const and
   a field, and adds **no impl**, so `trait_impls_of` stays green for every trait. Instantiating a generic with new parameters is a
   monomorphization detail, not a new impl. (A `const NAME: &'static str` generic isn't stable. Use an index into a per-model
   `const COLUMNS: &[ColumnDef]` table emitted once in `impl Model for Post`.)
2. If a per-column type must exist, give it **no trait impls of its own**. Put a single `impl ModelColumns for Post { type Cols = ...; }`
   on the model and let blanket impls upstream do the rest.
3. Keep exactly **one impl per trait per model** (`impl Model for Post`), with per-column info in associated consts or const tables.
   Adding a column then changes the *contents* of an existing impl's associated items (affecting only bodies that use `Post`'s items),
   not the impl list.
4. Avoid generating `From<X> for Y` impls per column or model (`?` is everywhere). Prefer inherent methods.
5. Verify with `-Zincremental-info` / `-Zquery-dep-graph` / `-Zself-profile` on nightly: count `typeck` executions after
   "add a column". The target is about (bodies mentioning `Post`) rather than (all bodies).

**Readable errors with generic types (stable):**
- `#[diagnostic::on_unimplemented(message = "...", label = "...", note = "...")]`: stable since **1.78** (message, label, note).
  Put it on ORM traits, for example "`{Self}` is not a column of `{M}`" or "cannot compare a `{T}` column with `{Rhs}`".
- `#[diagnostic::do_not_recommend]`: stable since **1.85**. Put it on blanket impls so rustc doesn't print "the trait X is implemented
  for Col<…>" with long generic noise.
- Type aliases in generated code (`pub type PostTitle = Col<Post, String, 3>;`) give errors a name. rustc may still print the
  expanded type, but rust-analyzer hovers use the alias. Defined aliases are not impls, so they don't hit `trait_impls_of`.

Sources: https://github.com/rust-lang/rust/blob/main/compiler/rustc_middle/src/ty/trait_def.rs · https://rust.googlesource.com/rust/+/HEAD/tests/ui/dep-graph/dep-graph-trait-impl.rs ·
https://rust.googlesource.com/rust/+/HEAD/tests/ui/dep-graph/dep-graph-trait-impl-two-traits-same-method.rs · https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html ·
https://github.com/rust-lang/rust/issues/135514 · https://github.com/rust-lang/rust/pull/119888 · https://goals.rust-lang.org/2026/roadmap-fast-builds.html
(The mechanism is reconstructed from rustc source, tests and the dev guide. No single blog post states "adding an impl of From
re-typechecks every `?`", so validate with `-Zself-profile` counts before and after.)

## 10. Crate splitting for app code (models crate)
- The 2025 survey lists splitting into smaller crates as one of the most effective workarounds. Its benefit comes from (a) a smaller unit of
  proc-macro re-expansion and parsing per edit, (b) codegen and CGU isolation, and (c) parallelism across crates.
- For a **model edit**: the models crate recompiles, then the app crate re-runs rustc (no "relink, don't rebuild" yet; that 2026 goal is
  unfunded and its Feb 2026 status was "will not complete"). In the app crate, incremental reuses item-level results whose upstream inputs are unchanged.
  If the edit adds impls of common traits, the downstream invalidation is the same as today (§9). So splitting **does not fix**
  the 10 s on its own. It helps after §9 is fixed.
- For a **controller or comment edit**: models are not re-expanded or re-hashed (models crate fully cached). That directly cuts the 4 s
  comment-edit floor if `#[model]` expansion is a large share.
- Cost: two `Cargo.toml`s, `pub` visibility, orphan rule (no `impl ForeignTrait for Model` in the app crate), and generator complexity.
  It goes against "Rails-simple" single crate. Verdict: **don't make it the default in `loco new`.** Fix macro output first (§8, §9), then
  re-measure. Possibly offer it as a documented layout for big apps.

Sources: https://blog.rust-lang.org/2025/09/10/rust-compiler-performance-survey-2025-results · https://goals.rust-lang.org/2025h2/relink-dont-rebuild.html ·
https://rust-lang.github.io/rust-project-goals/blog-post-2026-02.html

## 11. Caching and tooling
- **sccache**: does not cache incrementally compiled crates (workspace members and path deps in dev) or bin/dylib/proc-macro crates.
  It's useful in CI with `CARGO_INCREMENTAL=0` and for shared deps across many checkouts. No edit-loop gain. Don't ship it as a default.
- **`build.build-dir`** (stable since Cargo 1.91; `CARGO_BUILD_BUILD_DIR`): separates intermediates from `target-dir`. Setting it
  globally in `~/.cargo/config.toml` shares dep artifacts across projects with identical flags. The new layout
  (`-Zbuild-dir-new-layout`, call for testing Mar 2026) had its stabilization constant appear in later nightly docs. It's a user-level setting, so a framework shouldn't set it.
- **cargo check vs build**: they don't share artifacts (cargo#3501), so running both compiles the app twice. A server you're going to run needs `build`.
- **rust-analyzer lock contention**: more than 35% of survey respondents call IDE and Cargo blocking each other a big problem. Fix (rust-analyzer FAQ):
  `"rust-analyzer.cargo.targetDir": true` (uses `target/rust-analyzer`) or a path. It costs disk (a second copy of deps), but the
  RA check never blocks `cargo loco start`. **A generated `.vscode/settings.json` / `.zed/settings.json` could ship this.** Low risk.
- **bacon** / **cargo-watch** (cargo-watch is in maintenance; its author recommends bacon or watchexec): a background check loop. Pair with
  `systemfd`/`listenfd` for server restarts (§7).

Sources: https://docs.rs/crate/sccache/0.17.0/source/README.md · https://neosmart.net/blog/benchmarking-rust-compilation-speedups-and-slowdowns-from-sccache-and-zthreads/ ·
https://doc.rust-lang.org/stable/cargo/reference/config.html · https://github.com/rust-lang/cargo/pull/15104 · https://blog.rust-lang.org/2026/03/13/call-for-testing-build-dir-layout-v2 ·
https://rust-analyzer.github.io/book/faq.html · https://blog.rust-lang.org/2025/09/10/rust-compiler-performance-survey-2025-results

## 12. What others recommend
- **Bevy** (official setup page): (1) `dynamic_linking` (most impactful for them, link bound), (2) lld/mold (Linux) and
  rust-lld (Windows), and keep ld-prime on macOS, (3) nightly plus Cranelift for your crate only, (4) `-Zshare-generics`, (5)
  `opt-level=1` dev and `3` for deps. Templates (`bevy_new_2d`) ship a `.cargo/config_fast_builds.toml` with nightly bits **commented
  out**, so users copy it in. That's a good pattern: opt-in, documented, not forced.
- **Dioxus**: `dx serve --hotpatch` (subsecond) plus RSX template hot reload without recompilation.
- **Leptos**: `cargo-leptos watch`. It builds server and wasm separately with different features, and recommends the profile tweaks.
- **Zed**: `[profile.dev] split-debuginfo = "unpacked"`, `debug = "limited"`, `codegen-units = 16`. The commit measured 29-32 s to 22 s.
- **Rust compiler perf team / Cargo book** ("Optimizing Build Performance"): debuginfo reduction (stable), alternative linker
  (stable), Cranelift and `-Zthreads` (nightly), workspace feature unification (nightly), and prune unused deps and features.
- **2026 roadmap** (no edit-loop wins on stable yet): parallel frontend, Cranelift 2x, Relink Don't Rebuild (unfunded), Wild incremental
  linking, TPDE backend (10-20x faster than LLVM -O0, experimental), "Incremental Systems Rethought".

Sources: https://bevy.org/learn/quick-start/getting-started/setup/ · https://raw.githubusercontent.com/TheBevyFlock/bevy_new_2d/main/.cargo/config_fast_builds.toml ·
https://docs.rs/crate/cargo-leptos/0.1.6 · https://doc.rust-lang.org/cargo/guide/build-performance.html · https://goals.rust-lang.org/2026/roadmap-fast-builds.html

---

## Feature flags: how mature frameworks do it

| Crate | Default | Granularity | Notes |
|---|---|---|---|
| **tokio** | **none** (`default = []`) | ~15 fine features (rt, rt-multi-thread, macros, net, fs, sync, time, io-util, signal, process…) plus `full` | Lean libraries, but nearly every app writes `features = ["full"]`. Fine granularity serves *libraries*, not apps |
| **axum** | 9 on (form, http1, json, matched-path, original-uri, query, tokio, tower-log, tracing) | 13 total; opt-in: http2, ws, multipart, macros | Good model: defaults equal "what a typical web app needs"; heavier or rarer protocols opt in. Extras live in a separate crate (`axum-extra`), not behind more flags |
| **sqlx** | any, json, macros, migrate (and derive) | 44 total: runtime-* (4), tls-* (8), db (postgres/mysql/sqlite), ~10 type features, sqlite-* knobs | Classic feature soup: runtime × TLS × DB axes. 0.7 split runtime-TLS combos into orthogonal axes. Users still hit "must enable a runtime" errors |
| **SeaORM** | 13 (macros, with-json/chrono/uuid/time/rust_decimal …) | 58 total; requires `runtime-*` plus `sqlx-*` | Mandatory "pick one" features with no default lead to confusing compile errors. Type features on by default inflate clean builds |
| **Bevy** | 0.18 added **feature collections**: `2d`, `3d`, `ui`; default = all three | ~100 low-level features, mid-level (`2d_api`, `default_app`, `default_platform`) and high-level collections | Best practice for large frameworks: a **3-tier** model where users pick a use-case collection (`default-features = false, features = ["ui"]`). Low-level flags remain for experts |
| **Leptos** | — | `csr` / `hydrate` / `ssr` are **mutually exclusive** | Non-additive features are an anti-pattern Cargo explicitly doesn't support. It needs tool support (cargo-leptos builds twice). Avoid copying this |
| **Dioxus** | platform features (`web`, `desktop`, `mobile`, `server`, `fullstack`) | chosen by `dx` | Also platform-exclusive, mitigated by the CLI |

**Best practice (Cargo book, Effective Rust item 26, smithy-rs RFC 0015):**
- Features must be **additive** (enabling never removes API or behaviour). Mutually exclusive features are officially unsupported.
- Cargo unifies features across the graph, so a feature can be turned on by someone else. Never gate *correctness* or security on absence.
- Every independent feature doubles the configuration space. Test the default, minimal (`--no-default-features` plus one backend) and
  `--all-features` sets in CI (`cargo hack --feature-powerset --depth 2` for libraries).
- Name features after **capabilities or use cases** (`postgres`, `sqlite`, `mailer`, `ws`), not implementation crates. Use
  `dep:crate` syntax so optional deps don't leak as implicit features.
- Defaults equal what a *new app* needs (axum, Bevy), not the minimum (tokio's empty default suits a building-block library, not a framework).
- Don't add a feature just to shave clean-build time on a small dep. A feature should map to a decision a user actually makes
  ("which database?", "do I send email?", "do I need background jobs with Redis?").
- Prefer separate crates (`axum-extra`, `loco-*`) for large optional subsystems with their own heavy deps over deep flag trees.
- Avoid "must choose exactly one" features without a default (SeaORM's runtime-*). If unavoidable, emit a clear
  `compile_error!` naming the feature to add.

Sources: https://doc.rust-lang.org/cargo/reference/features.html · https://www.lurklurk.org/effective-rust/features.html ·
https://smithy-lang.github.io/smithy-rs/design/rfcs/rfc0015_using_features_responsibly.html · https://docs.rs/crate/axum/latest/features ·
https://docs.rs/crate/sqlx/latest/features · https://docs.rs/crate/sea-orm/latest/features · https://bevy.org/news/bevy-0-18/ ·
https://docs.rs/crate/cargo-leptos/0.1.6 · https://rust-lang.github.io/rfcs/3692-feature-unification.html

**Implication for Loco:** use a small number of use-case features. A database backend axis (`postgres`, `sqlite`; additive, so both
are allowed) plus a handful of subsystem features for heavy optional deps that a real app decides on (e.g. Redis queue, S3 or cloud storage,
mailer with SMTP). `loco new` writes the chosen set. Defaults should equal "a typical new app". Bevy-style collections are only needed if the
flag count grows past about 10.

---

## Ranked shortlist for Loco

Expected gains are for the "add a column to one model" (now ~10 s) and "comment edit" (now ~4 s) loops on x86_64 Linux.

### (a) Ship as defaults in generated apps / the framework
1. **Restructure `#[model]` output so adding a column adds no trait impls** (one generic `Col<M,T,IDX>` in loco-orm with blanket
   impls, per-column associated consts, one `impl Model for X` with a const column table, and no per-column `From`/`Debug`/operator impls). This targets the actual
   cause (§9). The expected column-add cost is about the same as a body edit: plausibly **10 s to about 2 s** (SeaORM parity is the evidence that it's
   achievable: its columns are enum variants, not new types). Stable, all platforms. **Highest priority.**
2. **Shrink macro output volume** (logic in generic library code, emit data not code; measure with `-Zmacro-stats`). This cuts the
   fixed per-build re-expansion and hash cost on *every* edit: **comment edit 4 s to closer to 1.5-2 s**. Stable.
3. **Profile defaults in `loco new` Cargo.toml**: `debug = "line-tables-only"` (app), `debug = false` for `package."*"`, plus a
   `[profile.debugging]` that inherits dev with `debug = true`. **About 5-15% of incremental, more of link time, and a smaller target dir.** Stable, all OSes.
4. **`#[diagnostic::on_unimplemented]` + `#[diagnostic::do_not_recommend]`** on ORM traits and blanket impls, so generic
   column types still produce Rails-friendly errors. Stable (1.78 / 1.85). This prevents the DX regression from item 1.
5. **Editor settings in the template**: rust-analyzer `cargo.targetDir = true` so RA never blocks `cargo loco start`.
   This removes multi-second "Blocking waiting for file lock" stalls. Stable, costs disk.
6. **`cargo loco start --watch` with socket handoff** (watchexec-style restart plus `listenfd`/`systemfd` semantics): no dropped
   requests and no manual restart. It's a robust loop, not a compile-time gain.

### (b) Opt-in (documented, `loco doctor` hints, or commented-out `.cargo/config.toml` à la Bevy)
1. mold / wild on Linux (**link-only, ~0.1-0.5 s** per edit given rust-lld is already default). rust-lld on Windows and aarch64 Linux.
2. `codegen-units = 16` for the app (Zed saw about 25%). Measure on a Loco app before promoting it to a default.
3. `[profile.dev.package."*"] opt-level = 1..3` for faster tests and runtime (password hashing). It costs clean build time only.
4. Nightly section: `-Zthreads=8` (the **only** lever on typeck/borrowck today; about 20-45% of frontend time per secondary reports),
   Cranelift for the app crate (about 5-15% of codegen), `-Zcache-proc-macros` (derives only, so it doesn't help an attribute `#[model]`).
5. `split-debuginfo = "unpacked"` on Linux (modest link gain).
6. Workspace layout with a `models` crate for large apps (helps controller and comment edits once item (a)1 is done).
7. Global `build.build-dir` in `~/.cargo/config.toml` to share deps across apps (clean-build win only).

### (c) Avoid
1. **Per-column marker types with their own trait impls** (the current design). This is the root cause of the 10 s.
2. **Framework dylib (Bevy `dynamic_linking`)**: link-only gain (< 0.5 s with lld or ld-prime), Windows export-limit pain, must not ship.
3. **subsecond / cargo-hot as the default loop**: doesn't support struct layout changes (exactly the model edit), only patches the
   tip crate (Loco is lib + bin), experimental, and needs `dx`.
4. **Requiring nightly** (`rust-toolchain.toml = nightly`) in generated apps: it breaks the "stable Rust" promise and CI.
5. **sccache for local dev**: no incremental caching, no edit-loop gain.
6. **watt or precompiled macro binaries**: only affects macro-crate compile (clean build), and it has an ecosystem trust history (serde_derive 2023).
7. **Fine-grained or mutually exclusive feature flags** (tokio-style empty defaults, Leptos-style exclusive modes, SeaORM-style
   mandatory runtime picks) for an app framework.
