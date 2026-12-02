# cms: multi-site content management

Corpus app spec, unit M-O1a. ORM-neutral: no Ruby, no Rust, no ORM API names. **Read Appendix A (shared conventions) before anything else.**

`NOW = 2024-10-27T01:30:00.000000Z`. In `Europe/Berlin` this is 03:30 CET, half an hour after the clocks went back: local wall time 02:00-02:59 occurred twice that night.

## 1. Domain

A hosted CMS serving a handful of sites since 2016: a page tree per site with immutable page versions, a blog with threaded comments, tags shared across content kinds, uploaded attachments with thumbnails, and redirects that accumulated with every slug change. Editors work in local time; publishing is scheduled.

**What it stresses** (PLAN §5A.3: self-referential trees, polymorphic associations, JSON columns, large text, scheduled publishing), expanded:
- **Self-referential trees**: a page tree with materialised path, depth, sibling position; subtree reads, breadcrumbs (recursive CTE), a 50-deep chain (S.deep_tree), moving a subtree, cycle rejection, `RESTRICT` on delete; threaded comments with `CASCADE`.
- **Polymorphic associations**: comments on posts or pages, taggings on posts, pages or attachments, an attachment's optional owner; closed type sets, preloading across types, existence invariants the database cannot enforce, cleanup on delete.
- **JSON columns**: `metadata` with nested objects, arrays, JSON `null` vs SQL NULL, a 2^53+1 integer, filters by path (dialect-specific SQL), partial updates.
- **Large text and blobs**: `longtext` version bodies up to 1 MiB with digests, MySQL's 64 KiB `TEXT` limit, empty vs NULL blobs, bytes containing 0x00.
- **Scheduled publishing**: due-time batch publish, local-time scheduling across a DST overlap and a DST gap, the circular page ↔ current version FK.
- Unicode slugs (NFC vs NFD), MySQL key-length limits worked around with a digest column, `LIKE` escaping, optimistic locking.

## 2. Schema

Ten tables. Logical types per A.7.

### 2.1 `sites`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| host | string(255) | no | | U; MySQL `utf8mb4_bin` |
| name | string(100) | no | | |
| default_locale | string(10) | no | `'en'` | |
| time_zone | string(64) | no | `'UTC'` | IANA name |
| settings | json | no | | always an object |
| created_at, updated_at | timestamp | no | | |

### 2.2 `authors`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| email | string(255) | no | | U `(site_id, email)`; stored lowercase |
| display_name | string(100) | no | | |
| role | enum_int{0:contributor, 1:editor, 2:admin} | no | `0` | |
| bio | text | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.3 `pages`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| parent_id | ref → pages | yes | | FK **RESTRICT**; self-reference; NULL = root |
| slug | string(200) | no | | NFC, see 2.11; MySQL `utf8mb4_bin` |
| path | string(2000) | no | | `/` + slugs from the root joined by `/`; e.g. `/about/team`; root pages `/<slug>`; MySQL `utf8mb4_bin` |
| path_digest | string(64) | no | | lowercase hex SHA-256 of the UTF-8 bytes of `path`; computed by the application |
| depth | int | no | `0` | root 0 |
| position | int | no | `0` | sibling order |
| title | string(255) | no | | |
| status | enum_native page_status(draft, scheduled, published, archived) | no | `'draft'` | |
| publish_at | timestamp | yes | | set iff status = scheduled |
| published_at | timestamp | yes | | |
| author_id | ref → authors | yes | | FK SET NULL |
| current_version_id | ref → page_versions | yes | | FK SET NULL; **circular** with `page_versions.page_id` (added after both tables exist) |
| template | string(50) | no | `'default'` | |
| metadata | json | no | | always valid JSON; may be `{}` or a JSON `null` literal (legacy) |
| lock_version | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

Indexes: U `(site_id, parent_id, slug)` (does **not** prevent two roots with the same slug because NULLs are distinct, A.7); U `(site_id, path_digest)` (what actually guarantees path uniqueness; `path` itself is too long to index on MySQL); IX `(site_id, status, publish_at)`; IX `(parent_id, position, id)`.

### 2.4 `page_versions` (immutable)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| page_id | ref → pages | no | | FK CASCADE |
| version_number | int | no | | U `(page_id, version_number)`; 1, 2, 3 … contiguous |
| title | string(255) | no | | |
| body | longtext | no | | Markdown, up to 1 MiB in shape rows; **[dialect-specific type name]** |
| body_format | enum_str(markdown, html) | no | `'markdown'` | |
| author_id | ref → authors | yes | | FK SET NULL |
| change_note | string(500) | yes | | |
| created_at | timestamp | no | | no `updated_at`: rows are never updated |

### 2.5 `posts`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| author_id | ref → authors | yes | | FK SET NULL |
| slug | string(200) | no | | U `(site_id, slug)`; MySQL `utf8mb4_bin` |
| title | string(255) | no | | |
| excerpt | string(500) | yes | | |
| body | mediumtext | no | | **[dialect-specific type name]** |
| status | enum_native page_status | no | `'draft'` | same native type as pages |
| publish_at | timestamp | yes | | |
| published_at | timestamp | yes | | IX `(site_id, status, published_at)` |
| comments_count | int | no | `0` | approved comments only |
| view_count | bigint | no | `0` | |
| metadata | json | yes | | NULL allowed here (unlike pages) |
| lock_version | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.6 `comments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| commentable_type | enum_str(Post, Page) | no | | polymorphic; IX `(commentable_type, commentable_id, created_at, id)` |
| commentable_id | bigint | no | | **no FK** (polymorphic) |
| parent_id | ref → comments | yes | | FK **CASCADE**; self-reference (threads) |
| author_name | string(100) | no | | |
| author_email | string(255) | yes | | |
| body | text | no | | |
| status | enum_int{0:pending, 1:approved, 2:spam, 3:deleted} | no | `0` | |
| ip_address | string(45) | yes | | IPv4 or IPv6 text |
| created_at, updated_at | timestamp | no | | |

### 2.7 `tags`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| name | string(100) | no | | display form, NFC |
| slug | string(100) | no | | U `(site_id, slug)`; MySQL `utf8mb4_bin`; see 2.11 |
| taggings_count | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.8 `taggings`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| tag_id | ref → tags | no | | FK CASCADE |
| taggable_type | enum_str(Post, Page, Attachment) | no | | polymorphic |
| taggable_id | bigint | no | | **no FK** |
| context | string(32) | no | `'tags'` | `tags` or `topics` |
| created_at | timestamp | no | | |

U `(tag_id, taggable_type, taggable_id, context)`; IX `(taggable_type, taggable_id)`.

### 2.9 `attachments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| attachable_type | enum_str(Post, Page) | yes | | polymorphic, optional (library items have no owner) |
| attachable_id | bigint | yes | | **no FK** |
| filename | string(255) | no | | may contain `%`, `_`, spaces, Unicode |
| content_type | string(100) | no | | |
| byte_size | bigint | no | | `CHECK (byte_size >= 0)`; files above 4 GiB exist (stored elsewhere) |
| checksum | string(64) | no | | hex SHA-256 of the original file |
| thumbnail | blob | yes | | small PNG or NULL; may be empty (0 bytes) |
| alt_text | string(500) | yes | | |
| created_at, updated_at | timestamp | no | | |

