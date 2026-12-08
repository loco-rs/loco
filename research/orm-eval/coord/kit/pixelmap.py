"""pixelmap.py VERIFY_DIR -> JSON for the status page's pixel map.

One pixel = one in-scope Rails test (manifest row). Codes:
  d done (passes on every database it applies to), h one database only,
  o open (ported but failing/gapped, or deferred: feature not built yet),
  u untriaged, n not applicable (na). Grouped by area, then source file.
"""
import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "../../../../scripts/orm"))
import ormlib as O

AREAS = ["associations", "querying", "migrations", "persistence", "arel",
         "transactions", "validations", "callbacks", "attributes", "misc", "serialization"]
ORDER = "dhoun"

def code(r, res):
    kind = (O.parse_status(r["status"]) or ("untriaged",))[0]
    if kind == "untriaged": return "u"
    if kind == "na": return "n"
    if kind == "deferred": return "o"
    ds = r.get("dialects") or O.DIALECTS
    p = sum(1 for d in ds if O.passed_on(r["id"], res.get(d, [])))
    return "d" if p == len(ds) else ("h" if p else "o")

def main(vdir):
    rows = O.load_manifest()
    res = O.load_results(vdir, "conformance")
    out = {a: {} for a in AREAS}
    for r in rows:
        a = r.get("area")
        if a not in out: continue
        f = r.get("src", "?").split(":")[0].removesuffix(".rb").removesuffix("_test")
        out[a].setdefault(f, []).append(code(r, res))
    data = [[a, [[f, "".join(sorted(c, key=ORDER.index))] for f, c in sorted(fs.items())]] for a, fs in out.items()]
    print(json.dumps(data, separators=(",", ":")))

if __name__ == "__main__":
    main(sys.argv[1])
