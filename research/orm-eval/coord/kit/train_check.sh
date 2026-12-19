#!/usr/bin/env bash
# train_check.sh [BASE] [UNIT-GLOB]: read-only merge forecast for the merge train (process review).
# For every unit tip (default origin/claude/orm-unit-x*): commits ahead/behind BASE (default HEAD),
# files that conflict when merged into BASE alone, and the unit pairs that conflict with each other.
# Uses `git merge-tree --write-tree` (git >= 2.38): no working tree, index or ref is touched.
# Honours .gitattributes merge=union, so union files show up only on real overlaps.
set -u
BASE="${1:-HEAD}"; GLOB="${2:-refs/remotes/origin/claude/orm-unit-x[a-j]}"
cd "$(git rev-parse --show-toplevel)" || exit 2
mapfile -t TIPS < <(git for-each-ref --format='%(refname:short)' "$GLOB")
[ ${#TIPS[@]} -gt 0 ] || { echo "no refs match $GLOB (git fetch origin first)"; exit 1; }
conflicts() { git merge-tree --write-tree --name-only "$1" "$2" 2>/dev/null | sed -n '2,/^$/p' | grep -v '^$'; }
echo "== each unit into $BASE"
for t in "${TIPS[@]}"; do
  c="$(conflicts "$BASE" "$t" | tr '\n' ' ')"
  printf '%-34s ahead %3s behind %3s  %s\n' "${t#origin/claude/}" "$(git rev-list --count "$BASE..$t")" \
    "$(git rev-list --count "$t..$BASE")" "${c:-clean}"
done
echo "== unit x unit (merge order matters only for these)"
for ((i = 0; i < ${#TIPS[@]}; i++)); do for ((j = i + 1; j < ${#TIPS[@]}; j++)); do
  c="$(conflicts "${TIPS[i]}" "${TIPS[j]}" | tr '\n' ' ')"
  [ -n "$c" ] && printf '%s + %s: %s\n' "${TIPS[i]#origin/claude/orm-unit-}" "${TIPS[j]#origin/claude/orm-unit-}" "$c"
done; done
echo "== hot files (touched by >= 3 units since their merge-base with $BASE)"
for t in "${TIPS[@]}"; do git diff --name-only "$(git merge-base "$BASE" "$t")" "$t"; done | sort | uniq -c | sort -rn | awk '$1>=3'
