"""gapslugs.py : map each conformance test fn to the known_gap slug its stub names."""
import os, re
ROOT = os.path.join(os.path.dirname(__file__), "../../../../loco-orm-conformance/tests")
FN = re.compile(r"async fn ([a-z0-9_]+)\s*\(")
GAP = re.compile(r'(?:known_)?gap\("([a-z0-9:_\-.]+)"')
def slugs():
    out = {}
    for d, _, fs in os.walk(ROOT):
        for f in fs:
            if not f.endswith(".rs"): continue
            t = open(os.path.join(d, f), errors="replace").read()
            pos = [(m.start(), m.group(1)) for m in FN.finditer(t)]
            for i, (p, name) in enumerate(pos):
                body = t[p: pos[i + 1][0] if i + 1 < len(pos) else len(t)]
                g = GAP.search(body)
                if g: out[name] = g.group(1)
    return out
if __name__ == "__main__":
    import json; print(json.dumps(slugs()))
