import re,os,shutil
for st in ("loco","sea"):
    d=f"{st}-pf"; os.makedirs(d+"/src",exist_ok=True)
    shutil.copy(f"{st}/Cargo.toml",d); shutil.copy(f"{st}/Cargo.lock",d)
    s=open(f"{st}/src/lib.rs").read()
    mods=[]
    if st=="loco":
        parts=[p for p in re.split(r"\n(?=#\[model\])",s.split("use loco_orm::prelude::*;\n",1)[1]) if p.strip()]
        for k,p in enumerate(parts):
            m=f"item{k:02d}"; mods.append(m)
            open(f"{d}/src/{m}.rs","w").write("use crate::*;\nuse loco_orm::prelude::*;\n\n"+p.strip()+"\n")
        open(f"{d}/src/lib.rs","w").write("#![allow(dead_code)]\n"+"".join(f"pub mod {m};\npub use {m}::*;\n" for m in mods))
    else:
        for k,m in enumerate(f"item{i:02d}" for i in range(30)):
            mods.append(m)
            i=s.index(f"pub mod {m} {{"); j=s.index("\n}\n",i)
            body=s[i:j].split("\n",1)[1]
            body="\n".join(l[4:] if l.startswith("    ") else l for l in body.split("\n"))
            open(f"{d}/src/{m}.rs","w").write(body.strip()+"\n")
        open(f"{d}/src/lib.rs","w").write("#![allow(dead_code)]\n"+"".join(f"pub mod {m};\n" for m in mods))