`CHECK ((attachable_type IS NULL AND attachable_id IS NULL) OR (attachable_type IS NOT NULL AND attachable_id IS NOT NULL))`.

### 2.10 `redirects`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| site_id | ref → sites | no | | FK CASCADE |
| from_path | string(2000) | no | | |
| from_path_digest | string(64) | no | | U `(site_id, from_path_digest)` |
| to_path | string(2000) | no | | |
| status_code | smallint | no | `301` | `CHECK (status_code IN (301, 302, 307, 308))` |
| hits | bigint | no | `0` | |
| last_hit_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.11 Text rules (used by `gen.rs` and every writing step)

- Slugs, tag names and paths are stored **NFC**. Lookup inputs are NFC-normalised by the application before querying; the database never normalises.
- **Tag slug** of a name: NFC; Unicode lowercase (full default case mapping, not ASCII-only; done in the application, never with SQL `lower()`); trim; runs of whitespace replaced by one `-`. Example: `Straße  Café` → `straße-café`.
- `path_digest`, `from_path_digest`: lowercase hex SHA-256 of the NFC UTF-8 bytes.
- `LIKE` patterns built from user input escape `\`, `%`, `_` with `\` and use `ESCAPE '\'` (MySQL: the literal is written `'\\'` because MySQL treats backslash in string literals as an escape unless `NO_BACKSLASH_ESCAPES`).

## 3. Relations

- A site **has many** authors, pages, posts, tags, attachments, redirects.
- A page **belongs to** a site, an optional parent page (self), an optional author, and an optional current version; **has many** child pages (ordered by `position`, `id`), versions, comments (as commentable), taggings and through them tags (as taggable), attachments (as attachable).
- A page version **belongs to** a page and an optional author.
- A post **belongs to** a site and optional author; **has many** comments, taggings → tags, attachments (polymorphic).
- A comment **belongs to** a commentable (closed set: Post, Page) and an optional parent comment; **has many** replies.
- A tag **has many** taggings and, through them, posts, pages and attachments (three typed has-many-through relations over one polymorphic table).
- An attachment **belongs to** an optional attachable (Post or Page) and **has many** taggings.

## 4. Invariants

