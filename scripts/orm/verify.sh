#!/usr/bin/env bash
# verify.sh N — the verification tiers of PLAN §4.4 / §6, recorded in
# research/orm-eval/state/verify/N/. Every cargo call goes through cargo.sh.
# A tier runs only if every earlier tier passed. V5 is the gate tier.
#
#   V0  static: rustfmt --check, layers.py, oracle_lint.py, manifest.py lint, scope.py --check, ui_probe_lint.py,
#       banned.sh, guide_cov.py (reported only), sha256sum -c oracle/TRACES.sha256
#   V1  cargo check (json) of the three crates -> check.json, bucket.py
#   V2  clippy (CI flags; runtime crates also deny panic/unwrap/expect/todo/unimplemented)
#   V3  cargo test --all-targets (proofs, brief, ui) for loco-orm and -macros; conformance on sqlite and sqlite-rev,
#       then ORACLE_PERTURB=1 -> perturb.txt
#   V4  the same tests with ORM_PG_URL set, plus conformance on Postgres
#   V5  guide_cov.py check, mutants.sh, api_scan, 3x repeat, loco-rs suites,
#       eval.sh, and round.sh when STATE.json maturity.phase is M3
# Afterwards: features.py -> features.json, summary.json {tiers, repeat_identical, mutation}.
# A full numbered run (through V5, no --shard/--only) then runs loco-orm-bench/run.sh into verify/N
# and kpi.py, which rewrites state/KPI.md and appends kpi-history.jsonl (ORM_VERIFY_BENCH=0: no bench).
# Before kpi.py it runs the corpus app axis, kpi12_apps, into verify/N/kpi12-apps.txt (ORM_VERIFY_KPI_APPS=0: not).
#
#   verify.sh unit [--through V4]  a unit's check before handing back: not recorded, output in
#                                  target/unit-verify/ of the checkout the script lives in
#   verify.sh N [--through V3]     stop after the named tier (default V5)
#   verify.sh N --through V4 --shard i/n   D133: V0-V1 as usual, but V3/V4 run only the i-th of n
#                                  deterministic slices of the test binaries (longest-processing-
#                                  time split on test-file count, ties by name), into verify/N.shard-i/.
#                                  Run the n shards anywhere (separate checkouts of the same commit), copy
#                                  the N.shard-* dirs back, then `verify_merge.sh N n` builds verify/N/.
#                                  Needs --through V3 or V4; V5 is never sharded.
#   verify.sh unit --through V4 --only bin1,bin2   D133: V0, V1 and only those test binaries in V3/V4
#                                  (`bin` or `pkg/bin`; `lib` = a crate's unit tests, `doc` = conformance
#                                  doctests; e.g. querying,proof_pa,loco-orm/ui). Works with N too.
#   ORM_TEST_TIMEOUT_SECS=300      every conformance test aborts the process with an
#                                  `ORM_TEST_TIMEOUT: test <id> ...` line if it runs longer (0 = off)
#   verify.sh N --strict           rustfmt and clippy fail their tier. Without it (the default
#                                  until hardening, D94) rustfmt is reported in fmt.log
#                                  without failing V0, and clippy (V2) is skipped.
#   ORM_KEEP_GOING=1               D1970: a failing V2-V4 tier no longer stops the run; later tiers still
#                                  run and the summary marks each tier pass/fail (V0/V1 failures still stop).
#   verify.sh --help
#
# Conformance runs also write ORACLE_REPORT jsonl (oracle-conformance-*.jsonl,
# oracle-perturb.jsonl), which kpi.py reads to keep skip-only tests out of the passes.
# UNVERIFIED (not run when written): the rustdoc-json invocation, and
# the output formats of mutants.sh / eval.sh / round.sh, which do not exist yet.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
E="$L/research/orm-eval"
CARGO="$HERE/cargo.sh"
PY="python3 -I"

case "${1:-}" in ''|-h|--help) sed -n '2,39p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; esac
N="$1"; shift
THROUGH=V5
STRICT=0
SHARD=""
ONLY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --through) THROUGH="${2:?--through needs a tier}"; shift 2 ;;
    --strict) STRICT=1; shift ;;
    --shard) SHARD="${2:?--shard needs i/n}"; shift 2 ;;
    --only) ONLY="${2:?--only needs bin1,bin2}"; shift 2 ;;
    *) echo "verify.sh: unknown argument $1" >&2; exit 2 ;;
  esac
done
SHARD_I=0; SHARD_N=0
if [ -n "$SHARD" ]; then
  [[ "$SHARD" =~ ^([0-9]+)/([0-9]+)$ ]] || { echo "verify.sh: --shard wants i/n, e.g. 1/2" >&2; exit 2; }
  SHARD_I=${BASH_REMATCH[1]}; SHARD_N=${BASH_REMATCH[2]}
  { [ "$SHARD_I" -ge 1 ] && [ "$SHARD_I" -le "$SHARD_N" ]; } || { echo "verify.sh: --shard i/n needs 1 <= i <= n" >&2; exit 2; }
  [ "$N" = unit ] && { echo "verify.sh: --shard is for numbered runs; units use --only" >&2; exit 2; }
  case "$THROUGH" in V3|V4) ;; *) echo "verify.sh: --shard needs --through V3 or V4 (V5 is not sharded)" >&2; exit 2 ;; esac
  [ -n "$ONLY" ] && { echo "verify.sh: --shard and --only are exclusive" >&2; exit 2; }
fi
if [ "$N" = unit ]; then
  # A unit's pre-handback check: same tiers, unrecorded, in the worktree's own target dir.
  FINAL="$L/target/unit-verify"; rm -rf "$FINAL" "$FINAL.running"
else
  [[ "$N" =~ ^[0-9]+$ ]] || { echo "verify.sh: N must be a number or 'unit'" >&2; exit 2; }
  FINAL="$E/state/verify/$N"
  [ -n "$SHARD" ] && FINAL="$E/state/verify/$N.shard-$SHARD_I"
