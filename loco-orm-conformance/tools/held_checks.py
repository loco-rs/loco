#!/usr/bin/env python3
"""Tests whose every check takes a yes or no from the port, by what that leaves out (D3947).

    ORACLE_REPORT=sqlite.jsonl ORM_DIALECT=sqlite cargo test -p loco-orm-conformance
    ORACLE_REPORT=postgres.jsonl ORM_DIALECT=postgres cargo test -p loco-orm-conformance
    tools/held_checks.py sqlite.jsonl postgres.jsonl > ../research/orm-eval/state/WEAK-CHECKS.md

A test is under `recorded` when one of its checks has a recorded value `check` could compare, under
`unrecorded` when a value is in Rails' assertion and not in the trace, and under `yes-no` when
Rails asserts no more than a yes or a no at each of them.
"""

import collections
import json
import sys

ORDER = ["recorded", "unrecorded", "yes-no"]
MEANS = {
    "recorded": "the trace holds a value and the port compares its own two values instead",
    "unrecorded": "Rails compares a value the trace does not hold (an object, a volatile value)",
    "yes-no": "Rails asserts a yes or a no, which is all the port has to answer",
}


def main(paths):
    lines = []
    for path in paths:
        with open(path, encoding="utf-8") as report:
            lines += [json.loads(line) for line in report if line.strip()]
    if not lines:
        sys.exit("held_checks: no report lines")
    tests = collections.defaultdict(lambda: {"dialects": set(), "held": {}, "checks": 0})
    ran, left_out = set(), {}
    for line in lines:
        ran.add(line["id"])
        for one in line.get("unchecked", []):
            left_out[(line["id"], one["key"])] = one
        held = line.get("held", [])
        if line["checks"] and line["checks"] == len(held):
            test = tests[line["id"]]
            test["dialects"].add(line["dialect"])
            for one in held:
                test["held"][(one["key"], one["kind"])] = one["answer"]
    by_answer = collections.defaultdict(list)
    for name, test in sorted(tests.items()):
        by_answer[min(test["held"].values(), key=ORDER.index)].append((name, test))

    print("# Tests that answer Rails only with a yes or a no\n")
    print("Written by `loco-orm-conformance/tools/held_checks.py`; the rule is D3947.\n")
    print(f"{len(ran)} tests reported, {len(tests)} of them with no other check on a database.\n")
    print("| the trace | tests | meaning |\n|---|---|---|")
    for answer in ORDER:
        print(f"| {answer} | {len(by_answer[answer])} | {MEANS[answer]} |")
    for answer in ORDER:
        print(f"\n## {answer}\n")
        for name, test in by_answer[answer]:
            keys = ", ".join(
                f"{key or 'completes'} {kind}"
                for (key, kind), got in sorted(test["held"].items())
                if got == answer
            )
            where = "" if len(test["dialects"]) == 2 else f" ({', '.join(test['dialects'])})"
            print(f"- `{name}`{where}: {keys}")
    print("\n## Assertions left out\n")
    for (name, key), one in sorted(left_out.items()):
        print(f"- `{name}` {key} {one['kind']}: {one['why']}")


main(sys.argv[1:])