| Id | Statement |
|---|---|
| cms.inv01 | A child page's `path` = parent `path` + `/` + `slug`, `depth` = parent depth + 1, same `site_id`; a root page's `path` = `/` + `slug`, `depth` = 0. |
| cms.inv02 | The parent chain of every page terminates (no cycles) within 900 steps (below MySQL's default `cte_max_recursion_depth` of 1000). |
| cms.inv03 | `status = 'scheduled'` ⇔ `publish_at IS NOT NULL` (pages and posts); `status = 'published'` ⇒ `published_at IS NOT NULL`. |
| cms.inv04 | A page's `current_version_id`, when set, is its own version with the highest `version_number`; a page with versions has a current version. |
| cms.inv05 | Version numbers of a page are contiguous: `max − min + 1 = count` (purging old versions keeps the newest ones). |
| cms.inv06 | `posts.comments_count` = approved comments on the post. |
| cms.inv07 | `tags.taggings_count` = its taggings rows. |
| cms.inv08 | A reply has the same commentable as its parent. |
| cms.inv09 | Every comment's commentable exists. |
| cms.inv10 | Every tagging's taggable exists, and belongs to the tag's site. |
| cms.inv11 | Every attachment's attachable, when set, exists and belongs to the attachment's site. |
| cms.inv12 | `path_digest` is unique per site and `pages.author_id` belongs to the page's site (the digest content itself is checked by `gen.rs` and the diff, not SQL). |

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows

**sites** (`created_at 2016-03-01T00:00:00Z + id days`)

| id | host | name | time_zone | settings |
|---|---|---|---|---|
| 1 | blog.example.test | Example Blog | Europe/Berlin | `{"comments":{"moderation":true},"nav_depth":3}` |
| 2 | docs.example.test | Example Docs | America/New_York | `{}` |
| 3 | empty.example.test | Empty Site | UTC | `{"archived":true}` |

**authors**: 1 site 1 `ada@example.test` Ada (admin); 2 site 1 `ben@example.test` Ben (editor); 3 site 1 `cy@example.test` Cy (contributor, bio NULL); 4 site 2 `dee@example.test` Dee (admin).

**pages** (site 1 unless stated; `position` among siblings; `published_at 2020-01-01T00:00:00Z + id days` for published pages; each published page has versions as listed and `current_version_id` = its highest version)

| id | parent | slug | path | status | publish_at | versions | metadata |
|---|---|---|---|---|---|---|---|
| 1 | | home | /home | published | | 1 | `{"nav":true,"seo":{"title":"Home"}}` |
| 2 | | about | /about | published | | 3 | `{"nav":true}` |
| 3 | 2 | team | /about/team | published | | 2 | `{"nav":true,"order":["ada","ben"]}` |
| 4 | 2 | history | /about/history | draft | | 1 | `{}` |
| 5 | 3 | ada | /about/team/ada | published | | 1 | `null` (JSON null) |
| 6 | | café | /café (NFC) | published | | 1 | `{"lang":"fr"}` |
| 7 | | launch | /launch | scheduled | NOW − 10 min | 1 | `{}` |
| 8 | | later | /later | scheduled | NOW + 1 day | 1 | `{}` |
| 9 | 2 | old | /about/old | archived | | 2 | `{"big":9007199254740993}` |
| 10 | | 100%_real | /100%_real | published | | 1 | `{"tags":["a","b"],"nav":false}` |
| 11 | | guides (site 2) | /guides | published | | 1 | `{}` |
| 12 | | longread | /longread | published | | 2 | `{"words":180000}`; version 2 body 1 MiB (S.large text) |
| 13 | 1 | 2024 | /home/2024 | published | | 1 | `{}` |

Page 3 has children 5 only; page 2 has children 3 (position 1), 4 (position 2), 9 (position 3). Page 12's version 2 body is the ASCII line `"lorem ipsum dolor sit amet\n"` repeated to exactly 1,048,576 bytes (`gen.rs` repeats the line and cuts the result to exactly that byte length). It exceeds MySQL `TEXT`, hence `longtext`.

**posts** (site 1 unless stated)

| id | slug | author | status | published_at / publish_at | view_count | metadata |
|---|---|---|---|---|---|---|
| 1 | hello-world | 1 | published | 2023-01-10T09:00:00Z | 1500 | `{"featured":true}` |
| 2 | dst-notes | 2 | published | 2024-03-31T01:00:00Z | 42 | NULL |
| 3 | draft-ideas | 3 | draft | | 0 | `{}` |
| 4 | coming-soon | 2 | scheduled | publish_at NOW + 2 h | 0 | `{"featured":false}` |
| 5 | big-counter | 1 | published | 2023-06-01T00:00:00Z | 9223372036854775000 | `{"featured":true,"series":{"name":"Counters","part":2}}` |
| 6 | due-post | 3 | scheduled | publish_at NOW − 1 min | 0 | NULL |
| 7 | docs-news (site 2) | 4 | published | 2024-01-01T00:00:00Z | 7 | `null` (JSON null) |
| 8 | orphan-author | NULL | published | 2022-02-02T00:00:00Z | 3 | `{}` |

**comments** (`created_at` = `2024-10-01T00:00:00Z + id hours`; `comments_count` computed per inv06)

| id | on | parent | author_name | status |
|---|---|---|---|---|
| 1 | Post 1 | | Reader A | approved |
| 2 | Post 1 | 1 | Reader B | approved |
| 3 | Post 1 | 2 | Reader A | approved |
| 4 | Post 1 | | Spammer | spam |
| 5 | Post 1 | 1 | Reader C | pending |
| 6 | Post 2 | | Reader D | approved |
| 7 | Page 2 | | Reader E | approved |
| 8 | Page 2 | 7 | Reader F | deleted |
| 9 | Post 3 | | Reader G | pending |

**tags** (site 1): 1 `Rust` / `rust`; 2 `Databases` / `databases`; 3 `Straße` / `straße`; 4 `Unused` / `unused`; site 2: 5 `Rust` / `rust`.

**taggings** (`context 'tags'` unless stated): T1 → Post 1, Post 2, Page 2, Attachment 1; T2 → Post 1, Page 12, Post 5 (context `topics`); T3 → Page 6; T5 → Post 7. `taggings_count` computed.

**attachments**

| id | site | attachable | filename | content_type | byte_size | thumbnail |
|---|---|---|---|---|---|---|
| 1 | 1 | Post 1 | hero.png | image/png | 204800 | 67 bytes: the minimal 1×1 PNG `gen.rs` embeds as a fixed byte string |
| 2 | 1 | Page 2 | team photo (1).jpg | image/jpeg | 5368709120 (5 GiB) | NULL |
| 3 | 1 | none | 100%_off.pdf | application/pdf | 0 | empty (0 bytes, not NULL) |
| 4 | 1 | none | nul.bin | application/octet-stream | 3 | bytes `00 FF 00` |
| 5 | 2 | Post 7 | 東京.png | image/png | 1024 | NULL |

**redirects** (site 1; digests computed): 1 `/old-about` → `/about` 301 hits 10; 2 `/a` → `/b` 302; 3 `/b` → `/c` 301; 4 `/c` → `/about` 301 (chain a→b→c→/about); 5 `/loop1` → `/loop2` 301; 6 `/loop2` → `/loop1` 301; 7 `/hot` → `/home` 308 hits 0.

### 5.2 Bulk rows (ids from 1000; sites 1 and 2 only, split 70/30)

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| authors | 20 | 100 | 500 | role 70/25/5 % |
| pages | 1,000 | 10,000 | 100,000 | trees: 30 roots per site, branching 1-8, max depth 6; status draft/scheduled/published/archived 15/5/70/10 %; metadata `{}` 50 %, small object 45 %, JSON null 5 % |
| page_versions | ~3,000 | ~30,000 | ~300,000 | 1-10 per page (geometric, mean 3); bodies 200 B-20 KiB |
| posts | 2,000 | 20,000 | 200,000 | published_at uniform 2016-03-01..NOW; 10 % metadata NULL |
| comments | 8,000 | 80,000 | 800,000 | 60 % on posts, 10 % on pages (rest of pages none); 30 % replies, thread depth ≤ 5; status 15/75/8/2 % |
| tags | 200 | 1,000 | 5,000 | Zipf usage |
| taggings | 6,000 | 60,000 | 600,000 | Post/Page/Attachment 75/20/5 %; 10 % context `topics` |
| attachments | 500 | 5,000 | 50,000 | 40 % unattached; 30 % thumbnail NULL, 2 % empty |
| redirects | 300 | 3,000 | 30,000 | one per historical slug change |

### 5.3 Shapes per table

| S id | Where | What |
|---|---|---|
| S.deep_tree | pages (site 1) | ids 100-149: a chain of 50 pages under page 1, slugs `d01`…`d50`, so page 149's path is `/home/d01/…/d50` (depth 50) |
| S.ties | posts.published_at, pages.position | 20 posts with identical `published_at`; sibling pages with identical `position` |
| S.unicode | slugs, tags, filenames | NFC `café`, input NFD `café`, `straße`, Turkish `İstanbul` (lowercases to `i̇stanbul`), emoji tag `🦀`, RTL title |
| S.string_edge | comment bodies, filenames | `''` body, 64 KiB − 1 and 64 KiB + 1 byte bodies (MySQL `TEXT` boundary on `comments.body`), `%`, `_`, `\`, quotes |
| S.null_heavy | posts, comments, attachments | excerpt, metadata, author_id, author_email, ip_address, alt_text NULL |
| S.json | pages.metadata, posts.metadata | `null` literal vs SQL NULL, `[]`, deep nesting (depth 20), duplicate keys `{"a":1,"a":2}` (compared per dialect), `"\u0000"` inside a string, 9007199254740993, `1.0` vs `1` |
| S.blob | attachments.thumbnail | NULL, empty, 0x00 bytes, 1 MiB random bytes (fixed by seed) |
| S.int_bounds | posts.view_count, attachments.byte_size | 9223372036854775807 (bigint max) on a shape post; 0 |
| S.large | page_versions.body | 1 MiB body (anchor 12); scale 100 counts |
| S.time | publish_at | values inside the Berlin 2024-10-27 overlap and the 2025-03-30 gap, `.000001` fractions |
| S.single | page 3 has exactly one child | always |
| S.empty | see 5.4 | |

### 5.4 S.empty

With `S.empty`, sites and authors keep their anchors; every other table is empty.

## 6. Workload steps

"Visible" post/page = `status = 'published'`. "Page JSON" in outputs = `{"id","path","title"}`.

### Reads

**cms.01 page_by_path**. In: site 1, paths `["/about/team", "/café", "/café", "/About/Team", "/about/team/", "/nope"]` (the second is NFD). Does: NFC-normalise the input, compute the digest, look up by `(site_id, path_digest)`; only visible pages. Out: per input page JSON or `{"error":"not_found"}`. Cov: S.unicode.

**cms.02 breadcrumbs**. In: page 5, and page 149 (S.deep_tree; not_found without the shape). Does: ancestors with one recursive CTE from the page up to its root. Out: `{"p5":[page JSON…],"p149":{"count","first","last"}|{"error":"not_found"}}`. Order: total, root first (by depth ascending). Cov: S.deep_tree.

**cms.03 subtree**. In: page 2. Does: all descendants via `path` prefix (`path LIKE '/about/%'` with the prefix escaped per 2.11). Out: `[{"path","depth","status"}]`. Order: total, `path` (binary), `id`.

**cms.04 navigation_tree**. In: site 1, depth 3. Does: root pages, children, grandchildren preloaded level by level (3 queries, no per-row queries), visible pages only, where `metadata` key `nav` is not `false` (evaluated in the application). Out: nested `[{"title","path","children":[…]}]`. Order: total at every level: `position`, `id`. Cov: preload depth 3.

**cms.05 post_index_with_tags**. In: site 1, page 1, per page 10. Does: visible posts with author (belongs-to, nullable), tags (has-many-through the polymorphic table, context `tags`) preloaded. Out: `{"total","items":[{"slug","title","author":name|null,"published_at","tags":[slug]}]}`. Order: posts `published_at` descending, `id` descending; tags by `slug` (binary), `id`. Cov: S.ties, polymorphic through.

**cms.06 comment_thread**. In: post 1. Does: approved comments of the post as a tree (one query, assembled in the application). Out: `[{"id","author_name","replies":[…]}]`. Order: total at every level: `created_at`, `id`. A reply whose parent is not approved is omitted together with its subtree.

**cms.07 tagged_items**. In: site 1, tag slug `rust`. Does: all items tagged (any context), loaded per type (one query per type, closed set). Out: `{"posts":[slug],"pages":[path],"attachments":[filename]}`. Order: each list by item id. Cov: polymorphic preload across types.

**cms.08 tag_cloud**. In: site 1. Does: tags with `taggings_count > 0`. Out: `[{"slug","count"}]`. Order: total, `count` descending, `slug` (binary), `id`.

**cms.09 featured_posts_json**. In: site 1. Does: posts whose `metadata.featured` is JSON `true`: Postgres `metadata->>'featured' = 'true'`, MySQL `JSON_EXTRACT(metadata, '$.featured') = TRUE`, SQLite `json_extract(metadata, '$.featured') = 1`. Out: `[slug]`. Order: total, id. **[dialect-specific SQL]**. Cov: S.json.

**cms.10 json_null_vs_sql_null**. In: none. Does: count posts by three classes: `metadata IS NULL`; metadata is the JSON literal `null` (Postgres `metadata = 'null'::jsonb`, MySQL `JSON_TYPE(metadata) = 'NULL'`, SQLite `json_type(metadata) = 'null'`); other. Out: `{"sql_null","json_null","other"}`. **[dialect-specific SQL]**.

**cms.11 series_lookup_json**. In: series name `Counters`. Does: posts where `metadata.series.name` equals the input (nested path; dialect forms as cms.09). Out: `[{"slug","part"}]` where `part` is the JSON number read back. Order: total, id.

**cms.12 version_history_digest**. In: page 12. Does: all versions of the page, bodies loaded. Out: `[{"version_number","title","body":<digest>}]`. Order: total, `version_number`. Cov: S.large (1 MiB text round-trip).

**cms.13 moderation_queue**. In: site 1, page size 20. Does: pending comments on site 1 content (posts or pages of site 1, resolved through both commentable types), with the commentable's title. Out: `[{"id","on":"Post"|"Page","title","author_name"}]`. Order: total, `created_at`, `id`.

**cms.14 attachment_search_like**. In: site 1, query `100%_`. Does: filename `LIKE '%100\%\_%' ESCAPE '\'` (2.11). Out: `[filename]`. Order: total, id. Cov: S.string_edge.

**cms.15 attachment_blobs**. In: attachments 1-5. Does: load thumbnails. Out: `[{"id","thumbnail":<blob>}]`. Order: total, id. Cov: S.blob (empty vs NULL, 0x00).

**cms.16 orphan_attachment_bytes**. In: none. Does: `SUM(byte_size)` and count of unattached attachments per site, plus overall. Out: `{"by_site":[{"site_id","count","bytes"}],"total_bytes"}`. Order: by site_id. Cov: S.int_bounds (bigint sum above 2^32).

**cms.17 resolve_redirects**. In: site 1, paths `["/a", "/old-about", "/loop1", "/none"]`. Does: follow redirects by digest up to 5 hops; a repeat path is a loop. Out: per input `{"final","hops","status_codes":[…]}` or `{"error":"conflict"}` (loop) or `{"error":"not_found"}` (no redirect for the first path).

**cms.18 top_posts_per_author**. In: site 1. Does: `ROW_NUMBER() OVER (PARTITION BY author_id ORDER BY view_count DESC, id)` over visible posts with an author; keep rank ≤ 2. Out: `[{"author_id","slug","view_count","rank"}]`. Order: total, `author_id`, `rank`. Cov: window, S.int_bounds.

**cms.19 due_for_publishing**. In: NOW. Does: pages and posts with `status = 'scheduled' AND publish_at <= NOW`. Out: `{"pages":[ids],"posts":[ids]}`. Order: each by `publish_at`, `id`.

**cms.20 page_children_counts**. In: site 1. Does: every page with its child count (`LEFT JOIN` + `GROUP BY`, zero for leaves) where count > 0. Out: `[{"path","children"}]`. Order: total, `children` descending, `path` (binary), `id`.

### Writes

**cms.21 create_page_with_version**. In: site 1, parent 2, slug `careers`, title `Careers`, body `"# Careers\n"`, author 2. Does: transaction: insert page (`status draft`, path, digest, depth, position = max sibling position + 1, `metadata {}`, `current_version_id NULL`); insert version 1; update page `current_version_id`. Out: `{"page":{"id","path","depth","position"},"version_id"}`. State: page, version. Cov: circular FK in one transaction.

**cms.22 duplicate_child_slug**. In: create (as cms.21) under parent 2 with slug `team`. Out: `{"error":"unique_violation"}`. State: unchanged (transaction rolled back).

**cms.23 duplicate_root_slug**. In: create a root page in site 1 with slug `home`. Does: the `(site_id, parent_id, slug)` index does not fire (NULL parent); the `(site_id, path_digest)` index does. Out: `{"error":"unique_violation"}`. State: unchanged.

**cms.24 edit_page_new_version**. In: page 2 as loaded (`lock_version`), new title `About us`, body `"About us, rewritten.\n"`, author 1. Does: transaction: insert version n+1; `UPDATE pages SET title, current_version_id, lock_version = lock_version + 1, updated_at = NOW WHERE id = 2 AND lock_version = <loaded>` (0 rows → `stale`, rollback). Out: `{"version_number","lock_version"}`. State: page 2, version.

**cms.25 edit_page_stale**. In: page 2 loaded twice; save edit A then edit B from the second copy. Out: `{"a":{"version_number","lock_version"}|{"error"},"b":{"version_number","lock_version"}|{"error"}}`. State: one new version.

**cms.26 move_subtree**. In: move page 3 (`/about/team`, with child 5) under page 1, position 1. Does: transaction: reject if the new parent is the page or one of its descendants (`conflict`); lock the subtree rows; update the page's parent; recompute `path`, `path_digest`, `depth` for the page and every descendant in the application, updating each row; insert a redirect for every old path (`301`, `from_path_digest` computed). Out: `{"moved":[{"id","path","depth"}],"redirects"}`. Order: moved by path. State: pages, redirects.

**cms.27 move_into_own_subtree**. In: move page 2 under page 5. Out: `{"error":"conflict"}`. State: unchanged.

**cms.28 delete_page_with_children**. In: page 2. Does: a single `DELETE` of the page; the `RESTRICT` FK on `parent_id` refuses. Out: `{"error":"fk_violation"}`. State: unchanged.

**cms.29 delete_leaf_page_cleanup**. In: page 4. Does: transaction: delete the page's taggings (decrementing `taggings_count` per tag), comments (`commentable_type = 'Page'`), detach its attachments (`attachable_* = NULL`), then the page (its versions cascade). Out: `{"taggings","comments","attachments_detached","versions"}` counted before deleting. State: as described.

**cms.30 publish_due**. In: NOW. Does: in one transaction, select due pages and posts (cms.19) `FOR UPDATE SKIP LOCKED` (SQLite: plain select inside `BEGIN IMMEDIATE`; MySQL 8 and Postgres support `SKIP LOCKED`), set `status = 'published'`, `published_at = publish_at` (not NOW: a late job must not move the date), `publish_at = NULL`. Out: `{"pages":[ids],"posts":[ids]}` ordered by id. State: rows.

**cms.31 concurrent_publish_due**. In: 8 concurrent tasks each running cms.30. Out: `{"published_pages","published_posts"}` = totals over all tasks. Each row is published once. Postgres and MySQL only (SKIP LOCKED); on SQLite the step runs with tasks serialised by `busy` retries (A.9). Cov: C.concurrent_8.

**cms.32 schedule_local_time**. In: post 3, site 1 (`Europe/Berlin`); local times `["2024-10-27T02:30:00", "2025-03-30T02:30:00", "2024-12-24T18:00:00"]`, each applied on its own clone. Does: convert to UTC: an ambiguous local time takes the **earlier** instant (the first occurrence, CEST, +02:00); a non-existent local time is shifted **forward** by the gap length (02:30 → 03:30 CEST); then `status 'scheduled'`, `publish_at`. Out: `[publish_at…]` as written. Cov: S.time, DST rules in the application (tz database version must match: **unverified** across the Ruby `tzinfo` and Rust `chrono-tz` versions in use).

**cms.33 approve_comment**. In: comment 5. Does: transaction: `status approved`; post `comments_count = comments_count + 1` (SQL increment) when the commentable is a post. Out: `{"status","comments_count"}`. State: comment, post.

**cms.34 mark_spam_bulk**. In: ip `203.0.113.7` (shape comments: 30 rows on post 1 at scale 1, half approved, half pending). Does: transaction: count approved comments per post among the matched rows; one `UPDATE comments SET status = 2 … WHERE ip_address = ? AND status IN (0,1)`; decrement each affected post's counter by its count. Out: `{"updated","posts_touched"}`. State: comments, posts.

**cms.35 delete_comment_thread**. In: comment 1. Does: count the comment's descendants with a recursive CTE; delete the comment (replies cascade); recompute the post's `comments_count` from approved comments. Out: `{"deleted","comments_count"}` (`deleted` includes the root). State: comments, post 1.

**cms.36 tag_find_or_create**. In: site 1, names `["Rust", "STRASSE", "Straße", "  New   Tag ", "🦀", "İstanbul"]` for post 3. Does: per name: slug per 2.11; find by `(site_id, slug)`, else insert; then insert the tagging if absent (`taggings_count + 1`). `STRASSE` lowercases to `strasse`, a different slug from `straße`. Out: `[{"slug","created":bool}]` in input order. State: tags, taggings. Cov: S.unicode.

**cms.37 concurrent_tag_create**. In: 8 concurrent tasks, each adds tag `Concurrency` to a different post (posts 1, 2, 3, 4, 5, 6, 8 and page 1). Does: find-or-create (insert; on `unique_violation`, re-select), then tagging and counter increment. Out: `{"tags_with_slug","taggings","taggings_count"}`. State: one tag. Cov: C.concurrent_8, E.unique_race.

**cms.38 upload_attachments**. In: three uploads for post 2: `{"filename":"a.png","thumbnail":<67-byte PNG>}`, `{"filename":"empty.txt","thumbnail":<0 bytes>}`, `{"filename":"none.txt","thumbnail":null}`; byte_size 1, 0, 0; checksum of the empty string for all (fixed hex). Out: the cms.15 shape for the three new rows, read back. Cov: S.blob.

**cms.39 update_json_metadata**. In: page 1. Does: read `metadata`, set key `seo.description` to `"Café & more"`, key `big` to the integer 9007199254740993, remove key `nav`; write the whole document back. Out: `{"metadata":<json column>}` read back. Note: a JSON library that parses numbers as doubles corrupts 9007199254740993. Cov: S.json.

**cms.40 savepoint_import_pages**. In: site 2, five pages to import under `/guides` in one transaction, each in a savepoint, nested inside an outer savepoint per batch of five: slugs `intro`, `setup`, `intro` (duplicate → `unique_violation`), `x` with a title of 300 characters (the application validates length ≤ 255 before inserting and reports `validation` on every dialect, because SQLite does not enforce `n`), `faq`. Out: `{"created":[slug],"errors":[{"index","error"}]}`. Cov: C.savepoint_2.

**cms.41 deep_savepoints**. In: five nested savepoints; at level k insert tag `sp-k`; roll back levels 5 and 3 (rolling back 3 also discards 4 and 5); release the rest; commit. Out: `{"tags":[slug]}` that exist after commit, by slug. Cov: C.savepoint_5.

**cms.42 concurrent_redirect_hits**. In: 32 concurrent tasks each running `UPDATE redirects SET hits = hits + 1, last_hit_at = NOW WHERE id = 7` 10 times. Out: `{"hits"}`. Cov: C.concurrent_32, E.sqlite_busy.

**cms.43 rename_slug_with_redirects**. In: page 2, new slug `about-us`. Does: as cms.26 but the parent does not change: page and descendants get new paths; a redirect is created from each old path; existing redirects whose `to_path` equals an old path are repointed to the new path (no chains). Out: `{"pages_updated","redirects_created","redirects_repointed"}`. State: pages, redirects.

**cms.44 purge_old_versions**. In: keep the newest 2 versions per page, batch 500 pages. Does: per batch (pages by id keyset), one transaction deleting versions with `version_number <= max − 2` of those pages, never the current version. Out: `{"batches","deleted"}`. inv05 is stated as contiguity from the minimum kept version, so it still holds. Cov: batched deletes.

**cms.45 export_posts_stream**. In: batch 500. Does: stream all posts by id keyset, bodies included. Out: `{"rows","sha256"}` over lines `"<id>\t<slug>\t<sha256 of body>\n"`. Cov: S.large.

## 7. Coverage summary

- **S:** S.empty, S.single (page 3), S.null_heavy (05, 16), S.ties (05, 20), S.unicode (01, 36), S.string_edge (14, comments), S.int_bounds (16, 18), S.time (32), S.blob (15, 38), S.json (09, 10, 11, 39), S.large (12, 45), S.deep_tree (02). Not covered: S.decimal, S.float, S.in_list, S.ident, S.key_kinds, S.wide.
- **C:** C.pool, C.txn (21-45), C.savepoint_2 (40), C.savepoint_5 (41), C.concurrent_8 (31, 37), C.concurrent_32 (42).
- **E:** E.none, E.unique_race (37), E.sqlite_busy (31, 42); domain `not_found` (01, 17), `conflict` (17, 27), `stale` (25), `unique_violation` (22, 23), `fk_violation` (28), `validation` (40).

## 8. Dialect flags and open questions

- **[dialect-specific SQL]** for JSON filters (09, 10, 11). The same rows must match on all three.
- `enum_native page_status` is a Postgres `CREATE TYPE`, a MySQL inline `ENUM`, a SQLite `TEXT CHECK`. Open: whether the Loco migration DSL emits all three.
- `longtext`/`mediumtext` names are MySQL-only; Postgres/SQLite use `text`.
- MySQL `max_allowed_packet` must exceed 1 MiB plus overhead for cms.12 and S.blob (default 64 MiB in 8.4).
- Unique `(site_id, parent_id, slug)` with NULL parent: all three dialects allow duplicate root slugs; `path_digest` catches them. A Postgres 15 `NULLS NOT DISTINCT` would change cms.23's failing index, not its outcome.
- MySQL backslash in `ESCAPE '\'` literals (2.11).
- inv05 is phrased as contiguity from the minimum so that cms.44 (purging) keeps it true; a stricter "starts at 1" would need per-step exemptions.
- `SKIP LOCKED` semantics under READ COMMITTED (Postgres) vs REPEATABLE READ (MySQL) do not change the outcome here because every task re-checks `status` in the `UPDATE`.

---

## Appendix A. Shared conventions (identical in every M-O1a spec)

These rules are what make two independent implementations byte-comparable. Where a step says something different, the step wins.

### A.1 Run model

- `gen.rs` seeds a database from `(seed, scale, shape-set)`. Scale is 1, 10 or 100. The shape-set is a subset of the S ids in A.8; a shape not in the set contributes no rows.
- **Every workload step starts from the freshly seeded snapshot.** Steps are independent; no step sees another step's writes. Read-only steps may share one snapshot; each writing step runs on its own clone per side (PLAN §5A.3, diff procedure).
- After a writing step, the corpus diff compares the step output **and** a canonical dump of every table (rows sorted by primary key, values formatted per A.3).
- Anchor rows (section 5 of each spec) exist in every shape-set except where the S.empty rule of that spec removes them. A step whose anchor is missing must still run and print the error its definition gives for "not found".
- SQLite runs with `PRAGMA foreign_keys = ON` and `PRAGMA busy_timeout = 5000` on every connection, on both sides. Without the first, every cascade and every `fk_violation` in these specs is wrong.
- MySQL runs with `sql_mode` including `STRICT_ALL_TABLES` and `NO_ZERO_DATE`, `time_zone = '+00:00'`, InnoDB, character set `utf8mb4`, default collation `utf8mb4_0900_ai_ci` unless a column states otherwise.
- Postgres runs with `TimeZone = 'UTC'`, isolation READ COMMITTED unless a step states otherwise. MySQL default isolation is REPEATABLE READ; steps that depend on isolation state it.

### A.2 Clock

- Each app fixes an instant `NOW`. Every timestamp a step writes (including `created_at` and `updated_at`) is `NOW` or `NOW` plus an offset the step names.
- Neither the database clock (`now()`, `CURRENT_TIMESTAMP`) nor the wall clock may be used by a step, a default, or a trigger. Column defaults for timestamps therefore do not exist in these schemas; the writer always supplies the value.
- "Today" means the UTC date of `NOW` unless a step names a time zone.

### A.3 Output format

Each step prints exactly one line: `{"step":"<step id>","value":<value>}`. Object keys appear in the order the step lists them. The diff script canonicalises whitespace, string escapes and key order before comparing (proposed decision P-A3 in the report), so implementers need not fight their JSON library; values must still be equal.

| Kind | Printed as |
|---|---|
| integer of any width | JSON number |
| decimal | JSON string, fixed point, exactly the column's scale (or the scale the step names); `-` for negatives; no `+`, no exponent; a zero is never printed as `-0.00` |
| float | JSON number with the shortest round-trip representation; NaN, +inf, -inf, -0.0 as the strings `"NaN"`, `"Infinity"`, `"-Infinity"`, `"-0.0"`; the diff compares floats by value |
| timestamp | string `YYYY-MM-DDTHH:MM:SS.ffffffZ`, UTC, always 6 fraction digits |
| date | string `YYYY-MM-DD` |
| boolean | `true` / `false` (whatever the storage: `boolean`, `tinyint(1)`, integer 0/1) |
| enum (any storage style) | its string label |
| JSON column | a JSON **string** holding the value re-serialised canonically: object keys sorted by code point, no insignificant whitespace, numbers as stored. SQL NULL prints as `null`; a JSON `null` prints as `"null"` |
| blob | `{"bytes":N,"sha256":"<lowercase hex>"}`; SQL NULL prints as `null` |
| digest of long text | where a step says "digest": `{"chars":N,"sha256":"<hex of the UTF-8 bytes>"}` with N counted in Unicode scalar values |
| error | `{"error":"<label>"}` with a label from A.4 |
| absent optional relation | `null` |

Ratios are never printed as floats: steps print numerator and denominator, or a decimal string with a stated rounding rule. **Rounding rule everywhere: half away from zero** (Ruby `BigDecimal#round` default; Rust `RoundingStrategy::MidpointAwayFromZero`).

### A.4 Error labels (closed list)

Database-raised: `not_null_violation`, `unique_violation`, `fk_violation`, `check_violation`, `out_of_range` (integer or numeric overflow, raised by the database or by the client before sending), `deadlock`, `serialization_failure`, `lock_timeout` (includes Postgres `lock_not_available` from `NOWAIT`, MySQL `ER_LOCK_NOWAIT` and `ER_LOCK_WAIT_TIMEOUT`), `statement_timeout`, `busy` (SQLite `SQLITE_BUSY` after the busy timeout), `read_only`.
ORM-raised: `not_found`, `stale` (optimistic lock lost).
Application-raised (the step's own logic): `forbidden`, `validation`, `out_of_stock`, `conflict`.

### A.5 Ordering

- Every list says either **Order: total** (compared as a sequence; the order is spelled out and always ends in a unique key) or **Order: multiset** (compared after sorting by the diff).
- NULL placement is always stated (`NULLS FIRST` / `NULLS LAST`). Defaults differ: Postgres puts NULLs last in ascending order, MySQL and SQLite first. Portable form: `ORDER BY (x IS NULL), x` for NULLS LAST ascending.
- Ordering by text is marked **collation-sensitive**. Such steps are compared AR-vs-Loco on the same dialect only, never across dialects. Columns the specs order or group by as text without that mark are declared binary-collated on MySQL (`utf8mb4_bin`) in the schema table.

### A.6 Ids and sequences

- Anchor rows use ids 1-99, shape rows 100-999, bulk rows from 1000. Composite-key tables have no id ranges.
- `gen.rs` inserts explicit ids and then moves each sequence past the maximum (Postgres `setval`, MySQL `ALTER TABLE .. AUTO_INCREMENT`, SQLite needs nothing: the tables use `INTEGER PRIMARY KEY` without `AUTOINCREMENT`).
- A step may print the id of a row it inserted: both sides run the same writes on identical clones, so ids agree. Steps that race (concurrency) never print generated ids.

### A.7 Logical types

| Logical type | Postgres | MySQL 8.4 | SQLite | Notes |
|---|---|---|---|---|
| `id` | `bigint` identity / `bigserial` PK | `BIGINT AUTO_INCREMENT` PK | `INTEGER PRIMARY KEY` | |
| `ref` | `bigint` | `BIGINT` | `INTEGER` | FK action stated per column |
| `int`, `smallint`, `bigint` | same | `INT`, `SMALLINT`, `BIGINT` | `INTEGER` | SQLite stores 64-bit for all: range of `int`/`smallint` must be enforced by the client (S.int_bounds) |
| `string(n)` | `varchar(n)` | `VARCHAR(n)` | `TEXT` | SQLite does not enforce `n` |
| `text` | `text` | `TEXT` (64 KiB max) | `TEXT` | |
| `mediumtext` | `text` | `MEDIUMTEXT` (16 MiB) | `TEXT` | dialect-specific name |
| `longtext` | `text` | `LONGTEXT` | `TEXT` | dialect-specific name |
| `bool` | `boolean` | `TINYINT(1)` | `INTEGER` 0/1 | |
| `decimal(p,s)` | `numeric(p,s)` | `DECIMAL(p,s)` | `NUMERIC` affinity | **SQLite stores most decimals as REAL** (binary float). Exactness, scale enforcement and overflow do not exist there; outputs are still formatted to scale. Flagged per column as **[sqlite-decimal]** |
| `double` | `double precision` | `DOUBLE` | `REAL` | MySQL rejects NaN/inf; SQLite stores NaN as NULL |
| `timestamp` | `timestamp(6) without time zone`, holding UTC | `DATETIME(6)` | `TEXT` `YYYY-MM-DD HH:MM:SS.ffffff` | No `TIMESTAMP` type on MySQL (2038 limit, implicit conversion). The SQLite text format is the one ActiveRecord writes (**unverified** for 6-digit padding; `gen.rs` must write the same format the AR adapter reads) |
| `date` | `date` | `DATE` | `TEXT` `YYYY-MM-DD` | |
| `json` | `jsonb` | `JSON` | `TEXT` | jsonb and MySQL JSON normalise key order and drop duplicate keys (last wins); SQLite keeps the text verbatim. Output rule A.3 hides key order, not duplicates: S.json duplicate-key rows are compared per dialect |
| `uuid_s` | `char(36)` | `CHAR(36)` | `TEXT` | lowercase canonical form; deliberately not the native `uuid` type (the app started on MySQL) |
| `blob` | `bytea` | `LONGBLOB` | `BLOB` | |
| `enum_str(a,b,..)` | `varchar` + `CHECK (col IN (..))` | same | same | label stored |
| `enum_int{0:a,..}` | `smallint` + `CHECK` | same | same | integer stored, label printed (the Rails integer-enum style) |
| `enum_native name(a,..)` | `CREATE TYPE name AS ENUM` | inline `ENUM(..)` | `TEXT` + `CHECK` | dialect-specific |

Other dialect facts the specs rely on:
- Partial indexes (`WHERE ..`) exist on Postgres and SQLite, not MySQL. Each partial unique index has a stated MySQL variant (a stored generated column that is NULL for rows outside the predicate, included in the unique key).
- Expression indexes such as `lower(email)` exist on all three (MySQL 8.0.13+ as a functional key part `((lower(email)))`).
- `||` is string concatenation on Postgres and SQLite and logical OR on MySQL: MySQL variants use `CONCAT`.
- MySQL `CHECK` is enforced from 8.0.16. MySQL cannot index more than 3072 bytes per key (768 `utf8mb4` characters), which is why long paths are indexed through a digest column.
- NULLs are distinct in unique indexes on all three dialects (Postgres 15+ `NULLS NOT DISTINCT` is not used).

### A.8 Coverage ids (provisional)

The taxonomy (`maturity/taxonomy.toml`, unit M-F1) did not exist when these specs were written. The ids below follow PLAN §5A.2 and must be renamed mechanically to the frozen taxonomy ids.

- **S:** `S.empty`, `S.single`, `S.null_heavy`, `S.ties`, `S.unicode`, `S.string_edge`, `S.int_bounds`, `S.decimal`, `S.float`, `S.time`, `S.blob`, `S.json`, `S.in_list`, `S.ident`, `S.key_kinds`, `S.large`, `S.deep_tree`, `S.wide`.
- **C:** `C.pool`, `C.txn`, `C.savepoint_1`, `C.savepoint_2`, `C.savepoint_5`, `C.concurrent_2`, `C.concurrent_8`, `C.concurrent_32`, `C.replica`, `C.stmt_timeout`, `C.cancel`, `C.pool_size_1`.
- **E:** `E.none`, `E.drop_before`, `E.drop_mid_stmt`, `E.drop_mid_result`, `E.drop_mid_txn`, `E.drop_commit`, `E.deadlock`, `E.serialization`, `E.lock_timeout`, `E.stmt_timeout`, `E.sqlite_busy`, `E.unique_race`, `E.fk_race`, `E.pool_exhausted`, `E.server_restart`, `E.migration_interrupted`.

A step lists only the E values it produces **by itself** (deterministic choreography). Every step is additionally a target for the fault matrix (§5A.5), which injects the network E values; that is not repeated per step.

### A.9 Concurrency steps

- "N concurrent tasks" means N tasks, each with its own pooled connection (pool size ≥ N unless the step says otherwise), released together from a barrier.
- Each task retries its whole transaction up to 3 times on `deadlock`, `serialization_failure` or `busy`, then reports the error. Outputs count outcomes, never ids or orderings that depend on scheduling.
- Steps whose choreography needs row locks are **not applicable on SQLite** (it has only a database-level write lock, so the barrier itself would deadlock the harness); this is stated per step and belongs in `applicability.toml`.

### A.10 `invariants.sql` format

Each invariant is a block:

```
-- @id <app>.inv<NN>
-- @dialects all | postgres,sqlite | mysql | ...
-- @desc <one line>
SELECT ... ;
```

A query returns zero rows when the invariant holds. An id with dialect variants appears once per variant, with disjoint `@dialects`. Portable SQL means: `WITH RECURSIVE`, `CASE`, `COALESCE`, `EXISTS`, `TRUE`/`FALSE` literals (SQLite 3.23+), no `||` outside non-MySQL variants, no `ILIKE`, no casts to dialect types.
