import http.client, json, sys, threading, time
port, conc, secs = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3])
def run(name, mk):
    lat, errs, stop = [], [0], time.time() + secs
    lock = threading.Lock()
    def w(n):
        c = http.client.HTTPConnection("127.0.0.1", port); mine = []; i = 0
        while time.time() < stop:
            m, path, body = mk(n, i); i += 1
            t = time.perf_counter()
            try:
                c.request(m, path, body, {"Content-Type": "application/json"}); r = c.getresponse(); r.read()
                if r.status >= 400: errs[0] += 1
            except Exception: errs[0] += 1; c = http.client.HTTPConnection("127.0.0.1", port)
            mine.append(time.perf_counter() - t)
        with lock: lat.extend(mine)
    ts = [threading.Thread(target=w, args=(k,)) for k in range(conc)]
    t0 = time.time(); [t.start() for t in ts]; [t.join() for t in ts]; el = time.time() - t0
    lat.sort(); n = len(lat)
    print(f"{name:8} conc={conc} {n/el:8.0f} req/s  p50={lat[n//2]*1e3:6.2f}ms p99={lat[int(n*.99)]*1e3:6.2f}ms errors={errs[0]}", flush=True)
only = sys.argv[4] if len(sys.argv) > 4 else None
S = {
 "index": lambda n,i: ("GET", f"/api/posts?page={1+i%40}&per_page=20", None),
 "show": lambda n,i: ("GET", f"/api/posts/{1+(n*131+i)%1000}", None),
 "create": lambda n,i: ("POST", "/api/posts", json.dumps({"title": f"New {n}-{i}-{time.time_ns()}", "content": "hello world", "author_id": 1+i%50, "tags": [f"tag{1+i%20}", "fresh"], "publish": True})),
}
for k, f in S.items():
    if only in (None, k): run(k, f)
