import subprocess,os,resource,sys,json
T='/home/user/orm-bench-target'
PG='postgres://orm:orm@localhost'
def mk(n): subprocess.run(['su','postgres','-c',f"psql -qc 'drop database if exists m6_{n}' -c 'create database m6_{n} owner orm'"],capture_output=True)
def run(label,binp,env,n):
    mk(n)
    e=dict(os.environ,BENCH_BACKEND='postgres',BENCH_PG_URL=f'{PG}/m6_{n}',BENCH_OPS_ONLY='c1',BENCH_OPS_RUNS='5',**env)
    r0=resource.getrusage(resource.RUSAGE_CHILDREN)
    p=subprocess.run(['taskset','-c','0',binp],env=e,capture_output=True,text=True)
    r1=resource.getrusage(resource.RUSAGE_CHILDREN)
    c1=[l for l in p.stderr.splitlines() if 'c1 samples' in l]
    print(label,c1[0].strip() if c1 else p.stderr[-200:],'minflt',r1.ru_minflt-r0.ru_minflt,'utime',round(r1.ru_utime-r0.ru_utime,2),'stime',round(r1.ru_stime-r0.ru_stime,2),flush=True)
lo=T+'/zen/release/bench'; rh=T+'/sqlx-raw/release/bench_extra'
for i in range(2):
    run('loco       ',lo,{'BENCH_MODE':'extra'},'x')
    run('loco trim0 ',lo,{'BENCH_MODE':'extra','MALLOC_TRIM_THRESHOLD_':'1073741824','MALLOC_TOP_PAD_':'67108864'},'x')
    run('raw held   ',rh,{'BENCH_RAW_CONN':'1','BENCH_POOL_CHECK':'off'},'x')
