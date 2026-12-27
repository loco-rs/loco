#!/usr/bin/env python3
"""Output-token split by model across this project's Claude Code transcripts (D80).

  model_split.py [--since YYYY-MM-DD] [--dir ~/.claude/projects/-home-user-loco]

Counts each assistant message once. Exit 1 when Sonnet is under the D80 floor (70%
of output tokens) so a cycle report can flag it.
"""
import argparse, collections, glob, json, os, sys

FLOOR = 0.70


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", default=os.path.expanduser("~/.claude/projects/-home-user-loco"))
    ap.add_argument("--since", default="")
    a = ap.parse_args()
    out, seen = collections.Counter(), set()
    for f in glob.glob(os.path.join(a.dir, "**", "*.jsonl"), recursive=True):
        for line in open(f, errors="ignore"):
            try:
                d = json.loads(line)
            except ValueError:
                continue
            m = d.get("message")
            if d.get("type") != "assistant" or not isinstance(m, dict) or not m.get("usage"):
                continue
            if a.since and d.get("timestamp", "") < a.since:
                continue
            key = (m.get("id"), f)
            if key in seen:
                continue
            seen.add(key)
            family = next((x for x in ("opus", "sonnet", "fable", "haiku") if x in m.get("model", "")), None)
            if family:
                out[family] += m["usage"].get("output_tokens", 0)
    total = sum(out.values()) or 1
    for k, v in out.most_common():
        print(f"{k:7} {v:>11,} {v / total:6.1%}")
    share = out["sonnet"] / total
    print(f"sonnet share {share:.1%} (floor {FLOOR:.0%}): {'ok' if share >= FLOOR else 'UNDER'}")
    sys.exit(0 if share >= FLOOR else 1)


if __name__ == "__main__":
    main()