fi
# Written to an ignored N.running/ and moved into place on exit, so a run in
# progress never leaves the tree dirty and a committed verify/N is always complete.
D="$FINAL.running"
[ -e "$FINAL" ] && { echo "verify.sh: $FINAL exists; verify runs are never overwritten" >&2; exit 2; }
[ -e "$D" ] && { echo "verify.sh: $D exists (another run, or a crashed one: remove it)" >&2; exit 2; }
mkdir -p "$D"
git -C "$L" rev-parse HEAD >"$D/HEAD"
# P1 (process review): a run that reaches V3 gets its own PostgreSQL database, created here and
# dropped on exit, so nothing a test leaves behind (tables, extensions, schemas, types, sequence
# state) can reach a later run, as precheck.sh does with orm_precheck (D391). The run's
# ORM_PG_URL points at it; pg_isolate.sh and corpus_diff.py derive their own databases from it as
# before. ORM_VERIFY_SHARED_DB=1 keeps the old behaviour (the URL as given).
PG_FRESH=""; PG_ROOT=""; PG_Q=""
pg_drop_fresh() {
  [ -n "$PG_FRESH" ] && psql "$PG_ROOT/postgres$PG_Q" -qAtc "DROP DATABASE IF EXISTS \"$PG_FRESH\" WITH (FORCE)" >/dev/null 2>&1
  return 0
}
on_exit() { pg_drop_fresh; [ -e "$D" ] && mv "$D" "$FINAL"; return 0; }
trap on_exit EXIT
cd "$L" || exit 2
case "$THROUGH" in V0|V1|V2) ;; *)
  if [ -n "${ORM_PG_URL:-}" ] && [ "${ORM_VERIFY_SHARED_DB:-0}" != 1 ] && command -v psql >/dev/null; then
    # A container restart stops the cluster: start it once, up front, instead of failing in V3.
    if command -v pg_isready >/dev/null && ! pg_isready -q -d "$ORM_PG_URL"; then
      command -v pg_ctlcluster >/dev/null && pg_ctlcluster 16 main start >/dev/null 2>&1 && sleep 2
    fi
    PG_ADMIN="${ORM_PG_URL%%\?*}"; [ "$PG_ADMIN" != "$ORM_PG_URL" ] && PG_Q="?${ORM_PG_URL#*\?}"
    PG_ROOT="${PG_ADMIN%/*}"; PG_FRESH="orm_verify_${N}_$$"
    if psql "$PG_ROOT/postgres$PG_Q" -qAtc "CREATE DATABASE \"$PG_FRESH\"" >/dev/null 2>&1; then
      export ORM_PG_URL="$PG_ROOT/$PG_FRESH$PG_Q"
      echo "PostgreSQL: fresh database $PG_FRESH (dropped at exit)"
    else
      PG_FRESH=""
      echo "verify.sh: cannot create a fresh database on $PG_ROOT (server down? role lacks CREATEDB?)." >&2
      echo "           pg_ctlcluster 16 main start, or ORM_VERIFY_SHARED_DB=1 to use $ORM_PG_URL as before" >&2
      exit 2
    fi
  fi ;;
esac

CRATES=(loco-orm loco-orm-macros loco-orm-conformance loco-orm-conformance-core loco-orm-conformance-ar1 loco-orm-conformance-ar2 loco-orm-conformance-ar3 loco-orm-conformance-ar4)  # D268: the conformance lib is a chain of crates
RUNTIME=(loco-orm loco-orm-macros)
CI_LINTS=(-D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms)
RUNTIME_LINTS=(-D clippy::panic -D clippy::unwrap_used -D clippy::expect_used -D clippy::todo -D clippy::unimplemented)
TIERS=()
CONF=loco-orm-conformance

# have_conf: is the conformance crate built? It is first built in phase 2, so while STATE.json
# says phase == "1" its absence is a printed SKIP (return 1); in any later phase it is a failure.
have_conf() {
  [ -f "$L/$CONF/Cargo.toml" ] && return 0
  if python3 -I -c 'import json,sys; sys.exit(0 if str(json.load(open(sys.argv[1])).get("phase"))=="1" else 1)' "$E/state/STATE.json"; then
    echo "  SKIP (crate not built: phase 1)"
    return 1
  fi
  echo "  $CONF has no Cargo.toml and phase is not 1" >&2
  return 2
}
# conf_or_skip: 0 = run the conformance step, 1 = skipped (phase 1); fails the tier otherwise.
conf_or_skip() { have_conf; local r=$?; [ $r -eq 2 ] && FAILED=1; return $r; }
FAILED=0

# PLAN: the "pkg/bin" test binaries this run executes in V3/V4 (D133), or FILTER=0 for all of them.
# Units are a crate's lib, its tests/*.rs and tests/*/main.rs, and conformance's doctests (`doc`).
FILTER=0; PLAN=""
if [ -n "$SHARD" ] || [ -n "$ONLY" ]; then
  FILTER=1
  PLAN="$($PY - "$L" "$SHARD_I" "$SHARD_N" "$ONLY" <<'PYEOF'
import os, sys
root, si, sn, only = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
units = {}  # "pkg/bin" -> weight (test files; conformance runs 3x: sqlite, sqlite-rev, perturb)
for pkg in ("loco-orm", "loco-orm-macros", "loco-orm-conformance", "loco-orm-conformance-core"):
    base, mult = os.path.join(root, pkg), (3 if pkg.endswith("conformance") else 1)
    if pkg.endswith("-core"):  # D268: the harness crate; its lib holds the unit tests
        base = os.path.join(root, "loco-orm-conformance", "crates", "core")
        mult = 3
    if os.path.exists(os.path.join(base, "src", "lib.rs")):
        units[f"{pkg}/lib"] = mult
    if pkg.endswith("conformance"):
        units[f"{pkg}/doc"] = mult
    t = os.path.join(base, "tests")
    for e in sorted(os.listdir(t)) if os.path.isdir(t) else []:
        p = os.path.join(t, e)
        if e.endswith(".rs") and os.path.isfile(p):
            units[f"{pkg}/{e[:-3]}"] = mult
        elif os.path.isfile(os.path.join(p, "main.rs")):
            n = sum(f.endswith(".rs") for _, _, fs in os.walk(p) for f in fs)
            units[f"{pkg}/{e}"] = mult * max(n, 1)
if only:
    chosen = set()
    for want in filter(None, only.split(",")):
        hit = [u for u in units if u == want or u.split("/", 1)[1] == want]
        if not hit:
            sys.exit(f"verify.sh: --only {want}: no such test binary; known: " + " ".join(sorted(u.split('/',1)[1] for u in units)))
        chosen.update(hit)
else:  # longest-processing-time: heaviest unit first onto the lightest shard, ties by name
    load = [0] * sn
    mine = set()
    for u in sorted(units, key=lambda u: (-units[u], u)):
        k = min(range(sn), key=lambda j: (load[j], j))
        load[k] += units[u]
        if k == si - 1:
            mine.add(u)
    chosen = mine
print("\n".join(sorted(chosen)))
PYEOF
)" || exit 2
  [ -n "$ONLY" ] || echo "shard $SHARD_I/$SHARD_N runs: $(echo $PLAN)"
  [ -n "$ONLY" ] && echo "only: $(echo $PLAN)"
fi

# cargo_test ARGS...: `cargo test ARGS...`, or `cargo nextest run` when cargo-nextest is installed and the run is a plain one
# (no doctests, no libtest argument but --test-threads=N, no ORACLE_REPORT: the conformance harness writes its report per process).
# nextest's libtest-json output is turned back into libtest text by nextest_libtest.py, so the report files keep their format.
# ORM_NEXTEST=0 forces `cargo test`; ORM_NEXTEST_PKGS lists the packages that may use nextest (none by default).
cargo_test() {
  local plain=1 a seen_sep=0 args=() threads=()
  command -v cargo-nextest >/dev/null 2>&1 || plain=0
  [ "${ORM_NEXTEST:-1}" != 0 ] || plain=0
  # nextest runs one process per test: a test that serializes with an in-process static Mutex is no longer serialized (verify 147,
  # be_fault_telemetry). Only the packages named in ORM_NEXTEST_PKGS (space separated; none by default) use it until those tests are audited.
  local pkg=""
  for a in "$@"; do [ "$pkg" = "?" ] && { pkg="$a"; break; }; [ "$a" = -p ] && pkg="?"; done
  case " ${ORM_NEXTEST_PKGS:-} " in *" $pkg "*) ;; *) plain=0 ;; esac
  [ -z "${ORACLE_REPORT:-}" ] || plain=0
  for a in "$@"; do
    if [ $seen_sep -eq 1 ]; then
      case "$a" in --test-threads=*) threads=(--test-threads "${a#--test-threads=}") ;; *) plain=0 ;; esac
    else
      case "$a" in
        --) seen_sep=1 ;;
        --doc) plain=0 ;;
        --all-targets) ;;
        *) args+=("$a") ;;
      esac
    fi
  done
  if [ $plain -eq 0 ]; then "$CARGO" test "$@"; return; fi
  NEXTEST_EXPERIMENTAL_LIBTEST_JSON=1 "$CARGO" nextest run "${args[@]}" ${threads[@]+"${threads[@]}"} --message-format libtest-json 2>&1 \
    | $PY "$HERE/nextest_libtest.py"
  local rc=("${PIPESTATUS[@]}")
  [ "${rc[0]}" -eq 0 ] && [ "${rc[1]}" -eq 0 ]
}

