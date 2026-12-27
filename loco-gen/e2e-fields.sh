#!/usr/bin/env bash
# Builds one app per kind of page (HTML, Inertia, React) around a scaffold that
# has every field type, each one nullable and required, then runs the app's
# tests and its frontend build.
#
#   loco-gen/e2e-fields.sh                          # the three apps on sqlite
#   DB=postgres ORM_PG_URL=postgres://orm:orm@localhost loco-gen/e2e-fields.sh
#   KINDS=clientside loco-gen/e2e-fields.sh         # one of them
set -eu -o pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="${WORK:-$(mktemp -d)}"
mkdir -p "$WORK"
DB="${DB:-sqlite}"
KINDS="${KINDS:-serverside inertia clientside}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$WORK/target}"
export LOCO_DEV_MODE_PATH="$ROOT"

types=(string text uuid small_int int big_int small_unsigned unsigned float double
  decimal money decimal_len:10:2 'decimal{8,3}' bool date time date_time tstz json jsonb
  blob var_binary:8 binary_len:8 enum:draft,live)
# Arrays are PostgreSQL's.
if [ "$DB" = postgres ]; then types+=(array:string array:int array:big_int array:float array:double array:bool); fi

required=()
nullable=()
for i in "${!types[@]}"; do
  name="$(tr -cs 'a-z0-9' _ <<<"${types[$i]%%[:\{]*}" | sed 's/_$//')_$i"
  required+=("$name:${types[$i]}!")
  nullable+=("$name:${types[$i]}")
done
# More columns than a macro that takes them one by one can expand.
wide=()
for i in {1..60}; do wide+=("column_$i:${types[$((i % ${#types[@]}))]}!"); done

(cd "$ROOT/loco-new" && cargo build -q)
(cd "$ROOT/loco-gen" && cargo build -q --features with-db --example generate)
loco="$CARGO_TARGET_DIR/debug/loco"
generate="$CARGO_TARGET_DIR/debug/examples/generate"

for kind in $KINDS; do
  name="fields_${kind}_$DB"
  rm -rf "${WORK:?}/$name"
  if [ "$DB" = postgres ]; then
    psql "$ORM_PG_URL/postgres" -qc "DROP DATABASE IF EXISTS $name" -c "CREATE DATABASE $name"
    export DATABASE_URL="$ORM_PG_URL/$name"
  fi
  "$loco" new -p "$WORK" -n "$name" --db "$DB" --bg async --assets "$kind" -a >/dev/null
  cd "$WORK/$name"
  # The generated tests write and read every column.
  # The others name what a page could trip over: words of JavaScript, a first column that is
  # not text, a name React or the page already uses, a digit.
  "$generate" scaffold sample "${required[@]}" --app-name "$name" >/dev/null
  "$generate" scaffold wide "${wide[@]}" --app-name "$name" >/dev/null
  "$generate" scaffold blank "${nullable[@]}" 'parent:references?{to_table=users}' --app-name "$name" >/dev/null
  "$generate" scaffold class meta:json class_name:string default:bool! function:text! user:references --app-name "$name" >/dev/null
  "$generate" scaffold state open:bool form:string item:int data:json error:string --app-name "$name" >/dev/null
  "$generate" scaffold reply page:int results:string flash:string line1:string --app-name "$name" >/dev/null
  # Before the frontend: the tests write the TypeScript types it imports.
  cargo test -q
  if [ -d frontend ]; then
    (cd frontend && pnpm install --silent && pnpm run build)
  fi
  echo "PASS $name"
done
