#!/usr/bin/env python3
"""Count lines of code for the three blog apps, by layer.

Rules (also printed in COMPARE.md):
  * A line counts if it is not blank and not a pure comment.
    Rust: `//`-prefixed lines (doc comments included) and `/* .. */` blocks.
    Ruby / YAML / TOML: lines starting with `#`.
  * Counted file types: .rs .rb .yaml .yml .toml (the code and config of the app).
    Not counted: Markdown, lockfiles, snapshots (.snap), mail templates (.t),
    keys/credentials, binaries, build output, sqlite files.
  * Every counted file lands in exactly one bucket:
      hand-written layers : models, migrations, controllers (+DTOs, routes),
                            tests (+ test support), wiring (app.rs / lib.rs /
                            main.rs / Cargo.toml / config),
      generated           : files a generator or the starter wrote and the blog
                            never needed to touch (SeaORM `_entities`, the starter's
                            auth/mailer/worker/task code, its fixtures, generated
                            test stubs, Rails' config/ bin/ db/schema.rb ...).
    A file a generator created and I then rewrote (e.g. B's models/posts.rs) is
    counted by its FINAL content, as hand-written.
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
EXT = {".rs": "//", ".rb": "#", ".yaml": "#", ".yml": "#", ".toml": "#"}
SKIP_DIRS = {"target", "log", "tmp", "storage", "node_modules", ".git", "vendor",
             ".claude", ".agents", ".github", "snapshots"}


def count_file(path):
    ext = os.path.splitext(path)[1]
    marker = EXT[ext]
    n = 0
    in_block = False
    with open(path, encoding="utf-8", errors="replace") as fh:
        for line in fh:
            s = line.strip()
            if not s:
                continue
            if ext == ".rs":
                if in_block:
                    if "*/" in s:
                        in_block = False
                    continue
                if s.startswith("/*"):
                    if "*/" not in s:
                        in_block = True
                    continue
            if s.startswith(marker):
                continue
            n += 1
    return n


def rel_files(base):
    out = []
    for d, dirs, files in os.walk(base):
        dirs[:] = [x for x in dirs if x not in SKIP_DIRS]
        for f in files:
            if os.path.splitext(f)[1] in EXT:
                out.append(os.path.relpath(os.path.join(d, f), base))
    return sorted(out)


def any_re(path, pats):
    return any(re.search(p, path) for p in pats)


# ---- classifiers: path -> bucket -------------------------------------------------

def rails(p):
    if p.startswith("app/models/"):
        return "models"
    if p.startswith("db/migrate/"):
        return "migrations"
    if p.startswith("app/controllers/") or p == "config/routes.rb":
        return "controllers"
    if p.startswith("test/"):
        return "tests"
    return "generated"


def loco_common(p, generated_pats):
    if any_re(p, generated_pats):
        return "generated"
    if p.startswith("src/models/"):
        return "models"
    if p.startswith("migration/src/") or p.startswith("src/migrations/"):
        return "migrations"
    if p.startswith(("src/controllers/", "src/dtos/", "src/views/")):
        return "controllers"
    if p.startswith("tests/"):
        return "tests"
    return "wiring"


B_GENERATED = [
    r"^src/models/_entities/",
    r"^src/models/(users|post_tags)\.rs$",          # starter user model / join stub
    r"^src/controllers/auth\.rs$", r"^src/views/auth\.rs$",
    r"^src/dtos/common\.rs$",
    r"^src/(mailers|workers|tasks|data|initializers|fixtures)/",
    r"^migration/src/m20220101_000001_users\.rs$",
    r"^tests/models/(users|comments|posts|tags)\.rs$",  # generated `can_query_*` stubs
    r"^tests/requests/(auth|prepare_data)\.rs$",
    r"^tests/(tasks|workers)/", r"^examples/",
]


def seaorm(p):
    return loco_common(p, B_GENERATED)


def locoorm(p):
    return loco_common(p, [])


C2_GENERATED = [
    r"^src/models/users\.rs$",                         # starter user model
    r"^src/controllers/auth\.rs$", r"^src/views/auth\.rs$",
    r"^src/dtos/common\.rs$",
    r"^src/(mailers|workers|tasks|data|initializers|fixtures)/",
    r"^src/migrations/m20220101_000001_users\.rs$",
    r"^tests/models/users\.rs$",
    r"^tests/requests/(auth|prepare_data)\.rs$",
    r"^tests/(tasks|workers)/",
]


def locoorm2(p):
    return loco_common(p, C2_GENERATED)


STACKS = {
    "rails": ("rails", rails),
    "loco-seaorm": ("loco-seaorm/blog", seaorm),
    "loco-orm": ("loco-orm", locoorm),
    "loco-orm-gen": ("loco-orm-gen", locoorm2),
}
LAYERS = ["models", "migrations", "controllers", "tests", "wiring", "generated"]


def main():
    result = {}
    detail = {}
    for name, (sub, classify) in STACKS.items():
        base = os.path.join(ROOT, sub)
        layers = {k: 0 for k in LAYERS}
        files = {k: [] for k in LAYERS}
        for p in rel_files(base):
            n = count_file(os.path.join(base, p))
            b = classify(p)
            layers[b] += n
            files[b].append((p, n))
        hand = sum(layers[k] for k in LAYERS if k != "generated")
        layers["hand_written_total"] = hand
        layers["grand_total"] = hand + layers["generated"]
        layers["domain_total_excl_wiring"] = hand - layers["wiring"]
        result[name] = layers
        detail[name] = files
    print(json.dumps(result, indent=2))
    if "--files" in sys.argv:
        for name, files in detail.items():
            print("\n==", name)
            for b in LAYERS:
                for p, n in files[b]:
                    print(f"{b:12} {n:5}  {p}")
    if "--json" in sys.argv:
        with open(os.path.join(ROOT, "loc.json"), "w") as fh:
            json.dump({"summary": result,
                       "files": {k: {b: v for b, v in f.items()} for k, f in detail.items()}},
                      fh, indent=2)


if __name__ == "__main__":
    main()
