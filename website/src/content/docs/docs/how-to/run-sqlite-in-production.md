---
title: Run SQLite in production
description: What Loco's SQLite defaults do, the single-writer caveat, backing up with Litestream, and running without Redis using the SQL queue and the database cache.
sidebar:
  order: 33
---

Goal: run an app on one server with one SQLite file as its database, job queue and cache, and keep that file backed up. Rails 8 takes the same route.

## 1. Point the app at a file

```yaml
# config/production.yaml
database:
  uri: sqlite:///var/lib/myapp/app.sqlite?mode=rwc
  enable_logging: false
  min_connections: 1
  max_connections: 8
  connect_timeout: 5000
  idle_timeout: 300000

workers:
  mode: BackgroundQueue

queue:
  kind: Sqlite
  uri: sqlite:///var/lib/myapp/queue.sqlite?mode=rwc

cache:
  kind: Database
```

Put the file on a persistent volume, not in the container's writable layer. The `queue` block is read only with `mode: BackgroundQueue`; the config `loco new` writes has `BackgroundAsync` unless you chose a queue. The job queue gets its own file so job polling never competes with your requests for the app database's write lock. You can also point it at the app file.

## 2. What Loco sets on every connection

Loco applies these PRAGMAs to every connection of the app database pool and of the SQLite queue pool, not only the first one. An app database in memory (`sqlite::memory:`) gets only `busy_timeout` and `foreign_keys`:

| PRAGMA | Value | Why |
|---|---|---|
| `journal_mode` | `WAL` | Readers do not block the writer, and the writer does not block readers. |
| `synchronous` | `NORMAL` | Safe with WAL: a power cut can lose the last commits but not corrupt the file. |
| `busy_timeout` | `5000` | A writer that finds the lock taken waits up to 5 seconds instead of failing with `database is locked`. The app's own writers in one process take turns in the order they came, and wait up to this long for their turn. The time it waited for its turn counts, so a statement waits 5 seconds in all, also when another program holds the lock. Reads go on meanwhile, even when waiting writers have every connection of the pool. |
| `foreign_keys` | `ON` | SQLite ignores foreign keys unless asked, per connection. |
| `journal_size_limit` | `67108864` | Keeps the WAL file from staying huge after a big write. |
| `mmap_size` | `134217728` | Memory-mapped reads. |
| `cache_size` | `2000` | Pages of page cache per connection. |

Override or add PRAGMAs in config. Your values win over the defaults:

```yaml
database:
  sqlite:
    pragmas:
      synchronous: FULL
      cache_size: "-20000" # a negative number is KiB
      temp_store: MEMORY

queue:
  kind: Sqlite
  uri: sqlite:///var/lib/myapp/queue.sqlite?mode=rwc
  pragmas:
    synchronous: FULL
```

Loco also turns off SQLite's count of the memory it uses, before the first connection, as SQLite recommends: counting takes one lock for the whole process, and queries on several threads wait for it. `PRAGMA soft_heap_limit`, `PRAGMA hard_heap_limit` and `sqlite3_memory_used()` therefore have no effect. To limit SQLite's memory, set `cache_size`. The count stays on when other code opened a SQLite database before Loco did.

`database.run_on_start` runs a SQL string once, after the pool is up, and so only on one connection. Use `sqlite.pragmas` for settings.

## 3. The single-writer caveat

SQLite lets many connections read at once but only one write at a time, per file. With WAL and `busy_timeout`, writers wait for each other instead of failing. Within one process the writes of the app's database pools are served first come, first served, so none is passed over under load; between processes, and between the app and the job queue, SQLite decides who is next. That is fine for the traffic a single server handles. What goes wrong:

