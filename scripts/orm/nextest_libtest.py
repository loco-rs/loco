#!/usr/bin/env python3
"""nextest_libtest.py: turn `cargo nextest run --message-format libtest-json` output (stdin) into the libtest text
`verify.sh` reports parse (`     Running <bin>`, `test <name> ... ok|FAILED|ignored`, `---- <name> stdout ----`,
`test result: ...`). Lines that are not JSON (cargo's own build output, nextest's summary) pass through unchanged.
Exit status: 1 when any test failed."""
import json
import sys


def main(out=sys.stdout, src=sys.stdin):
    failed_total = 0
    seen = set()
    failures = []  # (name, stdout)
    passed = failed = ignored = 0
    for line in src:
        line = line.rstrip("\n")
        try:
            ev = json.loads(line)
        except ValueError:
            print(line, file=out)
            continue
        if not isinstance(ev, dict):
            print(line, file=out)
            continue
        kind, event = ev.get("type"), ev.get("event")
        if kind == "suite" and event == "started":
            passed = failed = ignored = 0
            failures = []
        elif kind == "test" and event in ("ok", "failed", "ignored"):
            binary, _, test = ev.get("name", "").partition("$")
            if not test:
                binary, test = "", binary
            if binary and binary not in seen:
                seen.add(binary)
                print(f"     Running {binary}", file=out)
            if event == "ok":
                passed += 1
                print(f"test {test} ... ok", file=out)
            elif event == "ignored":
                ignored += 1
                print(f"test {test} ... ignored", file=out)
            else:
                failed += 1
                print(f"test {test} ... FAILED", file=out)
                failures.append((test, ev.get("stdout", "")))
        elif kind == "suite" and event in ("ok", "failed"):
            if failures:
                print("\nfailures:\n", file=out)
                for name, text in failures:
                    print(f"---- {name} stdout ----\n{text}\n", file=out)
                print("failures:", file=out)
                for name, _ in failures:
                    print(f"    {name}", file=out)
                print(file=out)
            verdict = "ok" if failed == 0 else "FAILED"
            print(
                f"test result: {verdict}. {passed} passed; {failed} failed; {ignored} ignored; 0 measured; 0 filtered out\n",
                file=out,
            )
            failed_total += failed
    return 1 if failed_total else 0


if __name__ == "__main__":
    sys.exit(main())
