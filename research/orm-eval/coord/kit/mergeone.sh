#!/bin/bash
# mergeone.sh SHA : merge ONE unit SHA into the coordinator branch without committing.
# Auto-unions conflicts in append-only docs (DECISIONS, GAPS-PP, guide, decisions/*),
# keeps the coordinator's STATE.json and HANDOFF.md, re-sorts guide sections, and
# prints the remaining conflicts. Resolve code conflicts by hand (union.py keeps both
# sides, which breaks code blocks). Then: ratchet check, `git commit`, next SHA.
set -u
R=$(git rev-parse --show-toplevel); cd "$R"
K="$R/research/orm-eval/coord/kit"
git merge --no-ff --no-commit "$1" >/dev/null 2>&1
for f in $(git diff --name-only --diff-filter=U); do case "$f" in
  research/orm-eval/state/DECISIONS.md|research/orm-eval/state/GAPS-PP.md|loco-orm/docs/guide/*|research/orm-eval/state/decisions/*)
    python3 "$K/union.py" "$f"; git add "$f";; esac; done
git checkout HEAD -- research/orm-eval/state/STATE.json research/orm-eval/HANDOFF.md 2>/dev/null
python3 "$K/guidesort.py" >/dev/null 2>&1
echo "REMAINING: $(git diff --name-only --diff-filter=U | tr '\n' ' ')"
