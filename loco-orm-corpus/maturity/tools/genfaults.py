import tomllib, json
M='/home/user/loco/loco-orm-corpus/maturity/'
T=tomllib.load(open(M+'taxonomy.toml','rb'))
E=T['E']['values']; apps=T['A']['values']
OPS=["single_read","streamed_read","single_write","bulk_write","transaction","savepoint","preload","migration"]
DIA=["sqlite","postgres","mysql"]
READ={"single_read","streamed_read","preload"}; WR={"single_write","bulk_write"}; TX={"transaction","savepoint"}
NA=[]  # rows dropped with a reason
def host(e):
    if e=='none': return ['*']
    return [a for a,v in apps.items() if e in v.get('faults',[])]
def out(e,op,d):
    r=dict(errors=[],retryable=False,may_succeed=False,state='applied',unknown=False,ar='',note='')
    mig=op=='migration'; myddl=mig and d=='mysql'
    def conn_like(read_retry_note):
        if op in READ: r.update(errors=['ConnectionLost'],retryable=True,state='not-applied',may_succeed=True,note=read_retry_note)
        elif op in WR: r.update(errors=['ConnectionLost'],retryable=False,unknown=True,state='either',note='autocommit write: the server may have applied it; a multi-statement bulk write must be one transaction so that "either" means all rows or none')
        elif op in TX: r.update(errors=['ConnectionLost'],retryable=True,state='not-applied',note='the server rolls the transaction back on disconnect; retry means re-running the whole transaction body')
        else: r.update(errors=['ConnectionLost'],retryable=not myddl,state='partial-reported' if myddl else 'not-applied',note='mysql DDL commits implicitly' if myddl else 'migration transaction rolled back; runner lock released with the session')
    if e=='none': pass
    elif e=='conn.drop_before_stmt':
        r.update(errors=['ConnectionLost'],retryable=True,may_succeed=True,state='matches-result',ar='ConnectionFailed',note='nothing was sent; success is allowed only through the pool replacing the dead connection before the statement is written')
    elif e in('conn.drop_mid_stmt','server.restart'):
        conn_like('success allowed only if the spec declares automatic retry of reads outside a transaction (ActiveRecord: allow_retry)'); r['ar']='ConnectionFailed'
        if e=='server.restart': r['note']+='; after the server accepts again the pool serves a fresh query within 5 s'
    elif e=='conn.drop_mid_result':
        if op=='single_write':
            if d=='mysql': NA.append((op,e,d,'fault-not-injectable','no RETURNING: a mysql write has a single completion packet; covered by conn.drop_mid_stmt')); return None
            r.update(errors=['ConnectionLost'],retryable=False,unknown=True,state='either',ar='ConnectionFailed',note='write with RETURNING: rows began to arrive, completion unseen')
        else:
            r.update(errors=['ConnectionLost'],retryable=True,state='not-applied',ar='ConnectionFailed',note='rows already yielded stay yielded; the error arrives as a stream item or as the call result; retry means restarting the read' )
    elif e=='conn.drop_mid_tx':
        if mig: conn_like('')
        else: r.update(errors=['ConnectionLost'],retryable=True,state='not-applied',ar='ConnectionFailed',note='cut between statement i and i+1 for every i; no statement of the unit survives')
        r['ar']='ConnectionFailed'
    elif e=='conn.drop_during_commit':
        r.update(errors=['ConnectionLost'],retryable=False,unknown=True,state='either',ar='ConnectionFailed',note='the error must report that the commit outcome is unknown; after_commit hooks must not run')
    elif e=='conn.blackhole':
        conn_like('ends by the client deadline (5 s), never by waiting for TCP; the connection is discarded, not returned to the pool'); r['may_succeed']=False
        if op not in READ: r['note']=(r['note']+'; ends by the client deadline (5 s); connection discarded')
    elif e=='net.delay': r['note']='must succeed; no timeout may fire below its configured value'
    elif e=='server.down':
        r.update(errors=['ConnectionLost','PoolTimeout'],retryable=True,state='not-applied',ar='ConnectionNotEstablished',note='nothing was sent; error within acquire timeout + 1 s')
    elif e=='deadlock':
        r.update(errors=['Deadlock'],retryable=True,state='not-applied',ar='Deadlocked',note='the victim\'s whole transaction is rolled back by the server, savepoints included: the ORM must drop its savepoint stack; the other party completes')
    elif e=='serialization_failure':
        r.update(errors=['SerializationFailure'],retryable=True,state='not-applied',ar='SerializationFailure',note='may be raised by any statement or by COMMIT; at COMMIT the outcome is known: not committed')
    elif e=='lock_timeout':
        st='not-applied'; n='postgres: the transaction is aborted until rollback or rollback-to-savepoint' if d=='postgres' else 'mysql: only the statement is rolled back, the transaction stays open and usable (innodb_rollback_on_timeout off)'
        if myddl: st='partial-reported'; n='metadata-lock wait (lock_wait_timeout); earlier DDL of the migration is already committed'
        r.update(errors=['LockTimeout'],retryable=True,state=st,ar='LockWaitTimeout',note=n)
    elif e=='stmt_timeout':
        if d=='mysql' and op in('single_write','bulk_write','migration'):
            NA.append((op,e,d,'fault-not-injectable','max_execution_time applies to read-only SELECT only')); return None
        n='postgres 57014; the transaction is aborted until rollback' if d=='postgres' else 'mysql 3024 on the SELECT; the transaction stays open'
        r.update(errors=['StatementTimeout'],retryable=False,state='not-applied',ar='QueryCanceled' if d=='postgres' else 'StatementTimeout',note=n)
    elif e=='sqlite.busy':
        r.update(errors=['LockTimeout'],retryable=True,state='not-applied',ar='StatementTimeout',note='ActiveRecord maps SQLite3::BusyException to StatementTimeout (sqlite3_adapter.rb:739-740): mapping entry needed'+('; reads block only in rollback-journal mode, in WAL the read must succeed' if op in READ else ''))
        if op in READ: r['may_succeed']=True
    elif e=='sqlite.busy_snapshot':
        r.update(errors=['SerializationFailure'],retryable=True,may_succeed=True,state='matches-result',ar='StatementTimeout',note='cannot arise if write transactions begin with BEGIN IMMEDIATE; then the scenario must succeed. busy_timeout does not resolve it')
    elif e.startswith('violation.'):
        k=e.split('.')[1]
        var={'unique':'UniqueViolation','fk':'ForeignKeyViolation','not_null':'NotNullViolation','check':'CheckViolation','exclusion':'ExclusionViolation'}[k]
        ar={'unique':'RecordNotUnique','fk':'InvalidForeignKey','not_null':'NotNullViolation','check':'CheckViolation','exclusion':'ExclusionViolation'}[k]
        n={'single_write':'the statement changes nothing','bulk_write':'no row of the whole call remains, across chunks','transaction':'the failing statement changes nothing; postgres aborts the transaction (see C.tx.failed), mysql and sqlite leave it usable; if the body returns the Err everything rolls back','savepoint':'rollback to the savepoint restores a usable transaction on every dialect','migration':'adding a constraint or index over violating rows'}[op]
        if k=='fk' and d=='postgres' and op in TX: n+='; a deferred constraint raises at COMMIT'
        if k=='fk' and d=='sqlite': n+='; requires PRAGMA foreign_keys = ON on every pooled connection; sqlite does not name the constraint'
        r.update(errors=[var],retryable=False,state='partial-reported' if myddl else 'not-applied',ar=ar,note=n)
    elif e=='race.unique':
        if op=='single_write': r.update(errors=['UniqueViolation'],state='applied-once',ar='RecordNotUnique',note='exactly one task succeeds; find_or_create and create_or_find return the winner\'s row with no error')
        elif op=='bulk_write': r.update(errors=['Deadlock'] if d=='mysql' else [],retryable=d=='mysql',may_succeed=True,state='applied-once',ar='RecordNotUnique',note='concurrent upserts of the same keys: every key present once'+('; mysql may pick a deadlock victim on gap locks' if d=='mysql' else ''))
        else: r.update(errors=['UniqueViolation']+(['Deadlock'] if d=='mysql' else []),may_succeed=True,state='applied-once',ar='RecordNotUnique',note='is_retryable is true only for Deadlock')
    elif e=='race.fk':
        r.update(errors=['ForeignKeyViolation']+(['Deadlock','LockTimeout'] if d=='mysql' else [])+(['LockTimeout'] if d=='sqlite' else []),may_succeed=True,state='invariant-only',ar='InvalidForeignKey',note='no orphan child afterwards; is_retryable true only for Deadlock and LockTimeout')
    elif e=='race.stale':
        r.update(errors=['Stale'],state='applied-once',ar='StaleObjectError',note='exactly one update lands; the loser must reload, blind retry is wrong')
    elif e=='race.lost_update':
        extra=[]
        if op=='transaction': extra={'postgres':['SerializationFailure'],'mysql':['Deadlock'],'sqlite':['LockTimeout','SerializationFailure']}[d]
        r.update(errors=extra,retryable=bool(extra),may_succeed=True,state='invariant-only',ar='',note='final value equals the number of operations that returned Ok')
    elif e=='race.double_claim':
        r.update(errors=['LockTimeout'] if d=='sqlite' else [],retryable=d=='sqlite',may_succeed=True,state='invariant-only',note='every row claimed exactly once'+('; sqlite has no SKIP LOCKED: the declared strategy serialises claimers' if d=='sqlite' else ''))
    elif e=='pool.exhausted':
        r.update(errors=['PoolTimeout'],retryable=True,state='not-applied',ar='ConnectionTimeoutError',note='nothing was sent; error within acquire timeout + 250 ms; a waiter whose future is dropped leaves the queue')
    elif e=='pool.closed':
        r.update(errors=['PoolClosed'],retryable=False,may_succeed=True,state='matches-result',note='operations already holding a connection may finish; waiters get the error; no hang')
    elif e=='read_only_write':
        r.update(errors=['ReadOnly'],retryable=False,state='not-applied',ar='ReadOnlyError',note='typed, names the executor as read-only; ideally raised before any SQL is sent')
    elif e=='schema.changed_under_cache':
        r.update(errors=['Database','Decode'],retryable=False,may_succeed=True,state='matches-result',ar='PreparedStatementCacheExpired' if d=='postgres' else '',note='added column: must succeed; changed type or dropped column: success after re-prepare or a typed error; never a row decoded into the wrong fields')
    elif e=='packet_too_large':
        r.update(errors=['Database','ConnectionLost'],retryable=False,state='not-applied',note='the pool recovers even if the server closed the connection')
    elif e=='migration.interrupted':
        if myddl: r.update(errors=['MigrationDirty'],may_succeed=True,state='partial-reported',note='observed on the next runner: it names the half-applied migration or completes it; never silently re-applies or skips')
        else: r.update(errors=[],may_succeed=True,state='not-applied',note='observed on the next runner: schema and versions table unchanged by the dead run, lock not held, rerun succeeds')
    elif e=='migration.failed_stmt':
        r.update(errors=['Database'],state='partial-reported' if myddl else 'not-applied',note='version not recorded'+('; mysql: earlier DDL stays, the error names the migration and the failed statement index' if myddl else '')+('; sqlite: a table rebuild inside the migration is rolled back whole' if d=='sqlite' else ''))
    elif e=='migration.concurrent_runner':
        r.update(errors=['MigrationLocked'],retryable=True,may_succeed=True,state='applied-once',ar='ConcurrentMigrationError',note='the second runner waits and finds nothing pending, or fails typed; each migration is applied exactly once')
    else: raise SystemExit(e)
    return r
