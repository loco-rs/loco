#!/usr/bin/env python3
"""KPI 8, unbiased sample (BK half, D1453): seeded random operator mutants over loco-orm/src.

Scans non-test code for single-token mutation sites (comparison, boolean, arithmetic-constant,
negation), draws N with a fixed seed, and writes one git patch per mutant into patches-rand/.
A mutant that does not compile is `invalid` in run.sh and is replaced by the next draw.
usage: make_random.py [N=60] [seed=701]
"""
import pathlib, random, re, subprocess, sys

ROOT = pathlib.Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())
OUT = ROOT / "research/orm-eval/state/kpi8/patches-bk"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 60
SEED = int(sys.argv[2]) if len(sys.argv) > 2 else 701
OPS = [(" == ", " != "), (" != ", " == "), (" && ", " || "), (" || ", " && "),
       (" < ", " <= "), (" > ", " >= "), (" <= ", " < "), (" >= ", " > "),
       (" + 1", " + 0"), (" - 1", " - 0"), ("if !", "if "), (".is_some()", ".is_none()"), (".is_none()", ".is_some()"), (" true", " false"), (" false", " true")]
sites = []
MINE = {"password","pg_func","pg_value","pool_settings","rails_time","serializable","serialized","statement_cache","structure","upsert","insert_select","integrity","fixtures","database_url","constraints","coded","present","messages","types"}
for f in sorted((ROOT / "loco-orm/src").rglob("*.rs")):
    rel = f.relative_to(ROOT).as_posix()
    if not (f.stem in MINE and f.parent.name == "src" or "/driver/" in rel and f.stem != "copy" or "/scope/" in rel):
        continue
    lines = f.read_text().split("\n")
    in_test = False
    for i, l in enumerate(lines):
        s = l.strip()
        if s.startswith("#[cfg(test)]"):
            in_test = True
        if in_test or s.startswith(("//", "///", "//!", "#", "use ", "pub use ")) or '"' in l.split("//")[0][:0]:
            continue
        code = l.split("//")[0]
        if code.count('"') % 2 or "r#" in code or "macro_rules" in code or "const " in code or "assert" in code:
            continue
        for a, b in OPS:
            for m in re.finditer(re.escape(a), code):
                # skip generics/closures/ranges: `<`/`>` only between plain operands, and `->`/`=>` neighbours
                if a.strip() in "<>" and re.search(r"[A-Za-z_]::<|->|=>|<[A-Z]", code):
                    continue
                if code[:m.start()].count('"') % 2:
                    continue
                sites.append((rel, i, m.start(), a, b))
random.Random(SEED).shuffle(sites)
OUT.mkdir(exist_ok=True)
for p in OUT.glob("*.patch"):
    p.unlink()
seen, made = set(), []
for rel, i, col, a, b in sites:
    if len(made) >= N:
        break
    if (rel, i) in seen:
        continue
    seen.add((rel, i))
    path = ROOT / rel
    lines = path.read_text().split("\n")
    l = lines[i]
    nl = l[:col] + b + l[col + len(a):]
    name = f"r{len(made)+1:02d}-{pathlib.Path(rel).stem}-{i+1}"
    old = path.read_text()
    lines[i] = nl
    path.write_text("\n".join(lines))
    diff = subprocess.run(["git", "diff", "--no-color", "-U3", rel], cwd=ROOT, capture_output=True, text=True).stdout
    path.write_text(old)
    (OUT / f"{name}.patch").write_text(diff)
    made.append((name, rel, i + 1, l.strip(), nl.strip()))
(OUT.parent / "random-sample-bk.tsv").write_text("\n".join("\t".join(map(str, m)) for m in made) + "\n")
print(len(made), "mutants;", len(sites), "sites")
