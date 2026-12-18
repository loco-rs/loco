#!/usr/bin/env python3
"""Tally a `cargo test -p loco-rs` log for verify.sh V5 (D3820, D3836).

Every failure counts. Since D3836 the Redis-backed tests run on a local
redis-server (LOCO_TEST_REDIS_SERVER), so no test is set aside for lack of Docker.

usage: loco_rs_tally.py LOG --json OUT
Exit 1 when any test failed, or when the log has no `test result:` line (the
build failed). Prints one summary line.
"""
import argparse
import json
import re
import sys

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored")
FAILED = re.compile(r"^test (\S+) \.\.\. FAILED")


def tally(text):
    passed = failed = ignored = results = 0
    failed_names = set()
    for line in text.splitlines():
        m = RESULT.match(line)
        if m:
            results += 1
            passed += int(m.group(1))
            failed += int(m.group(2))
            ignored += int(m.group(3))
            continue
        m = FAILED.match(line)
        if m:
            failed_names.add(m.group(1))
    return {
        "build_ok": results > 0,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "failed_tests": sorted(failed_names),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("log")
    ap.add_argument("--json", required=True)
    a = ap.parse_args()
    with open(a.log, encoding="utf-8", errors="replace") as f:
        out = tally(f.read())
    with open(a.json, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    if not out["build_ok"]:
        print("no test result (build failed?)")
        return 1
    print(f"{out['passed']} passed, {out['failed']} failed, {out['ignored']} ignored")
    return 1 if out["failed"] else 0


if __name__ == "__main__":
    sys.exit(main())
