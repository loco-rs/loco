#!/usr/bin/env python3
"""Tally a `cargo test -p loco-rs` log for verify.sh V5 (D3820).

A test that failed only because it could not start a testcontainers container
(no Docker daemon socket) is counted as "not run: no Docker": neither passed
nor failed, but only when it is named in the fixed list (loco_rs_no_docker.txt
by default). Every other failure counts as failed, including a no-Docker failure
of a test not on the list. More not-run tests than the list names also fails.

usage: loco_rs_tally.py LOG --json OUT [--no-docker] [--allowed FILE]
Exit 1 when any test failed for another reason, when the not-run count is above
the list's size, or when the log has no `test result:` line (the build failed).
Prints one summary line.
"""
import argparse
import json
import os
import re
import sys

ALLOWED = os.path.join(os.path.dirname(os.path.abspath(__file__)), "loco_rs_no_docker.txt")

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored")
FAILED = re.compile(r"^test (\S+) \.\.\. FAILED")
BLOCK = re.compile(r"^---- (\S+) stdout ----$")
NO_DOCKER = re.compile(r"Failed to start \w+ container: .*SocketNotFoundError")


def read_allowed(path):
    with open(path, encoding="utf-8") as f:
        return {ln.strip() for ln in f if ln.strip() and not ln.startswith("#")}


def tally(text, docker_missing, allowed):
    passed = failed = ignored = results = 0
    failed_names, blocks, cur = [], {}, None
    for line in text.splitlines():
        m = RESULT.match(line)
        if m:
            results += 1
            passed += int(m.group(1))
            failed += int(m.group(2))
            ignored += int(m.group(3))
            cur = None
            continue
        m = FAILED.match(line)
        if m:
            failed_names.append(m.group(1))
            continue
        m = BLOCK.match(line)
        if m:
            cur = m.group(1)
            blocks[cur] = []
            continue
        if line.strip() == "failures:":
            cur = None
            continue
        if cur is not None:
            blocks[cur].append(line)
    container = {
        n for n in set(failed_names)
        if docker_missing and NO_DOCKER.search("\n".join(blocks.get(n, [])))
    }
    no_docker = sorted(container & allowed)
    other = sorted(set(failed_names) - set(no_docker))
    return {
        "build_ok": results > 0,
        "passed": passed,
        "failed": failed - len(no_docker),
        "ignored": ignored,
        "not_run_no_docker": len(no_docker),
        "not_run_cap": len(allowed),
        "unlisted_no_docker_tests": sorted(container - allowed),
        "failed_tests": other,
        "no_docker_tests": no_docker,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("log")
    ap.add_argument("--json", required=True)
    ap.add_argument("--no-docker", action="store_true",
                    help="the Docker daemon is unavailable on this machine")
    ap.add_argument("--allowed", default=ALLOWED,
                    help="the fixed list of tests that may be not run without Docker")
    a = ap.parse_args()
    allowed = read_allowed(a.allowed)
    with open(a.log, encoding="utf-8", errors="replace") as f:
        out = tally(f.read(), a.no_docker, allowed)
    with open(a.json, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    if not out["build_ok"]:
        print("no test result (build failed?)")
        return 1
    over = out["not_run_no_docker"] > out["not_run_cap"]
    print(f"{out['passed']} passed, {out['failed']} failed, "
          f"{out['not_run_no_docker']} not run: no Docker"
          + (f" (above the cap of {out['not_run_cap']})" if over else "")
          + (f"; {len(out['unlisted_no_docker_tests'])} no-Docker failures not on the list"
             if out["unlisted_no_docker_tests"] else ""))
    return 1 if out["failed"] or over else 0


if __name__ == "__main__":
    sys.exit(main())
