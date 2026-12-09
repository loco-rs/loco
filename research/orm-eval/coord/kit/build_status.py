"""build_status.py VERIFY_DIR : regenerate coord/orm-status.html from the template,
coord/status-data.json (verify number, as-of line, trend history, units, KPIs) and
the pixel map of VERIFY_DIR. Edit status-data.json, never the generated HTML."""
import json, os, re, subprocess, sys
C = os.path.join(os.path.dirname(__file__), "..")
d = json.load(open(os.path.join(C, "status-data.json")))
pm = subprocess.run([sys.executable, os.path.join(C, "kit/pixelmap.py"), sys.argv[1]], capture_output=True, text=True, check=True).stdout.strip()
t = open(os.path.join(C, "orm-status.template.html")).read()
J = lambda v: json.dumps(v, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")
for k, v in {"VERIFY": str(d["verify"]), "ASOF": J(d["asof"]), "PM": pm, "HIST": J(d["hist"]), "UNITS": J(d["units"]), "KPIS": J(d["kpis"])}.items():
    t, n = re.subn(rf"/\*{k}\*/.*?/\*{k}\*/", lambda m: f"/*{k}*/{v}/*{k}*/", t, flags=re.S)
    assert n == 1, k
open(os.path.join(C, "orm-status.html"), "w").write(t)
print("ok", len(t))
