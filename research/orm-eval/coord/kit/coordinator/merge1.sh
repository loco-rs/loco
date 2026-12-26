#!/bin/bash
# merge1.sh <unit-letters...>: merge unit branches into mt, gate, push. Stops on any unresolved conflict.
set -u
cd "${ORM_MT:?set ORM_MT to the merge worktree (a checkout of claude/zen-cerf-rrf4oa on local branch mt)}" || exit 1
K=$(cd "$(dirname "$0")" && pwd)
START=$(git rev-parse HEAD)
TR="Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: ${ORM_SESSION_URL:-}"
for b in "$@"; do
  git fetch -q origin claude/orm-unit-$b || { echo "fetch $b failed"; exit 1; }
  if git merge --no-edit -q origin/claude/orm-unit-$b >/dev/null 2>&1; then echo "$b clean"; continue; fi
  U=$(git diff --name-only --diff-filter=U); echo "$b conflicts: $U"
  bash $K/fixbins.sh >/dev/null 2>&1
  for f in $U; do
    case $f in
      *.md) python3 $K/both.py "$f";;
      loco-orm-conformance/tests/*/main.rs) python3 $K/modunion.py "$f";;
    esac
  done
  U2=""; [ -n "$U" ] && U2=$(grep -l '^<<<<<<<\|^>>>>>>>' $U 2>/dev/null)
  if [ -n "$U2" ]; then echo "UNRESOLVED $b: $U2 -- aborting this merge"; git merge --abort; exit 2; fi
  git add -A && git commit -q --no-edit || exit 1
done
[ -f .git/MERGE_HEAD ] || [ -f "$(git rev-parse --git-dir)/MERGE_HEAD" ] && { echo "merge still in progress"; exit 2; }
if git grep -n -I -E '^(<<<<<<<|>>>>>>>) ' -- ':!*.patch' >/dev/null; then echo "CONFLICT MARKERS PRESENT"; git grep -n -l -I -E '^(<<<<<<<|>>>>>>>) '; exit 2; fi
python3 $K/renum.py 2>&1 | grep -v "dup headings left" | tail -1
cargo fmt --all
for g in "python3 scripts/orm/manifest.py lint" "python3 scripts/orm/layers.py" "bash scripts/orm/banned.sh" "python3 scripts/orm/oracle_lint.py" "python3 scripts/orm/ui_probe_lint.py"; do
  $g >/dev/null 2>&1 || { echo "GATE FAIL: $g"; $g 2>&1 | tail -3; git reset -q --hard "$START"; echo "reset to $START (nothing pushed)"; exit 3; }
done
python3 -c "import tomllib,collections;n=[b['name'] for b in tomllib.load(open('loco-orm-corpus/Cargo.toml','rb')).get('bin',[])];d=[k for k,v in collections.Counter(n).items() if v>1];assert not d,d"
git add -A; git diff --cached --quiet || git commit -qm "fmt after merging $*

$TR"
git push -q origin mt:claude/zen-cerf-rrf4oa 2>&1 | grep -v '^remote' ; git log --oneline -1
