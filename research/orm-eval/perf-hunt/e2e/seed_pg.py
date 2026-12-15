"""Same data as seed.py, as SQL on stdout for `psql`. usage: seed_pg.py [sea|rails]   (sea: join table is post_tags; rails: users has no pid/password/api_key)"""
import sys, uuid, random
random.seed(1)
join = 'post_tags' if len(sys.argv) > 1 and sys.argv[1] == 'sea' else 'posts_tags'
rails = len(sys.argv) > 1 and sys.argv[1] == 'rails'
T = "2026-01-01 00:00:00"
o = ["begin;"]
for i in range(1, 51):
    if rails: o.append(f"insert into users(id,email,name,created_at,updated_at) values({i},'u{i}@x.io','User {i}','{T}','{T}');")
    else: o.append(f"insert into users(id,pid,email,password,api_key,name,created_at,updated_at) values({i},'{uuid.uuid4()}','u{i}@x.io','x','k{i}','User {i}','{T}','{T}');")
for i in range(1, 21): o.append(f"insert into tags(id,name,created_at,updated_at) values({i},'tag{i}','{T}','{T}');")
cid = 1
for p in range(1, 1001):
    pub = f"2026-06-{1+p%28:02d} {p%24:02d}:00:00"
    o.append(f"insert into posts(id,title,slug,content,published_at,comments_count,author_id,created_at,updated_at) values({p},'Post {p}','post-{p}','{'lorem ipsum '*40}','{pub}',5,{1+p%50},'{T}','{T}');")
    for k in random.sample(range(1, 21), 3): o.append(f"insert into {join} values({p},{k});")
    for k in range(5):
        o.append(f"insert into comments(id,body,post_id,author_id,created_at,updated_at) values({cid},'{'nice post '*5}',{p},{1+(p+k)%50},'{T}','{T}');"); cid += 1
for t, n in (("users", 50), ("tags", 20), ("posts", 1000), ("comments", cid - 1)):
    o.append(f"select setval(pg_get_serial_sequence('{t}','id'), {n});")
o.append("commit;")
print("\n".join(o))
