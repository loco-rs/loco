import sys, re, random, glob, tomllib, os
reason, n = sys.argv[1], int(sys.argv[2]); seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
root = "/home/user/loco/loco-orm-conformance/manifest"
rails = "/home/user/orm-ext/rails-8.1.4.1/"
rows = []
for f in glob.glob(root + "/ar/**/*.toml", recursive=True) + glob.glob(root + "/arel/**/*.toml", recursive=True):
    d = tomllib.load(open(f, "rb"))
    for t in d.get("test", []):
        if t.get("status") == f"na({reason})":
            t["_file"] = f; t["_source"] = d.get("source"); rows.append(t)
print(len(rows), "rows", file=sys.stderr)
random.Random(seed).shuffle(rows)
for t in rows[:n]:
    src = rails + t["_source"]
    line = int(t["src"].split(":")[1])
    try:
        lines = open(src).read().split("\n")
        body = []
        i = line - 1
        indent = len(lines[i]) - len(lines[i].lstrip())
        body.append(lines[i]); i += 1
        while i < len(lines) and i < line + 4:
            body.append(lines[i])
            if lines[i].strip() == "end" and (len(lines[i]) - len(lines[i].lstrip())) == indent: break
            i += 1
    except Exception as e:
        body = [str(e)]
    print("=====", t["id"], t.get("decision", ""), t.get("tags", ""))
    print("\n".join(body))