- **Long transactions.** A transaction that holds the write lock while it calls an HTTP API stalls every other writer. Keep write transactions short, and do slow work before you begin them.
- **Big pools.** More connections do not mean more writes. `max_connections` of 5 to 10 is plenty.
- **More than one machine.** The file lives on one disk. Do not put it on a network filesystem and do not run two app servers against it. If you need that, use Postgres.
- **Multiple processes on one machine are fine**, for example a web process and a worker process that share the same file.
- **Jobs and transactions.** With the queue in its own file, a job queued inside `transaction(..)` is stored just after the commit. Point `queue.uri` at the app's file to store both in one transaction, at the price of the worker's writes sharing its write lock. See [inside a transaction](/docs/how-to/add-worker#inside-a-transaction).

## 4. Back up with Litestream

[Litestream](https://litestream.io) streams the WAL to object storage (S3, GCS, Azure, SFTP, a local path) continuously, so you can restore to within a second or so of the last write. Copying the `.sqlite` file by hand while the app runs is not a backup: you miss the WAL.

```yaml
# litestream.yml
dbs:
  - path: /var/lib/myapp/app.sqlite
    replicas:
      - url: s3://my-bucket/myapp/app
  - path: /var/lib/myapp/queue.sqlite
    replicas:
      - url: s3://my-bucket/myapp/queue
```

Credentials come from `LITESTREAM_ACCESS_KEY_ID` and `LITESTREAM_SECRET_ACCESS_KEY` (or the usual AWS variables). For an S3-compatible provider other than AWS (MinIO, R2, Backblaze B2), add `endpoint` and, for MinIO, `force-path-style: true` to each replica:

```yaml
      - url: s3://my-bucket/myapp/app
        endpoint: http://minio:9000
        force-path-style: true
```

Skip the queue entry if you do not mind losing queued jobs, or if your jobs are recreated on boot.

### As a sidecar

The Dockerfile from `cargo loco generate deployment docker` builds the app image only. Run Litestream next to it with the same volume:

```yaml
# docker-compose.yml
services:
  app:
    build: .
    command: ["start", "--all"]
    env_file: .env.production # HOST, the secrets and the other variables your config reads
    environment:
      LOCO_ENV: production
      DATABASE_URL: sqlite:///data/app.sqlite?mode=rwc
    volumes:
      - data:/data
  litestream:
    image: litestream/litestream
    command: ["replicate"]
    volumes:
      - data:/data
      - ./litestream.yml:/etc/litestream.yml
    environment:
      LITESTREAM_ACCESS_KEY_ID: ${LITESTREAM_ACCESS_KEY_ID}
      LITESTREAM_SECRET_ACCESS_KEY: ${LITESTREAM_SECRET_ACCESS_KEY}
volumes:
  data:
```

`start --all` runs the server, the worker and the scheduler. The Dockerfile that `loco new` writes does the same without a `command`, after `db prepare`, and runs as a user who, inside `/app`, can write only to `storage` and `log`: leave `command` out there, mount the volume on `/app/storage`, and use that path in `DATABASE_URL` and in `litestream.yml`.

The `path` entries in `litestream.yml` must be the paths the Litestream container sees. Here that means `/data/app.sqlite` and `/data/queue.sqlite`, not the `/var/lib/myapp` paths above; set `queue.uri` to `sqlite:///data/queue.sqlite?mode=rwc` too. Both containers see the same files, and WAL mode is what makes it safe for Litestream to read them while the app writes.

### Inside the app image

To ship one container instead, add Litestream to the runtime stage of the generated Dockerfile and let it start the app with `-exec`, so that the container stops when the app does:

```dockerfile
FROM debian:trixie-slim
WORKDIR /usr/app
COPY --from=litestream/litestream:latest /usr/local/bin/litestream /usr/local/bin/litestream
COPY litestream.yml /etc/litestream.yml
# ... the COPY lines the generator wrote, without its ENTRYPOINT and CMD ...
ENTRYPOINT ["litestream", "replicate", "-exec", "/usr/app/myapp-cli start --all"]
```

### Restore

On a new machine, before the app starts:

```sh
litestream restore -if-db-not-exists -if-replica-exists -config /etc/litestream.yml /var/lib/myapp/app.sqlite
```

The path must be one of the `path` entries in the config, and the command restores it from that entry's replica. Repeat it for each database. It does nothing when the file already exists or the replica is empty, so run it as the container's first step, and a fresh volume comes back with the data it had.

## 5. No Redis needed

| For | Instead of Redis |
|---|---|
| Background jobs | `queue.kind: Sqlite` (or `Postgres`). See [Choose a queue backend](/docs/how-to/choose-queue-backend). |
| A shared cache | `cache.kind: Database`. See [Use the cache](/docs/how-to/use-cache). |

Both keep their state in the database, so the Litestream backup above covers jobs and cached entries too.

## Reference

- `database.sqlite.pragmas`, `queue.pragmas`, `cache.kind: Database`: [Configuration reference](/docs/reference/configuration)
- Deploying the binary: [Deploy](/docs/how-to/deploy)
