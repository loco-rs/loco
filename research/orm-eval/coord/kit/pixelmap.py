"""pixelmap.py VERIFY_DIR [STATUS_DATA] -> JSON for the status page's pixel map.

One pixel = one in-scope Rails test (manifest row), as two characters: a code and a
unit index (base 36, "-" when none). Codes:
  d done (passes on every database it applies to)
  w being worked on now by a unit (blinks)   x queued next for a unit (yellow)
  t built, no Rails trace yet (deferred: the feature exists, the oracle trace is missing, D960)
  r ported, not yet run on some database (added after that database's last run), nothing failed
  s ran, but every check was skipped on some database (volatile/opaque, or Rails skips it there): not a pass
  o failing (a run on a database it applies to failed)
  u untriaged
Not-applicable rows are left out of the areas and returned as one list at the end.
Unit assignments ("work" in coord/status-data.json) match rows by area:, file:,
slug: (the known_gap slug in the test stub), prefix: (slug prefix) or deferred:
(the feature of a deferred(<feature>) row).
"""
import json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../../../../scripts/orm")); sys.path.insert(0, HERE)
import ormlib as O
import gapslugs

AREAS = ["associations", "querying", "migrations", "persistence", "arel",
         "transactions", "validations", "callbacks", "attributes", "misc", "serialization",
         "adapters", "encryption", "fixtures"]
ORDER = "dwxtrsou"

def code(r, res):
    kind = (O.parse_status(r["status"]) or ("untriaged",))[0]
    if kind == "untriaged": return "u"
    if kind == "na": return "n"
    if kind == "deferred": return "t"
    ds = r.get("dialects") or O.DIALECTS
    st = []
    for d in ds:
        vals = [run[r["id"]] for run in res.get(d, []) if r["id"] in run]
        st.append("notrun" if not vals else "ok" if all(v == "ok" for v in vals)
                  else "skip" if all(v in ("ok", "skipped") for v in vals) else "fail")
    if all(x == "ok" for x in st): return "d"
    if "fail" in st: return "o"
    if "notrun" in st: return "r"
    return "s"

def matches(m, area, file, slug, feat=""):
    k, v = m.split(":", 1)
    return (k == "area" and area == v) or (k == "file" and file == v) or \
           (k == "slug" and slug == v) or (k == "prefix" and slug.startswith(v)) or \
           (k == "deferred" and feat == v)

def main(vdir, sdata):
    work = json.load(open(sdata)).get("work", [])
    rows, res, slugs = O.load_manifest(), O.load_results(vdir, "conformance"), gapslugs.slugs()
    # A verify that ran one database only (v116: SQLite) has no results for the others:
    # take each missing database from the newest earlier verify that has it, so a row
    # is not shown open just because its other database was not run this time.
    vroot, vn = os.path.split(os.path.normpath(vdir))
    src = {d: int(vn) for d in res}
    for n in sorted((int(x) for x in os.listdir(vroot) if x.isdigit() and int(x) < int(vn)), reverse=True):
        missing = [d for d in O.DIALECTS if d not in res]
        if not missing: break
        old = O.load_results(os.path.join(vroot, str(n)), "conformance")
        for d in missing:
            if d in old: res[d], src[d] = old[d], n
    out, na = {a: {} for a in AREAS}, {}
    for r in rows:
        a = r.get("area")
        if a not in out: continue
        f = r.get("src", "?").split(":")[0].removesuffix(".rb").removesuffix("_test")
        c, u = code(r, res), "-"
        if c == "n":
            na[f"{a} · {f}"] = na.get(f"{a} · {f}", 0) + 1; continue
        if c in "ou":
            s = slugs.get(r["id"], "")
            st = O.parse_status(r["status"]) or ("",)
            ft = st[1] if st[0] == "deferred" else ""
            for i, w in enumerate(work):
                if any(matches(m, a, f, s, ft) for m in w["now"]): c, u = "w", "0123456789abcdefghijklmnopqrstuvwxyz"[i]; break
                if any(matches(m, a, f, s, ft) for m in w["next"]): c, u = "x", "0123456789abcdefghijklmnopqrstuvwxyz"[i]; break
        out[a].setdefault(f, []).append(c + u)
    areas = [[a, [[f, "".join(sorted(cs, key=lambda p: ORDER.index(p[0])))] for f, cs in sorted(fs.items())]] for a, fs in out.items()]
    print(json.dumps({"areas": areas, "na": sorted(na.items()), "units": [w["unit"] for w in work], "src": src}, separators=(",", ":")))

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else os.path.join(HERE, "../status-data.json"))
