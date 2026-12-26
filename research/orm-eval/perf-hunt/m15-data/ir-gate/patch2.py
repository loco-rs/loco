import sys,re
p=sys.argv[1]; s=open(p).read()
for n in ("b1","b2","b3","b4","b5"):
    i=s.index(f"let {n} = {{"); j=s.index("for _ in 0..RUNS",i)
    s=s[:j]+f'for _ in 0..runs_for("{n}")'+s[j+len("for _ in 0..RUNS"):]
    k=f'eprintln!("  {n} samples {{samples:.1?}}");'
    assert k in s,n
    s=s.replace(k,k+f'\n        if std::env::var("BENCH_EXIT").as_deref()==Ok("{n}") {{ std::process::exit(0); }}',1)
for n in ("c5","c7"):
    k=f'eprintln!("  {n} samples {{samples:.1?}}");'
    assert k in s,n
    s=s.replace(k,k+f'\n        if std::env::var("BENCH_EXIT").as_deref()==Ok("{n}") {{ std::process::exit(0); }}',1)
k='eprintln!("  {} samples {samples:.1?}", $name);'
assert k in s
s=s.replace(k,k+'\n        if std::env::var("BENCH_EXIT").as_deref()==Ok($name) { std::process::exit(0); }',1)
open(p,"w").write(s)