# run_pkg PKG OUT ALLSEL [CARGO FLAGS...] [-- LIBTEST ARGS...]: `cargo test -p PKG` into OUT. Unfiltered
# it uses ALLSEL (e.g. --all-targets); under --shard/--only only the planned binaries of PKG.
run_pkg() {
  local pkg="$1" out="$2" allsel="$3"; shift 3
  local cf=() lt=() ltsep=()
  while [ $# -gt 0 ] && [ "$1" != -- ]; do cf+=("$1"); shift; done
  if [ "${1:-}" = -- ]; then ltsep=(--); shift; lt=("$@"); fi
  local rc=0
  if [ $FILTER -eq 0 ]; then
    cargo_test -p "$pkg" ${allsel:+"$allsel"} ${cf[@]+"${cf[@]}"} ${ltsep[@]+"${ltsep[@]}"} ${lt[@]+"${lt[@]}"} >"$out" 2>&1 || rc=1
    return $rc
  fi
  local sel=() doc=0 u b
  for u in $PLAN; do
    [ "${u%%/*}" = "$pkg" ] || continue
    b="${u#*/}"
    case "$b" in lib) sel+=(--lib) ;; doc) doc=1 ;; *) sel+=(--test "$b") ;; esac
  done
  # D418: a doc-only run (allsel --doc, e.g. the guide doctests) keeps only the planned doctests;
  # otherwise the planned test binaries would run again under its features (ui under `guide`).
  [ "$allsel" = --doc ] && sel=()
  [ ${#sel[@]} -eq 0 ] && [ $doc -eq 0 ] && return 0  # nothing of this crate in this slice
  : >"$out"
  if [ ${#sel[@]} -gt 0 ]; then
    cargo_test -p "$pkg" "${sel[@]}" ${cf[@]+"${cf[@]}"} ${ltsep[@]+"${ltsep[@]}"} ${lt[@]+"${lt[@]}"} >>"$out" 2>&1 || rc=1
  fi
  if [ $doc -eq 1 ] && [ "${PREBUILD:-0}" -eq 0 ]; then
    "$CARGO" test -p "$pkg" --doc ${cf[@]+"${cf[@]}"} ${ltsep[@]+"${ltsep[@]}"} ${lt[@]+"${lt[@]}"} >>"$out" 2>&1 || rc=1
  fi
  return $rc
}

# timeouts: the conformance watchdog (ORM_TEST_TIMEOUT_SECS) aborts a binary with this marker line.
note_timeouts() { grep -h '^ORM_TEST_TIMEOUT' "$@" 2>/dev/null | sort -u | sed 's/^/  /'; return 0; }

step() {  # step NAME CMD...: run, log to $D/NAME.log, return its status
  local name="$1"; shift
  echo "  - $name"
  "$@" >"$D/$name.log" 2>&1
  local rc=$?
  [ $rc -eq 0 ] || echo "    FAILED ($rc), see $D/$name.log"
  return $rc
}

conformance() {  # conformance DIALECT [VARIANT]: libtest output -> tests-conformance-...txt
  local out="$D/tests-conformance-$1${2:+-$2}.txt"
  have_conf >&2; local r=$?; [ $r -eq 1 ] && return 0; [ $r -eq 2 ] && return 1
  # --no-fail-fast: one failing binary must not hide the results of the others (KPI 1/2 count them).
  local rc=0 ui=""
  # D258: trybuild probes are compile-time; only the plain sqlite run compiles them (ormlib.py
  # gives their results to the other runs of the suite).
  { [ -n "${2:-}" ] || [ "$1" != sqlite ]; } && ui=1
  ORM_UI_SKIP="$ui" ORACLE_REPORT="$D/oracle-conformance-$1${2:+-$2}.jsonl" ORM_DIALECT="$1" \
    run_pkg loco-orm-conformance "$out" "" --all-features --no-fail-fast -- --test-threads=1 || rc=1
  # D268: the harness unit tests (formerly the facade's --lib) live in the core crate.
  ORM_UI_SKIP="$ui" ORM_DIALECT="$1" run_pkg loco-orm-conformance-core "$out.core" "" --all-features --no-fail-fast -- --test-threads=1 || rc=1
  [ -f "$out.core" ] && cat "$out.core" >>"$out" && rm -f "$out.core"
  note_timeouts "$out"
  return $rc
}

v0() {
  local rc=0
  local fmt_crates=("${RUNTIME[@]}")
  if conf_or_skip; then fmt_crates=("${CRATES[@]}"); fi
  [ $FAILED -eq 0 ] || rc=1
  if [ $STRICT -eq 1 ]; then
    step fmt "$CARGO" fmt --check "${fmt_crates[@]/#/-p}" || rc=1
  else
    step fmt "$CARGO" fmt --check "${fmt_crates[@]/#/-p}" || echo "  fmt: not clean (reported only; --strict enforces)"
  fi
  step layers sh -c "$PY '$HERE/layers.py' >'$D/layers.txt'" || rc=1
  if conf_or_skip; then step oracle_lint $PY "$HERE/oracle_lint.py" || rc=1; fi
  [ $FAILED -eq 0 ] || rc=1
  step manifest_lint $PY "$HERE/manifest.py" lint || rc=1
  step scope_doc $PY "$HERE/scope.py" --check || rc=1
  step ui_probe_lint $PY "$HERE/ui_probe_lint.py" || rc=1
  step banned sh -c "'$HERE/banned.sh' >'$D/banned.txt'" || rc=1
  # Guide chapters are finished per area at the G3 exits (PLAN §2), so V0 only reports
  # coverage while waves are still building it; the gate tier V5 enforces it.
  $PY "$HERE/guide_cov.py" check --json "$D/guide_cov.json" >"$D/guide_cov.log" 2>&1
  echo "  - guide_cov: reported, gated in V5 -- $(tail -1 "$D/guide_cov.log")"
  step traces sh -c "cd '$L/loco-orm-conformance/oracle' && sha256sum -c TRACES.sha256" || rc=1
  return $rc
}

v1() {
  local crates=("${RUNTIME[@]}")
  if conf_or_skip; then crates=("${CRATES[@]}"); fi
  [ $FAILED -eq 0 ] || return 1
  "$CARGO" check "${crates[@]/#/-p}" --all-features --tests --message-format=json >"$D/check.json" 2>"$D/check.stderr"
  local rc=$?
  $PY "$HERE/bucket.py" "$D/check.json" --json "$D/buckets.json" >"$D/buckets.txt" || rc=1
  cat "$D/buckets.txt"
  return $rc
}

v2() {
  local rc=0
  # Until hardening (D94) clippy does not run at all: V1's cargo check catches compile errors.
  [ $STRICT -eq 1 ] || { echo "  clippy: skipped (--strict runs it)"; echo "skipped (not --strict)" >"$D/clippy.txt"; return 0; }
  # Each step sets rc on its own: a trailing `if` returning 0 must not mask a clippy failure.
  "$CARGO" clippy "${RUNTIME[@]/#/-p}" --all-features --all-targets -- "${CI_LINTS[@]}" "${RUNTIME_LINTS[@]}" \
    >"$D/clippy.txt" 2>&1 || rc=1
  if have_conf 2>/dev/null; then
    "$CARGO" clippy -p loco-orm-conformance -p loco-orm-conformance-core -p loco-orm-conformance-ar1 -p loco-orm-conformance-ar2 -p loco-orm-conformance-ar3 -p loco-orm-conformance-ar4 --all-features --all-targets -- "${CI_LINTS[@]}" \
      >>"$D/clippy.txt" 2>&1 || rc=1
  fi
  grep -q '^error' "$D/clippy.txt" && rc=1
  grep -c '^error' "$D/clippy.txt" | sed 's/^/  clippy errors: /'
  return $rc
}

# D155: V3/V4 run their independent test processes concurrently (each conformance run is its own
# process with its own in-memory / per-pid database; the ORACLE_REPORT and output files are per run).
# cargo.sh serialises cargo with a flock held for the whole call, so every test binary is built first
# under the lock (prebuild: `cargo test --no-run`, same selectors, so the runs are no-op builds) and
# the runs then go through cargo.sh with ORM_CARGO_NOLOCK=1. ORM_VERIFY_JOBS=1 restores serial order.
NPROC=$(nproc 2>/dev/null || echo 4)
JOBS_MAX="${ORM_VERIFY_JOBS:-$(( NPROC < 4 ? NPROC : 4 ))}"
# The parallel phase runs its tests without cargo.sh's lock (ORM_CARGO_NOLOCK=1), so it takes that
# same lock itself for the whole phase: as before D155, no other worktree's tests (which share the
# orm_test database and fixed schema names) can run while a tier's tests run. D155 review fix.
LOCKFILE=/home/user/loco/target/.orm.lock
hold_lock() { mkdir -p "$(dirname "$LOCKFILE")"; exec 9>"$LOCKFILE"; flock 9; export ORM_CARGO_NOLOCK=1; }
drop_lock() { unset ORM_CARGO_NOLOCK; flock -u 9; exec 9>&-; }
PIDS=()
bg() {
  if [ "$JOBS_MAX" -le 1 ]; then "$@"; PIDS+=("$?"); return 0; fi
  "$@" &
  PIDS+=("p$!")
}
waitall() {  # 0 if every job passed
  local rc=0 p
  for p in ${PIDS[@]+"${PIDS[@]}"}; do
    if [ "${p#p}" != "$p" ]; then wait "${p#p}" || rc=1; else [ "$p" -eq 0 ] || rc=1; fi
  done
  PIDS=()
  return $rc
}
prebuild() {  # prebuild TIER: build every test binary of the tier under the cargo lock
  local rc=0
  PREBUILD=1
  run_pkg loco-orm "$D/$1-build-loco-orm.log" --all-targets --no-run || rc=1
  run_pkg loco-orm-macros "$D/$1-build-loco-orm-macros.log" --all-targets --no-run || rc=1
  if conf_or_skip; then run_pkg loco-orm-conformance "$D/$1-build-conformance.log" "" --all-features --no-run || rc=1; fi
  PREBUILD=0
  [ $rc -eq 0 ] && return 0
  echo "  test build FAILED, see $D/$1-build-*.log"
  return 1
}
# D1423: V4's loco-orm tests ran serially (435 s) because the binaries share one Postgres database.
# With FILTER=0, ORM_VERIFY_PG_UNIT_JOBS>1 (default 2) and loco-orm/tools/pg_isolate.sh present, each
# prebuilt test binary instead runs in its own database (pg_isolate.sh creates and drops it), JOBS at
# a time (parallel-3 measured 140 s). The binaries come from `cargo test --all-targets --no-run
# --message-format=json` (a no-op build after prebuild). Each runs from the loco-orm dir with
# CARGO_MANIFEST_DIR and ORM_UI_SKIP=1, as cargo would run it. The outputs are joined in path order
# into the same tests-loco-orm-postgres.txt, each section opened by a cargo-style `     Running <bin>`
# line before its libtest output, so ormlib.parse_libtest (`test X ... ok`), kpi.py and
# perturb_aborts see what they saw before. Any failing binary fails the step. Otherwise (FILTER=1,
# JOBS<=1, no pg_isolate.sh on this branch) unit_tests keeps the single serial `cargo test`.
# loco-orm's integration tests are a few suite binaries (tests/suite_*/main.rs) whose modules were
# separate binaries. loco-orm/tools/test_units.sh splits each suite into one run per module
# (`EXE module::`, after checking that the filters cover every test exactly once), so every module still
# runs in its own process and, on Postgres, its own database. The SQLite run uses the same runner
# without pg_isolate.sh, ORM_VERIFY_UNIT_JOBS at a time (default 1: serial, as `cargo test` ran the
# binaries); its trybuild `ui` binary runs through `cargo test --test ui`, which it needs.
# A section header names the unit: `     Running <bin> (<module>::)`.
loco_orm_units() {  # loco_orm_units OUT JOBS DIALECT UI
  local out="$1" jobs="$2" dialect="$3" ui="$4" tmp="$D/units-$3" iso=""
  [ "$dialect" = postgres ] && iso="$L/loco-orm/tools/pg_isolate.sh"
  rm -rf "$tmp"; mkdir -p "$tmp"
  "$CARGO" test -p loco-orm --all-targets --no-run --message-format=json 2>"$tmp/list.err" \
    | $PY -c '
import sys, json
for l in sys.stdin:
    try: m = json.loads(l)
    except Exception: continue
    if m.get("executable") and m.get("profile", {}).get("test"): print(m["executable"])' \
    | sort -u >"$tmp/bins.txt"
  if [ ! -s "$tmp/bins.txt" ]; then
    { echo "loco_orm_units: no loco-orm test binaries listed"; cat "$tmp/list.err"; } >"$out"
    return 1
  fi
  local rc=0
  # shellcheck disable=SC2046
  bash "$L/loco-orm/tools/test_units.sh" --check $(cat "$tmp/bins.txt") >"$tmp/units.tsv" 2>"$tmp/units.err" || rc=1
  # No trailing blank when FILTER is empty: xargs -L joins a line ending in a blank with the next one.
  awk -F'\t' '{ printf "%04d %s%s\n", NR, $1, ($2 == "" ? "" : " " $2) }' "$tmp/units.tsv" >"$tmp/units.txt"
  unit_one() {  # unit_one ID EXE [FILTER]: one unit (UNIT_* from the environment); its rc goes to ID.rc
    local id="$1" exe="$2" filter="${3:-}" t="$UNIT_TMP" iso="$UNIT_ISO" dir="$UNIT_DIR" ui="$UNIT_UI" cargo="$UNIT_CARGO"
    local n; n="$(basename "$exe")"
    if [ -z "$iso" ] && [ "${n%-*}" = ui ]; then
      ( cd "$dir" && ORM_UI_SKIP="$ui" "$cargo" test -q -p loco-orm --test ui ) >"$t/$id.out" 2>&1
    elif [ -n "$iso" ]; then
      ( cd "$dir" && ORM_UI_SKIP=1 CARGO_MANIFEST_DIR="$dir" bash "$iso" "$exe" ${filter:+"$filter"} ) >"$t/$id.out" 2>&1
    else
      ( cd "$dir" && ORM_UI_SKIP="$ui" CARGO_MANIFEST_DIR="$dir" "$exe" ${filter:+"$filter"} ) >"$t/$id.out" 2>&1
    fi
    echo $? >"$t/$id.rc"
  }
  export -f unit_one
  # D3800: the binaries run outside cargo, so .cargo/config.toml [env] does not reach them. Without its
  # RUST_MIN_STACK, grp_aw_correlate and grp_in_m overflowed the stack on PG (verify 148: 438 tests unreported).
  local stack; stack="$(sed -n 's/^RUST_MIN_STACK *= *"\([0-9]*\)".*/\1/p' "$L/.cargo/config.toml")"
  [ -n "${RUST_MIN_STACK:-}" ] || [ -z "$stack" ] || export RUST_MIN_STACK="$stack"
  # shellcheck disable=SC2016
  UNIT_TMP="$tmp" UNIT_ISO="$iso" UNIT_DIR="$L/loco-orm" UNIT_UI="$ui" UNIT_CARGO="$CARGO" \
    xargs -a "$tmp/units.txt" -L 1 -P "$jobs" bash -c 'unit_one "$@"' _
  local id exe f r
  : >"$out"
  cat "$tmp/units.err" >>"$out"
  while read -r id exe f; do
    printf '     Running %s%s\n' "$exe" "${f:+ ($f)}" >>"$out"
    cat "$tmp/$id.out" >>"$out" 2>/dev/null
    r="$(cat "$tmp/$id.rc" 2>/dev/null || echo 1)"
    [ "$r" = 0 ] || { rc=1; echo "loco_orm_units: $(basename "$exe") ${f} exited $r" >>"$out"; }
  done <"$tmp/units.txt"
  rm -rf "$tmp"
  return $rc
}
unit_tests() {  # unit_tests DIALECT MACROS-SUFFIX: the runtime crates' own tests
  local rc=0
  local ui=""; [ "$1" = sqlite ] || ui=1  # D258: trybuild once, in the sqlite run
  local pgjobs="${ORM_VERIFY_PG_UNIT_JOBS:-2}"
  if [ $FILTER -eq 0 ] && [ -f "$L/loco-orm/tools/test_units.sh" ] && [ "$1" = sqlite ]; then
    loco_orm_units "$D/tests-loco-orm-$1.txt" "${ORM_VERIFY_UNIT_JOBS:-1}" sqlite "$ui" || rc=1
  elif [ "$1" = postgres ] && [ $FILTER -eq 0 ] && [ "$pgjobs" -gt 1 ] 2>/dev/null && [ -f "$L/loco-orm/tools/pg_isolate.sh" ]; then
    loco_orm_units "$D/tests-loco-orm-$1.txt" "$pgjobs" postgres 1 || rc=1
  else
    ORM_UI_SKIP="$ui" run_pkg loco-orm "$D/tests-loco-orm-$1.txt" --all-targets || rc=1
  fi
  run_pkg loco-orm-macros "$D/tests-loco-orm-macros$2.txt" --all-targets || rc=1
  # D161: the guide pages compile and run as doctests against guide::bookstore (feature `guide`).
  [ "$1" = sqlite ] && { run_pkg loco-orm "$D/tests-loco-orm-guide.txt" --doc --features guide || rc=1; }
  return $rc
}
conformance_rev() { ORM_REVERSE_UNORDERED_SELECTS=1 conformance sqlite rev; }
# D428: a perturbed binary that aborts (signal, timeout kill, compile error) leaves no `test result:`
# line, so kpi.py never sees its tests and they were silently counted as rejected. Print one line per
# such binary.
perturb_aborts() {
  awk '
    /^     Running /{ if (cur != "" && !done) print "no test result: " cur; cur = $0; done = 0; next }
    /^test result:/{ done = 1 }
    /process didn.t exit successfully.*\(signal:/{ print "aborted: " $0 }
    /^error: could not compile/{ print $0 }
    END{ if (cur != "" && !done) print "no test result: " cur }
  ' "$1"
}
perturb() {  # Perturbed oracle: every check must fail; the outcome is scored by kpi.py, but an abort fails here.
  ORM_UI_SKIP=1 ORACLE_PERTURB=1 ORACLE_REPORT="$D/oracle-perturb.jsonl" ORM_DIALECT=sqlite \
    run_pkg loco-orm-conformance "$D/perturb.txt" "" --all-features --no-fail-fast -- --test-threads=1 || true
  note_timeouts "$D/perturb.txt"
  local bad
  bad="$(perturb_aborts "$D/perturb.txt")"
  if [ -n "$bad" ]; then
    echo "  perturbation run aborted; its tests were not scored (see $D/perturb.txt):"
    printf '%s\n' "$bad" | cut -c1-200 | sed 's/^/    /'
    return 1
  fi
  return 0
}

v3() {  # proofs proof_pa..pg, brief and the trybuild `ui` target are all test targets of loco-orm
  local rc=0
  # With ORM_PG_URL set, loco-orm's own tests also run on Postgres in V3; a stopped server shows up
  # as scattered PoolTimeouts, so say it once, up front (pg_ctlcluster 16 main start).
  if [ -n "${ORM_PG_URL:-}" ] && command -v pg_isready >/dev/null && ! pg_isready -q -d "$ORM_PG_URL"; then
    # A container restart stops the local cluster; start it once before giving up.
    command -v pg_ctlcluster >/dev/null && pg_ctlcluster 16 main start >/dev/null 2>&1 && sleep 2
    pg_isready -q -d "$ORM_PG_URL" || { echo "  PostgreSQL at ORM_PG_URL is not accepting connections (pg_ctlcluster 16 main start)"; return 1; }
  fi
  prebuild v3 || return 1
  hold_lock
  bg unit_tests sqlite ""
  if conf_or_skip; then
    bg conformance sqlite
    bg conformance_rev
    bg perturb
  fi
  [ $FAILED -eq 0 ] || rc=1
  waitall || rc=1
  drop_lock
  return $rc
}

# D1814: the Postgres conformance run is the longest single process of a verify. With FILTER=0,
# JOBS_MAX>1, ORM_VERIFY_PG_CONF_JOBS>1 (default 4) and loco-orm/tools/pg_isolate.sh present, every
# conformance test binary (loco-orm-conformance and loco-orm-conformance-core, from `cargo test
# --all-features --no-run --message-format=json`) runs in its own private database through
# pg_isolate.sh, ORM_VERIFY_PG_CONF_JOBS at a time under xargs -P, heaviest binary first (weights =
# test-file counts as in D155's split; associations, querying and migrations are the long ones).
# Measured: 135 s against 176 s for the 3-part shared-database split. Each binary runs with
# ORM_UI_SKIP=1, ORM_DIALECT=postgres, its own ORACLE_REPORT and `--test-threads=1`, from its package
# dir with CARGO_MANIFEST_DIR set, as cargo would. Outputs are joined (each opened by a cargo-style
# `     Running <bin>` line, as in pg_unit_parallel) into the usual tests-conformance-postgres.txt, the
# reports into oracle-conformance-postgres.jsonl; the doctests, which are not binaries, run once on
# the shared database. Any failing binary fails the step.
# D1816: binaries whose stem is in the shard table ORM_VERIFY_PG_SHARDS (default "associations:3
# querying:2 migrations:2") are split into N jobs, each `pg_isolate.sh tools/shard.sh BIN K N --
# --test-threads=1` (loco-orm-conformance/tools/shard.sh partitions the tests by module, every test in
# exactly one shard) with its own database, ORACLE_REPORT and output chunk, opened by
# `     Running <bin> (shard K/N)` (nothing parses that header; perturb_aborts reads another file).
# Shard jobs are queued before the other binaries. Dormant, per-binary as above, while
# loco-orm-conformance/tools/shard.sh is absent.
# Otherwise (FILTER=1, JOBS_MAX<=1, ORM_VERIFY_PG_CONF_JOBS<=1, no pg_isolate.sh on this branch)
# the code below is unchanged.
# D155: the split is ORM_VERIFY_PG_SPLIT (default 3) processes by test binary (weights = test-file
# counts, longest first); their outputs and ORACLE_REPORT files are concatenated into the usual
# single files afterwards.
pg_conf_isolated() {  # pg_conf_isolated JOBS: per-binary pg_isolate.sh run of both conformance crates
  local jobs="$1" tmp="$D/pgconf" iso="$L/loco-orm/tools/pg_isolate.sh" out="$D/tests-conformance-postgres.txt"
  rm -rf "$tmp"; mkdir -p "$tmp"
  "$CARGO" test -p loco-orm-conformance -p loco-orm-conformance-core --all-features --no-run \
    --message-format=json 2>"$tmp/list.err" \
    | $PY -c '
import sys, json, os
root, base = sys.argv[1], sys.argv[1] + "/loco-orm-conformance"
def weight(core, name):
    p = os.path.join(base + ("/crates/core" if core else ""), "tests", name)
    if os.path.isfile(os.path.join(p, "main.rs")):
        return max(sum(f.endswith(".rs") for _, _, fs in os.walk(p) for f in fs), 1)
    return 1
seen = {}
for l in sys.stdin:
    try: m = json.loads(l)
    except Exception: continue
    if not (m.get("executable") and m.get("profile", {}).get("test")): continue
    core = "/crates/core/" in m["target"]["src_path"]
    name = m["target"]["name"]
    pdir = base + "/crates/core" if core else base
    seen[m["executable"]] = (-weight(core, name), m["executable"], pdir)
for w, exe, pdir in sorted(seen.values()): print(exe, pdir, sep="\t")' "$L" \
    >"$tmp/bins.txt"
  if [ ! -s "$tmp/bins.txt" ]; then
    { echo "pg_conf_isolated: no conformance test binaries listed"; cat "$tmp/list.err"; } >"$out"
    return 1
  fi
  # D1816: jobs.txt = "NAME BIN PKGDIR K N" (K=0: whole binary); shard jobs first, when shard.sh exists.
  local shard="$L/loco-orm-conformance/tools/shard.sh" shards="${ORM_VERIFY_PG_SHARDS:-associations:3 querying:2 migrations:2}"
  local b d n stem sn k x
  : >"$tmp/jobs.txt"; : >"$tmp/jobs.rest"
  while IFS=$'\t' read -r b d; do
    n="$(basename "$b")"; stem="${n%-*}"; sn=0
    if [ -f "$shard" ]; then
      for k in $shards; do [ "${k%%:*}" = "$stem" ] && sn="${k##*:}"; done
    fi
    if [ "$sn" -gt 1 ] 2>/dev/null; then
      for ((k = 1; k <= sn; k++)); do echo "$n.s$k $b $d $k $sn" >>"$tmp/jobs.txt"; done
    else
      echo "$n $b $d 0 0" >>"$tmp/jobs.rest"
    fi
  done <"$tmp/bins.txt"
  cat "$tmp/jobs.rest" >>"$tmp/jobs.txt"
  # D3818: "STEM BIN PKGDIR FILTER" for each serial-group entry whose binary is in this run.
  : >"$D/pgserial.txt"
  for x in $PG_SERIAL; do
    while IFS=$'\t' read -r b d; do
      n="$(basename "$b")"; [ "${n%-*}" = "${x%%:*}" ] && echo "${x%%:*} $b $d ${x#*:}" >>"$D/pgserial.txt"
    done <"$tmp/bins.txt"
  done
  export PGC_SERIAL="$PG_SERIAL"
  pgc_one() {  # pgc_one TMP ISO SHARD NAME BIN PKGDIR K N: one binary (or shard K/N) in its own database; rc to <name>.rc
    local n="$4" cmd=("$5") skip=() x stem
    [ "$7" -gt 0 ] && cmd=("$3" "$5" "$7" "$8" --)
    # D3818: the serial group's tests run later, alone (pg_serial); skip them here.
    stem="${4%.s*}"; stem="${stem%-*}"
    for x in ${PGC_SERIAL:-}; do [ "${x%%:*}" = "$stem" ] && skip+=(--skip "${x#*:}"); done
    ( cd "$6" && ORM_UI_SKIP=1 ORM_DIALECT=postgres CARGO_MANIFEST_DIR="$6" ORACLE_REPORT="$1/$n.jsonl" \
        bash "$2" "${cmd[@]}" ${skip[@]+"${skip[@]}"} --test-threads=1 ) >"$1/$n.out" 2>&1
    echo $? >"$1/$n.rc"
  }
  export -f pgc_one
  # The doctests are not binaries; run them once on the shared database next to the isolated ones.
  ( ORM_UI_SKIP=1 ORM_DIALECT=postgres "$CARGO" test -p loco-orm-conformance --all-features --doc \
      -- --test-threads=1 >"$tmp/doc.out" 2>&1; echo $? >"$tmp/doc.rc" ) &
  local docpid=$!
  while read -r n b d k sn; do echo "$tmp $iso $shard $n $b $d $k $sn"; done <"$tmp/jobs.txt" \
    | xargs -P "$jobs" -L1 bash -c 'pgc_one "$@"' _
  wait "$docpid"
  local rc=0 r
  : >"$out"; : >"$D/oracle-conformance-postgres.jsonl"
  while read -r n b d k sn; do
    if [ "$k" -gt 0 ]; then printf '     Running %s (shard %s/%s)\n' "$b" "$k" "$sn" >>"$out"
    else printf '     Running %s\n' "$b" >>"$out"; fi
    cat "$tmp/$n.out" >>"$out" 2>/dev/null
    cat "$tmp/$n.jsonl" >>"$D/oracle-conformance-postgres.jsonl" 2>/dev/null
    r="$(cat "$tmp/$n.rc" 2>/dev/null || echo 1)"
    [ "$r" = 0 ] || { rc=1; echo "pg_conf_isolated: $n exited $r" >>"$out"; }
  done <"$tmp/jobs.txt"
  printf '   Doc-tests loco-orm-conformance\n' >>"$out"
  cat "$tmp/doc.out" >>"$out" 2>/dev/null
  [ "$(cat "$tmp/doc.rc" 2>/dev/null || echo 1)" = 0 ] || { rc=1; echo "pg_conf_isolated: doctests failed" >>"$out"; }
  note_timeouts "$out"
  rm -rf "$tmp"
  return $rc
}
# D3818: timing-sensitive Postgres tests (pool checkout deadlines, keepalive, max_age, the
# secure_password timing comparison) failed only under V4's parallel load (verify 158, 159) and pass
# alone. pg_conf_isolated skips them; pg_serial runs them after every other V4 job has finished, one
# entry at a time, each in its own database, and appends the output to tests-conformance-postgres.txt
# and its oracle report. Rails' asserts and timeouts are unchanged. ORM_VERIFY_PG_SERIAL="" turns it off.
PG_SERIAL="${ORM_VERIFY_PG_SERIAL-adapters:connection_pool:: misc:secure_password__test_authenticate_by_takes_the_same_amount_of_time}"
pg_serial() {
  [ -s "$D/pgserial.txt" ] || return 0
  local iso="$L/loco-orm/tools/pg_isolate.sh" out="$D/tests-conformance-postgres.txt" tmp="$D/pgserial"
  local rc=0 i=0 stem b d f r
  mkdir -p "$tmp"
  while read -r stem b d f; do
    i=$((i + 1))
    ( cd "$d" && ORM_UI_SKIP=1 ORM_DIALECT=postgres CARGO_MANIFEST_DIR="$d" ORACLE_REPORT="$tmp/$i.jsonl" \
        bash "$iso" "$b" "$f" --test-threads=1 ) >"$tmp/$i.out" 2>&1 </dev/null
    r=$?
    printf '     Running %s (serial: %s)\n' "$b" "$f" >>"$out"
    cat "$tmp/$i.out" >>"$out"
    cat "$tmp/$i.jsonl" >>"$D/oracle-conformance-postgres.jsonl" 2>/dev/null
    [ "$r" = 0 ] || { rc=1; echo "pg_serial: $stem $f exited $r" >>"$out"; }
  done <"$D/pgserial.txt"
  note_timeouts "$tmp"/*.out
  rm -rf "$tmp" "$D/pgserial.txt"
  return $rc
}
conformance_pg() {
  local n="${ORM_VERIFY_PG_SPLIT:-3}" k out rep pids=() rc=0
  local cj="${ORM_VERIFY_PG_CONF_JOBS:-4}"
  if [ $FILTER -eq 0 ] && [ "$JOBS_MAX" -gt 1 ] && [ "$cj" -gt 1 ] 2>/dev/null && [ -f "$L/loco-orm/tools/pg_isolate.sh" ]; then
    have_conf >&2; k=$?; [ $k -eq 1 ] && return 0; [ $k -eq 2 ] && return 1
    pg_conf_isolated "$cj"; return
  fi
  if [ $FILTER -ne 0 ] || [ "$JOBS_MAX" -le 1 ] || [ "$n" -le 1 ]; then conformance postgres; return; fi
  have_conf >&2; k=$?; [ $k -eq 1 ] && return 0; [ $k -eq 2 ] && return 1
  local plan
  plan="$($PY - "$L/$CONF" "$n" <<'PYEOF'
import os, sys
base, n = sys.argv[1], int(sys.argv[2])
u = {"lib": 1, "doc": 1}
t = os.path.join(base, "tests")
for e in sorted(os.listdir(t)):
    p = os.path.join(t, e)
    if e.endswith(".rs") and os.path.isfile(p):
        u[e[:-3]] = 1
    elif os.path.isfile(os.path.join(p, "main.rs")):
        u[e] = max(sum(f.endswith(".rs") for _, _, fs in os.walk(p) for f in fs), 1)
load, mine = [0] * n, [[] for _ in range(n)]
for b in sorted(u, key=lambda b: (-u[b], b)):
    j = min(range(n), key=lambda j: (load[j], j))
    load[j] += u[b]; mine[j].append("loco-orm-conformance/" + b)
for j in range(n):
    print(j + 1, " ".join(sorted(mine[j])))
PYEOF
)" || return 1
  while read -r k units; do
    [ -n "$units" ] || continue
    out="$D/tests-conformance-postgres.part$k.txt"; rep="$D/oracle-conformance-postgres.part$k.jsonl"
    ( FILTER=1; PLAN="$units"
      ORM_UI_SKIP=1 ORACLE_REPORT="$rep" ORM_DIALECT=postgres \
        run_pkg loco-orm-conformance "$out" "" --all-features --no-fail-fast -- --test-threads=1 ) &
    pids+=($!)
  done <<<"$plan"
  for k in "${pids[@]}"; do wait "$k" || rc=1; done
  cat "$D"/tests-conformance-postgres.part*.txt >"$D/tests-conformance-postgres.txt"
  cat "$D"/oracle-conformance-postgres.part*.jsonl >"$D/oracle-conformance-postgres.jsonl" 2>/dev/null
  rm -f "$D"/tests-conformance-postgres.part*.txt "$D"/oracle-conformance-postgres.part*.jsonl
  note_timeouts "$D/tests-conformance-postgres.txt"
  return $rc
}

v4() {  # the same tests against Postgres; `brief` switches to it when ORM_PG_URL is set
  [ -n "${ORM_PG_URL:-}" ] || { echo "  ORM_PG_URL is not set"; return 1; }
  local rc=0
  prebuild v4 || return 1
  hold_lock
  bg unit_tests postgres -postgres
  if conf_or_skip; then bg conformance_pg; fi
  [ $FAILED -eq 0 ] || rc=1
  waitall || rc=1
  pg_serial || rc=1
  drop_lock
  return $rc
}

v5() {
  local rc=0
  step guide_cov $PY "$HERE/guide_cov.py" check --json "$D/guide_cov.json" || rc=1
  if [ -x "$HERE/mutants.sh" ]; then step mutants "$HERE/mutants.sh" "$D" || rc=1; else echo "  mutants.sh missing"; rc=1; fi
  RUSTC_BOOTSTRAP=1 "$CARGO" rustdoc -p loco-orm --all-features -- -Z unstable-options --output-format json \
    >"$D/rustdoc.log" 2>&1 || rc=1
  $PY "$HERE/api_scan.py" "$L/target/doc/loco_orm.json" --json "$D/api_scan.json" \
    --index-out "$D/api-index.txt" >"$D/api_scan.txt" || rc=1
  local i
  for i in 1 2 3; do  # determinism: three identical sqlite runs
    ORM_DIALECT=sqlite "$CARGO" test -p loco-orm-conformance --all-features -- --test-threads=1 2>&1 \
      | grep -E '^test .* \.\.\. ' | sort >"$D/repeat-$i.txt"
  done
  # loco-rs suites (D3820, D3836). Its Postgres test helper creates a database per test on
  # LOCO_TEST_POSTGRES_URL (the server part of ORM_PG_URL), and its Redis test helpers start a
  # private redis-server per test (LOCO_TEST_REDIS_SERVER=1), so no test needs Docker.
  local pgserver="" db
  [ -n "${ORM_PG_URL:-}" ] && pgserver=$(printf '%s' "$ORM_PG_URL" | sed -E 's#^([a-z]+://[^/]+).*#\1#')
  command -v redis-server >/dev/null || { echo "  redis-server not found (D3836)" >&2; rc=1; }
  for db in sqlite postgres; do
    if [ "$db" = postgres ]; then
      [ -n "${ORM_PG_URL:-}" ] || continue
      DATABASE_URL="$ORM_PG_URL" LOCO_TEST_POSTGRES_URL="$pgserver" LOCO_TEST_REDIS_SERVER=1 \
        "$CARGO" test -p loco-rs --all-features >"$D/tests-loco_rs-$db.txt" 2>&1
    elif [ -n "$pgserver" ]; then
      LOCO_TEST_POSTGRES_URL="$pgserver" LOCO_TEST_REDIS_SERVER=1 \
        "$CARGO" test -p loco-rs --all-features >"$D/tests-loco_rs-$db.txt" 2>&1
    else
      LOCO_TEST_REDIS_SERVER=1 "$CARGO" test -p loco-rs --all-features >"$D/tests-loco_rs-$db.txt" 2>&1
    fi
    local line trc=0
    line=$($PY "$HERE/loco_rs_tally.py" "$D/tests-loco_rs-$db.txt" --json "$D/loco_rs-$db.json") || trc=1
    echo "  - loco-rs $db: $line"
    [ $trc -eq 0 ] || rc=1
  done
  # D3839: the loco-new starters. Every case of wizard::new::test_starter_combinations generates a
  # starter app, then builds and tests it end to end. loco-new is its own workspace, so it runs
  # through its manifest. The starters are SQLite or no-DB, and their config reads DATABASE_URL,
  # so it is unset here. A run where no case passes is a failure.
  local sp sf
  env -u DATABASE_URL "$CARGO" test --manifest-path "$L/loco-new/Cargo.toml" --test mod -- \
    wizard::new::test_starter_combinations >"$D/tests-loco_new-starters.txt" 2>&1 || rc=1
  sp=$(grep -cE '^test wizard::new::test_starter_combinations::.* \.\.\. ok$' "$D/tests-loco_new-starters.txt" || true)
  sf=$(grep -cE '^test wizard::new::test_starter_combinations::.* \.\.\. FAILED$' "$D/tests-loco_new-starters.txt" || true)
  echo "  - loco-new starters: $sp passed, $sf failed"
  [ "${sp:-0}" -gt 0 ] || { echo "  loco-new starters: no case ran (D3839)" >&2; rc=1; }
  [ "${sf:-0}" -eq 0 ] || rc=1
  if [ -x "$HERE/eval.sh" ]; then step eval "$HERE/eval.sh" || rc=1; else echo "  eval.sh missing"; rc=1; fi
  # D3826: STATE.json maturity is an object; round.sh runs from phase M3 on.
  # D3828: a missing or unreadable STATE.json is a failure, not "no phase"; the round is
  # maturity.round + 1, and its traces come from this run's own logs (verify/<N>.running).
  local mat
  if ! mat=$($PY -c 'import json,sys; m=json.load(open(sys.argv[1])).get("maturity") or {}; m=m if isinstance(m, dict) else {}; print(m.get("phase", ""), int(m.get("round", 0)) + 1)' "$E/state/STATE.json"); then
    echo "  cannot read maturity from $E/state/STATE.json" >&2; rc=1
  elif [ "${mat% *}" = M3 ]; then
    if [ -x "$HERE/round.sh" ]; then step round "$HERE/round.sh" "${mat#* }" --verify-run "$(basename "$D")" || rc=1; else echo "  round.sh missing"; rc=1; fi
  fi
  return $rc
}

for t in V0 V1 V2 V3 V4 V5; do
  echo "== $t"
  fn="$(echo "$t" | tr 'V' 'v')"
  if "$fn"; then TIERS+=("$t:pass"); else
    TIERS+=("$t:fail")
    # D1970 (sprint): ORM_KEEP_GOING=1 runs the later tiers anyway, so one run reports every failure.
    if [ "${ORM_KEEP_GOING:-0}" = "1" ] && [ "$t" != "V0" ] && [ "$t" != "V1" ]; then echo "== $t failed; continuing (ORM_KEEP_GOING)"
    else echo "== $t failed; later tiers skipped"; break; fi
  fi
  [ "$t" = "$THROUGH" ] && break
done

$PY "$HERE/features.py" --verify "$D" --json "$D/features.json" >"$D/features.txt" || true

$PY - "$D" "${TIERS[@]}" <<'EOF'
import json, os, sys
d, tiers = sys.argv[1], dict(t.split(":") for t in sys.argv[2:])
out = {"tiers": tiers}
reps = [os.path.join(d, f"repeat-{i}.txt") for i in (1, 2, 3)]
if all(os.path.exists(r) for r in reps):
    texts = [open(r).read() for r in reps]
    out["repeat_identical"] = bool(texts[0]) and texts.count(texts[0]) == 3
m = os.path.join(d, "mutants.json")  # written by mutants.sh: {caught, total}
if os.path.exists(m):
    out["mutation"] = json.load(open(m))
open(os.path.join(d, "summary.json"), "w").write(json.dumps(out, indent=1, sort_keys=True) + "\n")
print("summary:", json.dumps(tiers))
EOF
if [ "$N" = unit ]; then
  # The unit's KPI view: written into its own output dir, no history line, so a branch never
  # carries KPI.md / kpi-history.jsonl changes. KPI 4 must read "0 of N still pass".
  mv "$D" "$FINAL"  # on_exit still drops the fresh database; its mv is skipped (no $D)
  $PY "$HERE/kpi.py" --verify "$FINAL" --state "$FINAL" --manifest "$L/loco-orm-conformance/manifest" --no-history 2>&1 | sed -n '1,5p'
elif [ -z "$SHARD" ] && [ "$FILTER" -eq 0 ] && [ "$THROUGH" = V5 ]; then
  # A full numbered run refreshes the progress numbers itself: the micro-bench (KPI 17,
  # loco-orm-bench/run.sh) writes bench.json and compile-time.json into verify/N, then kpi.py
  # rewrites state/KPI.md and appends state/kpi-history.jsonl from verify/N.
  # ORM_VERIFY_BENCH=0 skips the bench (KPI 17 then reads "not yet measured").
  mv "$D" "$FINAL"
  if [ "${ORM_VERIFY_BENCH:-1}" != 0 ]; then
    echo "== bench"
    "$L/loco-orm-bench/run.sh" "$FINAL" >"$FINAL/bench.log" 2>&1 || echo "  bench failed (see bench.log)"
  fi
  # The corpus app axis (kpi12_apps) builds every corpus binary, so it runs only here: one cargo build of
  # all the apps, then the diffs (LOCO_ORM_KPI_APPS=1), into verify/N/kpi12-apps.txt. ORM_VERIFY_KPI_APPS=0 skips it.
  if [ "${ORM_VERIFY_KPI_APPS:-1}" != 0 ]; then
    echo "== kpi12 apps"
    kt=$(grep -l '^mod kpi12_apps;' "$L"/loco-orm/tests/*/main.rs | head -1 | xargs -r dirname | xargs -r basename)
    ( cd "$L" && "$CARGO" build -q -p loco-orm-corpus --bins \
        && LOCO_ORM_KPI_APPS=1 "$CARGO" test -p loco-orm --test "${kt:-kpi12_apps}" -- kpi12_apps:: ) >"$FINAL/kpi12-apps.txt" 2>&1 \
      || echo "  kpi12 apps failed (see kpi12-apps.txt)"
    grep -h '^test result:' "$FINAL/kpi12-apps.txt" | sed 's/^/  /'
  fi
  echo "== kpi"
  $PY "$HERE/kpi.py" --verify "$FINAL" --manifest "$L/loco-orm-conformance/manifest" 2>&1 | sed -n '1,5p'
fi
for t in "${TIERS[@]}"; do [ "${t#*:}" = pass ] || exit 1; done
