import sqlite3, sys, uuid, random
random.seed(1)
c = sqlite3.connect(sys.argv[1]); loco = len(sys.argv) > 2 and sys.argv[2] == 'loco'
T = "2026-01-01 00:00:00.000000"
c.execute("pragma foreign_keys=off")
for i in range(1, 51):
    if loco: c.execute("insert into users(id,pid,email,password,api_key,name,created_at,updated_at) values(?,?,?,?,?,?,?,?)",(i,str(uuid.uuid4()),f"u{i}@x.io","x",f"k{i}",f"User {i}",T,T))
    else: c.execute("insert into users(id,email,name,created_at,updated_at) values(?,?,?,?,?)",(i,f"u{i}@x.io",f"User {i}",T,T))
for i in range(1, 21): c.execute("insert into tags(id,name,created_at,updated_at) values(?,?,?,?)",(i,f"tag{i}",T,T))
cid = 1
for p in range(1, 1001):
    pub = f"2026-06-{1+p%28:02d} {p%24:02d}:00:00.000000"
    c.execute("insert into posts(id,title,slug,content,published_at,comments_count,author_id,created_at,updated_at) values(?,?,?,?,?,?,?,?,?)",(p,f"Post {p}",f"post-{p}","lorem ipsum "*40,pub,5,1+p%50,T,T))
    for k in random.sample(range(1,21),3): c.execute("insert into posts_tags values(?,?)",(p,k))
    for k in range(5):
        c.execute("insert into comments(id,body,post_id,author_id,created_at,updated_at) values(?,?,?,?,?,?)",(cid,"nice post "*5,p,1+(p+k)%50,T,T)); cid+=1
c.commit(); print("seeded")