ap=json.load(open('app.json')); DE={tuple(x) for x in ap['DE']}
rows=[]
for e,v in E.items():
    for op in OPS:
        if op not in v['op']: continue
        for d in DIA:
            if ('D.'+d,'E.'+e) not in DE: continue
            r=out(e,op,d)
            if r is None: continue
            if e in('race.unique','race.stale') and op=='single_write': pass
            rows.append((op,e,d,r))
def q(s): return json.dumps(s,ensure_ascii=False)
L=[]
for op,e,d,r in rows:
    f=[f'id = {q("FLT."+op+"."+e+"."+d)}',f'op = {q(op)}',f'e = {q(e)}',f'd = {q(d)}',f'errors = {q(r["errors"])}'.replace('", "','", "'),f'retryable = {str(r["retryable"]).lower()}',f'may_succeed = {str(r["may_succeed"] or not r["errors"]).lower()}',f'state = {q(r["state"])}',f'outcome_unknown = {str(r["unknown"]).lower()}',f'ar = {q(r["ar"])}',f'apps = {q(host(e))}',f'note = {q(r["note"])}']
    L.append('  { '+', '.join(f)+' },')
canc=[]
for op in OPS:
    for d in DIA:
        st={'single_read':'not-applied','streamed_read':'not-applied','preload':'not-applied','single_write':'either','bulk_write':'either','transaction':'not-applied','savepoint':'not-applied','migration':'partial-reported' if d=='mysql' else 'not-applied'}[op]
        n={'single_read':'','streamed_read':'drop of the stream itself after n rows is the same scenario','preload':'dropped between statement i and i+1 for every i','single_write':'one statement: applied whole or not at all','bulk_write':'all rows or none, across chunks','transaction':'dropped before COMMIT is written: rolled back; dropped after COMMIT is written: either, and the connection is discarded','savepoint':'outer transaction remains usable only if the caller still holds it; otherwise rolled back','migration':'runner lock released'}[op]
        canc.append('  { '+f'id = {q("CAN."+op+"."+d)}, op = {q(op)}, d = {q(d)}, state = {q(st)}, note = {q(n)}'+' },')
