#!/usr/bin/env bash
# park: make every cargo build fail fast during a no-compile stretch. unpark: restore.
set -euo pipefail
L=/home/user/loco; S="$L/research/orm-eval/state/STATE.json"
setp(){ python3 -I -c "import json,sys;p=sys.argv[1];d=json.load(open(p));d['parked']=sys.argv[2]=='1';json.dump(d,open(p,'w'),indent=2)" "$S" "$1"; }
case "${1:-park}" in
  park)   [ -f "$L/target" ] && { echo already parked; exit 0; }
          [ -d "$L/target" ] && mv "$L/target" "$L/target.parked"
          echo "PARKED: no builds during a stretch (see research/orm-eval/PLAN.md §4.5)" > "$L/target"; setp 1; echo parked;;
  unpark) [ -f "$L/target" ] && rm "$L/target"
          [ -d "$L/target.parked" ] && mv "$L/target.parked" "$L/target"; setp 0; echo unparked;;
  *) echo "usage: park.sh [park|unpark]" >&2; exit 2;;
esac
