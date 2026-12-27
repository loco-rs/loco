#!/usr/bin/env bash
# Banned patterns in the ORM runtime (PLAN §6, KPI 6): ambient state and raw
# sea-query escape hatches. Prints `file:line:text` per hit; exit 1 on any hit.
#   banned.sh [DIR ...]   (default: loco-orm/src loco-orm-macros/src)
#   banned.sh --self-test
# Everywhere:      task_local! (except encryption_context.rs D1800, locale.rs D1802, zone.rs D1993, unprepared.rs D1998,
#                  exec/carry.rs and write/watch.rs D4845), thread_local! (except
#                  write/shapes.rs D3802: a memo of checked SQL text; render/mod.rs and write/probe.rs D3805: per-thread
#                  caches of shared, deterministic results; exec/erased.rs and console.rs D3844: the call site set around each
#                  poll, and the runtime of the console's own blocking thread; encryption.rs, inspect.rs, exec/carry.rs and
#                  render/sql.rs D4845: marks of one synchronous call, and a text buffer), lazy_static!, and a static /
#                  OnceLock / LazyLock holding a pool, db or connection.
#                  Exception D3824 (implements D3822), src/exec.rs only, those two declarations
#                  exactly: `tokio::task_local! { static SCOPED: TaskScope; }` and
#                  `static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new(None);`.
# Everywhere (D142 S7: sea-query is gone): `sea_query`, Expr::cust*, Alias::new.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
ANY='(task_local!|thread_local!|lazy_static!|static[[:space:]]+[A-Z_]+[[:space:]]*:[^=]*(Pool|Db|Conn|Connection)\b|(OnceLock|OnceCell|LazyLock|LazyCell)<[^>]*(Pool|Db|Conn|Connection))'
SEA_QUERY='(\bsea_query\b|Expr::cust|Alias::new)'

scan() {  # scan DIR...: print hits, comments (// ...) excluded
  local d
  for d in "$@"; do
    [ -d "$d" ] || { echo "banned.sh: no such dir: $d" >&2; return 2; }
    grep -rnE --include='*.rs' "$ANY" "$d" | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' \
      | grep -vE '(^|/)(encryption_context|locale|zone|unprepared)\.rs:[0-9]+:.*task_local!' \
      | grep -vE '(^|/)src/(exec/carry|write/watch)\.rs:[0-9]+:tokio::task_local! \{$' \
      | grep -vE '(^|/)(write/shapes|write/probe|render/mod|src/exec/erased|src/exec/carry|src/console|src/encryption|src/inspect|render/sql)\.rs:[0-9]+:[[:space:]]*thread_local! \{$' \
      `# D3822: Db::scope / process default (Weak, holds no pool)` \
      | grep -vxE '([^:]*/)?src/exec\.rs:[0-9]+:tokio::task_local! \{ static SCOPED: TaskScope; \}' \
      `# D3822: Db::scope / process default (Weak, holds no pool)` \
      | grep -vxE '([^:]*/)?src/exec\.rs:[0-9]+:static DEFAULT: RwLock<Option<WeakDb>> = RwLock::new\(None\);' || true
    grep -rnE --include='*.rs' "$SEA_QUERY" "$d" \
      | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true
  done | sort
}

if [ "${1:-}" = "--help" ] || [ "${1:-}" = "-h" ]; then sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0; fi
if [ "${1:-}" = "--self-test" ]; then
  fx="$HERE/testdata/banned"
  got="$(cd "$fx" && scan src | cut -d: -f1,2)"
  want="$(printf '%s\n' src/conn.rs:1 src/conn.rs:2 src/conn.rs:3 src/conn.rs:4 src/query.rs:2 src/render/mod.rs:1 src/render/mod.rs:2 src/scope.rs:1 src/scope.rs:2 src/scope.rs:3)"
  [ "$got" = "$want" ] || { echo "banned.sh self-test FAILED"; diff <(echo "$want") <(echo "$got"); exit 1; }
  echo "banned.sh self-test: ok"; exit 0
fi
[ $# -gt 0 ] || set -- "$L/loco-orm/src" "$L/loco-orm-macros/src"
hits="$(scan "$@")"
if [ -n "$hits" ]; then echo "$hits"; exit 1; fi
echo "banned: ok" >&2