hdr=open('faults_head.toml').read()
nal='\n'.join('  { '+f'op = {q(a)}, e = {q(b)}, d = {q(c)}, reason = {q(x)}, why = {q(y)}'+' },' for a,b,c,x,y in NA)
open(M+'faults.toml','w').write(hdr+'\n[faults]\nrows = [\n'+'\n'.join(L)+'\n]\n\n# Rows of op × E × dialect that the E value admits in general but that cannot be produced.\nnot_applicable = [\n'+nal+'\n]\n\n[cancellation]\n# C.cancel × operation class × dialect (pass criterion 8). No error value exists: the future is gone.\n# Every row: for every k (taxonomy C.cancel.params) the connection is back in the pool with no open\n# transaction, or closed; never returned mid-protocol; a fresh query then succeeds; invariants hold.\nrows = [\n'+'\n'.join(canc)+'\n]\n')
t=tomllib.load(open(M+'faults.toml','rb'))
print(len(t['faults']['rows']),len(t['faults']['not_applicable']),len(t['cancellation']['rows']))
import collections
print(collections.Counter(r['d'] for r in t['faults']['rows'])); print(collections.Counter(r['op'] for r in t['faults']['rows']))
vs=set(t['variants']); used={x for r in t['faults']['rows'] for x in r['errors']}; print(used-vs, 'unhosted',{r['e'] for r in t['faults']['rows'] if not r['apps']})
print(collections.Counter(r['retryable'] for r in t['faults']['rows'] if r['errors']))
