#!/usr/bin/env bash
# Report free disk; enforce the budget before a verify (PLAN §4.5 step 4).
set -uo pipefail
L=/home/user/loco
free_gb(){ df -BG --output=avail / | tail -1 | tr -dc 0-9; }
f=$(free_gb); echo "free=${f}G target=$(du -sh $L/target 2>/dev/null | cut -f1)"
stray=$(find /home/user /tmp -name CACHEDIR.TAG -not -path "$L/target/*" -not -path "$L/target.parked/*" 2>/dev/null | grep -v '/\.cargo/' || true)
[ -n "$stray" ] && echo "VIOLATION stray build dirs:" && echo "$stray"
if [ "${1:-}" = "enforce" ] && [ "$f" -lt 8 ]; then
  rm -rf $L/target/doc $L/target/tests $L/target/*/doc; f=$(free_gb); echo "trimmed; free=${f}G"
  [ "$f" -lt 4 ] && { echo "below 4G: cargo clean"; (cd $L && cargo clean); }
fi
