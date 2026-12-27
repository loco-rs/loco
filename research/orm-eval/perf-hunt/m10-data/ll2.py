import re,subprocess,sys,collections
f=sys.argv[1]; names=[];lines=[]
cur=None;n=0
for l in open(f,errors="replace"):
    if l.startswith("define"):
        m=re.search(r"@([^\s(]+)\(",l) or re.search(r'@"([^"]+)"\(',l)
        cur=m.group(1) if m else "?"; n=1
    elif cur is not None:
        n+=1
        if l.startswith("}"): names.append(cur);lines.append(n);cur=None
dm=subprocess.run(["c++filt","-r"],input="\n".join(names),capture_output=True,text=True).stdout.split("\n")
def strip(s):
    s=re.sub(r"\[[0-9a-f]{16}\]","",s)
    out=[];d=0
    for ch in s:
        if ch=="<":
            d+=1
            if d==1: continue
        if ch==">" and d>0:
            d-=1
            if d==0: continue
        if d==0: out.append(ch)
    return re.sub(r"::+","::","".join(out))
def crate(s):
    s=re.sub(r"\[[0-9a-f]{16}\]","",s)
    if s.startswith("core::ptr::drop_glue") or s.startswith("<core") or s.startswith("core"):
        m2=re.findall(r"\b(loco_orm|loco_rs|sqlx_core|sqlx_sqlite|sqlx_postgres|axum|tokio|tower|hyper|serde_json|tera|blog|sea_orm)(?=::)",s)
        if m2: return "core<"+m2[0]+">"
    m=re.findall(r"\b(loco_orm|loco_rs|sqlx_core|sqlx_sqlite|sqlx_postgres|sqlx|axum|tokio|tower|tower_http|hyper|serde_json|serde|tera|blog|core|alloc|std|tracing|futures_util|futures_core|chrono|uuid|sea_orm|http|bytes|regex)(?=::)",s)
    return m[0] if m else "other"
tot=sum(lines);print("total define lines",tot,"functions",len(lines))
bycr=collections.Counter();bycrn=collections.Counter()
grp=collections.defaultdict(lambda:[0,0]);grp_cr={}
for d,n in zip(dm,lines):
    c=crate(d);bycr[c]+=n;bycrn[c]+=1
    g=strip(d)[:150];grp[g][0]+=n;grp[g][1]+=1;grp_cr[g]=c
print("\nby first-named crate (lines, fns):")
for c,n in bycr.most_common(10):print(f"  {c:14} {n:8} {100*n/tot:5.1f}% {bycrn[c]}")
print("\ntop generic items (lines, instantiations):")
for g,(n,k) in sorted(grp.items(),key=lambda x:-x[1][0])[:int(sys.argv[2]) if len(sys.argv)>2 else 40]:
    print(f"{n:8} {100*n/tot:4.1f}% x{k:<4} [{grp_cr[g]}] {g}")
