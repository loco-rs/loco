#!/usr/bin/env bash
# record.sh N "what merged" [verify.sh flags]: run verify N, compute KPIs, set
# STATE.json last_green on a pass, then commit the record and push (D94).
# One command so a verify never leaves the tree dirty between turns.
#
#   ORM_TRAILER  commit trailer lines (attribution); required.
#   ORM_PG_URL   passed through to verify.sh (defaults to the local test database).
#
# Prints the verify summary and the KPI lines; exit code is verify's.
set -uo pipefail
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
E="$L/research/orm-eval/state"
N="${1:?record.sh N \"label\" [flags]}"; LABEL="${2:?record.sh N \"label\" [flags]}"; shift 2
: "${ORM_TRAILER:?set ORM_TRAILER to the commit trailer lines}"
export ORM_PG_URL="${ORM_PG_URL:-postgres://orm:orm@localhost/orm_test}"
cd "$L" || exit 2

"$L/scripts/orm/verify.sh" "$N" --through V4 "$@" >"$L/target/verify-$N.log" 2>&1
rc=$?
mv "$L/target/verify-$N.log" "$E/verify/$N/verify.log" 2>/dev/null
grep '^summary:' "$E/verify/$N/verify.log"
python3 "$L/scripts/orm/kpi.py" --verify "$E/verify/$N" 2>&1 | sed -n '1,5p'

if [ $rc -eq 0 ]; then
  python3 - "$E/STATE.json" "$N" <<'PY'
import json, os, sys
p, n = sys.argv[1], int(sys.argv[2])
s = json.load(open(p)); s["last_green"] = n
open(p + ".tmp", "w").write(json.dumps(s, indent=2) + "\n"); os.replace(p + ".tmp", p)
PY
  verdict=green
else
  verdict=failed
fi

git add -A "$E" >/dev/null
git commit -q -m "verify $N $verdict ($LABEL)

Orm-Verify: $N $verdict

$ORM_TRAILER" || true
for i in 1 2 3 4; do git push -q origin HEAD 2>/dev/null && break; sleep $((i * 2)); done
echo "recorded verify $N: $verdict"
exit $rc
