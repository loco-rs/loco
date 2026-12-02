# social: microblogging network

Corpus app spec, unit M-O1a. ORM-neutral: no Ruby, no Rust, no ORM API names. **Read Appendix A (shared conventions) before anything else.**

`NOW = 2025-07-01T00:00:00.000000Z`.

## 1. Domain

A Twitter-style network running since 2018: users follow each other (private accounts need approval), post, reply in threads, repost, quote, like, mention, tag hashtags, block and mute. Home timelines are fanned out on write into a materialised table; denormalised counters are everywhere and drift.

**What it stresses** (PLAN §5A.3: self-referential many-to-many, counter caches, feed pagination, N+1 bait), expanded:
- **Self-referential many-to-many**: `follows` (users ↔ users) with a status, `blocks` with a composite key, mutuals and friends-of-friends as self-joins, reply/repost/quote self-references on posts.
- **Counter caches**: seven denormalised counters updated by SQL increments under concurrency, a rebuild step, invariants that check them all.
- **Feed pagination**: keyset pagination on `(created_at, id)` with ties, equivalence with offset pagination, cursors that survive inserts, `NULLS` handling.
- **N+1 bait**: a timeline item needs author, the reposted post and its author, the quoted post, viewer-has-liked flags, and counters: preload depth 2 plus per-viewer `EXISTS` flags must be done in a bounded number of queries.
- Visibility rules (blocks both ways, private accounts, suspended users, tombstones) that every read must apply, a unique index that relies on NULLs being distinct, large `IN` lists, prefix search with `_` in usernames, Unicode handles.

## 2. Schema

Twelve tables. Logical types per A.7.

### 2.1 `users`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| username | string(30) | no | | `[A-Za-z0-9_]{1,30}`; U expression `lower(username)`; stored as chosen |
| display_name | string(100) | yes | | Unicode, emoji |
| bio | string(500) | yes | | |
| private | bool | no | `FALSE` | follow requests need approval |
| verified | bool | no | `FALSE` | |
| followers_count | int | no | `0` | accepted follows in |
| following_count | int | no | `0` | accepted follows out |
| posts_count | int | no | `0` | own non-deleted posts, reposts included |
| suspended_at | timestamp | yes | | |
| last_seen_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.2 `follows`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| follower_id | ref → users | no | | FK CASCADE |
| followee_id | ref → users | no | | FK CASCADE; IX `(followee_id, status, created_at, id)` |
| status | enum_str(pending, accepted) | no | | |
| accepted_at | timestamp | yes | | set iff accepted |
| created_at | timestamp | no | | |

U `(follower_id, followee_id)`; `CHECK (follower_id <> followee_id)`.

### 2.3 `blocks` (no surrogate key)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| blocker_id | ref → users | no | | FK CASCADE |
| blocked_id | ref → users | no | | FK CASCADE; IX |
| created_at | timestamp | no | | |

PK `(blocker_id, blocked_id)`; `CHECK (blocker_id <> blocked_id)`.

### 2.4 `mutes`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| user_id | ref → users | no | | FK CASCADE |
| muted_user_id | ref → users | no | | FK CASCADE |
| expires_at | timestamp | yes | | NULL = forever |
| created_at | timestamp | no | | |

U `(user_id, muted_user_id)`.

### 2.5 `posts`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| author_id | ref → users | no | | FK CASCADE; IX `(author_id, created_at, id)` |
| body | string(500) | yes | | NULL for pure reposts and tombstones; up to 500 Unicode scalar values (application-checked) |
| reply_to_id | ref → posts | yes | | FK SET NULL; IX |
| root_id | ref → posts | yes | | FK SET NULL; thread root; NULL for a root post |
| repost_of_id | ref → posts | yes | | FK CASCADE |
| quote_of_id | ref → posts | yes | | FK SET NULL |
| visibility | enum_int{0:public, 1:followers, 2:mentioned} | no | `0` | |
| likes_count | int | no | `0` | |
| replies_count | int | no | `0` | direct, non-deleted replies |
| reposts_count | int | no | `0` | |
| deleted_at | timestamp | yes | | tombstone |
| edited_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | IX `(created_at, id)` |

U `(author_id, repost_of_id)`: one repost per user per post. Original posts have `repost_of_id` NULL and NULLs are distinct (A.7), so the index does not constrain them.
`CHECK (deleted_at IS NULL OR body IS NULL)`; `CHECK (repost_of_id IS NULL OR (body IS NULL AND reply_to_id IS NULL AND quote_of_id IS NULL))`.

### 2.6 `likes`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| user_id | ref → users | no | | FK CASCADE |
| post_id | ref → posts | no | | FK CASCADE; IX `(post_id, created_at, id)` |
| created_at | timestamp | no | | |

U `(user_id, post_id)`.

### 2.7 `hashtags`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| name | string(100) | no | | U; stored lowercase ASCII (2.13); MySQL `utf8mb4_bin` |
| posts_count | int | no | `0` | |
| created_at | timestamp | no | | |

### 2.8 `post_hashtags` (no surrogate key)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| post_id | ref → posts | no | | FK CASCADE |
| hashtag_id | ref → hashtags | no | | FK CASCADE; IX `(hashtag_id, post_id)` |

PK `(post_id, hashtag_id)`.

### 2.9 `mentions`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| post_id | ref → posts | no | | FK CASCADE |
| user_id | ref → users | no | | FK CASCADE |
| created_at | timestamp | no | | |

U `(post_id, user_id)`.

### 2.10 `notifications`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| recipient_id | ref → users | no | | FK CASCADE; IX `(recipient_id, read_at, created_at, id)` |
| actor_id | ref → users | no | | FK CASCADE |
| kind | enum_str(follow, follow_request, like, reply, repost, mention, quote) | no | | |
| post_id | ref → posts | yes | | FK CASCADE |
| read_at | timestamp | yes | | |
| created_at | timestamp | no | | |

`CHECK (actor_id <> recipient_id)`.

### 2.11 `timeline_entries` (materialised home timeline)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| user_id | ref → users | no | | FK CASCADE; the timeline owner |
| post_id | ref → posts | no | | FK CASCADE |
| author_id | bigint | no | | **denormalised, no FK** (the post's author) |
| created_at | timestamp | no | | copy of the post's `created_at` |

PK `(user_id, post_id)`; IX `(user_id, created_at, post_id)`.

### 2.12 Visibility rule V(viewer, post)

A post is visible to a viewer iff: not deleted; its author is not suspended; no block exists in either direction between viewer and author; and either visibility is `public` and the author is not private, or the viewer is the author, or the viewer has an **accepted** follow to the author (for `public` and `followers`), or the viewer is mentioned in the post (for every visibility). For a repost, the reposted post must also be visible. Mutes affect only timelines and notifications (2.13), not direct reads.

### 2.13 Text rules

- Hashtags: matches of `#([A-Za-z0-9_]{1,100})` in the body, lowercased (ASCII), deduplicated, in order of first appearance. A `#` preceded by a letter, digit or `_` does not start a tag (`a#b` is no tag).
- Mentions: matches of `@([A-Za-z0-9_]{1,30})` with the same left-boundary rule, resolved case-insensitively against `lower(username)`; unknown names are ignored; the author is never mentioned.
- Body length counts Unicode scalar values (an emoji is one, a combining sequence is several).
- A post is **muted** for a viewer if the viewer has a mute on its author with `expires_at IS NULL OR expires_at > NOW`.

## 3. Relations

- A user **has many** posts, likes, notifications (as recipient), timeline entries; **has many followers** (users) **through** follows where they are followee and status accepted, and **many followees through** follows where they are follower; **has many** pending follow requests (as followee); **has many** blocked users through blocks; mutes.
- A post **belongs to** an author, optionally to the post it replies to, the thread root, the post it reposts, the post it quotes (four self-references); **has many** replies, reposts, quotes, likes, mentions, and hashtags **through** `post_hashtags`.
- A hashtag **has many** posts through `post_hashtags`.
- A notification **belongs to** a recipient, an actor, and optionally a post.
- A timeline entry **belongs to** a user and a post.

## 4. Invariants

| Id | Statement |
|---|---|
| social.inv01 | `followers_count` / `following_count` equal accepted follows in / out. |
| social.inv02 | `posts_count` equals the user's posts with `deleted_at IS NULL`. |
| social.inv03 | `likes_count` equals the post's likes. |
| social.inv04 | `replies_count` equals non-deleted posts with `reply_to_id` = the post. |
| social.inv05 | `reposts_count` equals posts with `repost_of_id` = the post (reposts are hard-deleted, never tombstoned). |
| social.inv06 | `status = 'accepted'` ⇔ `accepted_at IS NOT NULL`. |
| social.inv07 | No follow (any status) exists between two users with a block in either direction. |
| social.inv08 | When a reply's `root_id` is set, it equals the parent's `root_id`, or the parent's id when the parent is a root; reposts have `root_id` NULL. A NULL `root_id` on a reply is allowed: the original root may have been hard-deleted (`SET NULL`). |
| social.inv09 | `hashtags.posts_count` equals its `post_hashtags` rows. |
| social.inv10 | A tombstoned post has `body IS NULL` and no hashtags or mentions. |
| social.inv11 | Every timeline entry's `author_id` and `created_at` match the post. |
| social.inv12 | No like exists by a user on a post whose author blocks that user, or whom the user blocks. |
| social.inv13 | A pending follow targets a private user. |

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows

**users** (`created_at 2018-05-01T00:00:00Z + id days`; counters computed per invariants)

| id | username | display_name | private | verified | suspended_at |
|---|---|---|---|---|---|
| 1 | alice | Alice | false | true | |
| 2 | Bob_99 | Bob 🦀 | false | false | |
| 3 | carol | NULL | true | false | |
| 4 | dave | Dave | false | false | |
| 5 | eve | Eve | false | false | |
| 6 | frank | Frank | false | false | 2025-01-01T00:00:00Z |
| 7 | grace | Grace | false | false | |
| 8 | bob_9 | Bob Nine | false | false | |
| 9 | zoe_fan | Zoë 💜 | false | false | |

Usernames are ASCII by rule; Unicode appears only in display names and bodies.

**follows** (accepted unless stated; `created_at 2024-01-01T00:00:00Z + id hours`, `accepted_at` = `created_at + 1 hour` for accepted)

| id | follower → followee | status |
|---|---|---|
| 1 | 1 → 2 | accepted |
| 2 | 2 → 1 | accepted |
| 3 | 1 → 3 | accepted |
| 4 | 4 → 3 | pending |
| 5 | 4 → 1 | accepted |
| 6 | 5 → 1 | accepted |
| 7 | 7 → 1 | accepted |
| 8 | 2 → 4 | accepted |
| 9 | 4 → 2 | accepted |
| 10 | 1 → 6 | accepted |
| 11 | 9 → 1 | accepted |
| 12 | 8 → 2 | accepted |

**blocks**: 3 blocks 5; 7 blocks 2. **mutes**: 1 mutes 4 (expires NULL); 1 mutes 7 (expires NOW − 1 day, expired); 2 mutes 8 (expires NOW + 1 day).

**posts** (`created_at` as listed; bodies parsed per 2.13 to create hashtags and mentions)

| id | author | created_at | body | reply_to | root | repost_of | quote_of | vis | deleted |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 2025-06-30T10:00:00Z | `Hello #Rust and #rust world @Bob_99` | | | | | public | |
| 2 | 2 | 2025-06-30T11:00:00Z | `Replying @alice` | 1 | 1 | | | public | |
| 3 | 1 | 2025-06-30T12:00:00Z | `Nested reply #Threads` | 2 | 1 | | | public | |
| 4 | 3 | 2025-06-30T12:00:00Z | `Private thoughts` | | | | | followers | |
| 5 | 2 | 2025-06-30T12:00:00Z | NULL | | | 1 | | public | |
| 6 | 4 | 2025-06-30T13:00:00Z | `Quoting this #rust` | | | | 1 | public | |
| 7 | 5 | 2025-06-30T14:00:00Z | NULL (tombstone) | | | | | public | 2025-06-30T15:00:00Z |
| 8 | 6 | 2025-06-30T15:00:00Z | `I am suspended` | | | | | public | |
| 9 | 1 | 2025-06-30T16:00:00Z | `Only for @dave` | | | | | mentioned | |
| 10 | 7 | 2025-06-30T17:00:00Z | `a#b is no tag, email@x.test is no mention` | | | | | public | |
| 11 | 9 | 2025-06-30T18:00:00Z | `Emoji 🦀🦀 and combining é` | | | | | public | |
| 12 | 4 | 2025-06-30T19:00:00Z | `Reply to deleted` | 7 | 7 | | | public | |

Posts 3, 4, 5 share `created_at` (S.ties). **likes** (`created_at` = post's `created_at` + id minutes): 2→1, 3→1, 4→1, 5→1, 1→2, 4→2, 1→6, 9→1, 2→6.

**notifications**: one per like, reply, repost, mention, follow and follow_request among the anchors (recipient = the post author or followee; skipped when actor = recipient), `created_at` = the triggering row's `created_at`; those with `created_at < 2025-06-30T12:00:00Z` have `read_at = 2025-06-30T20:00:00Z`.

**timeline_entries**: for each non-deleted anchor post, entries for its author and for every accepted follower of the author (fan-out rule 5.2).

**hashtags**: `rust` (posts 1, 6), `threads` (post 3).

### 5.2 Fan-out rule (used by `gen.rs` and by writing steps)

When a post P by author A is created: insert a timeline entry for A, and for every user F with an accepted follow F → A, unless a block exists between F and A in either direction, or P's visibility is `mentioned` and F is not mentioned. Mutes do not prevent fan-out (they are applied at read time, because they expire).

### 5.3 Bulk rows (ids from 1000)

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| users | 1,000 | 10,000 | 100,000 | 5 % private, 1 % suspended, 0.5 % verified |
| follows | 20,000 | 200,000 | 2,000,000 | follower counts power-law (α ≈ 2.1); one "celebrity" with 30 % of users following; 3 % pending (to private users) |
| blocks | 200 | 2,000 | 20,000 | |
| mutes | 300 | 3,000 | 30,000 | 40 % with expires_at, half in the past |
| posts | 20,000 | 200,000 | 2,000,000 | created_at over 2018-05-01..NOW, 50 % in the last 90 days; 25 % replies, 10 % reposts, 3 % quotes, 2 % tombstoned |
| likes | 60,000 | 600,000 | 6,000,000 | Zipf over posts |
| hashtags | 500 | 3,000 | 20,000 | |
| post_hashtags | ~8,000 | ~80,000 | ~800,000 | |
| mentions | ~4,000 | ~40,000 | ~400,000 | |
| notifications | ~80,000 | ~800,000 | ~8,000,000 | 70 % read |
| timeline_entries | derived by 5.2, capped at the newest 800 per user | | | |

### 5.4 Shapes per table

| S id | Where | What |
|---|---|---|
| S.ties | posts.created_at | 200 posts by followees of user 1 sharing one `created_at` (keyset pages cross the tie) |
| S.unicode | display_name, body | emoji, NFD sequences, RTL text, a 500-scalar body made of 4-byte emoji (2000 bytes; exceeds `string(500)` only if the dialect counts bytes: none of the three do) |
| S.string_edge | username, body | usernames `a_b` and `aXb`, so prefix `a_` tests `_` escaping in prefix search; body `''`, whitespace-only |
| S.null_heavy | users, posts | display_name, bio, last_seen_at NULL; posts with all optional refs NULL |
| S.in_list | step 21 inputs | |
| S.key_kinds | blocks, post_hashtags, timeline_entries | composite keys (always) |
| S.large | follows, likes, timeline_entries | scale 100 |
| S.deep_tree | posts | a reply chain of depth 200 under shape post 100 (ids 100-300) |
| S.single | users | a user with exactly one follower and one post |
| S.time | posts | created_at differing only in the sixth fraction digit |

### 5.5 S.empty

With `S.empty`, only anchor users 1-9 exist (counters 0); every other table is empty.

## 6. Workload steps

Every read applies V (2.12) for the stated viewer. "Post JSON" = `{"id","author":username,"body","created_at"}`.

### Reads

**social.01 profile_lookup**. In: `["bob_99", "BOB_99", "Bob_99", "bob_9", "nobody"]`, viewer 1. Does: find by `lower(username) = lower(input)` (inputs are ASCII). Out: per input `{"username","followers_count","following_count","posts_count","followed_by_viewer":bool}` or `{"error":"not_found"}`.

**social.02 home_timeline**. In: viewer 1, limit 20, no cursor. Does: timeline entries of user 1 newest first, dropping muted authors and posts failing V; preload author, `repost_of` with its author, `quote_of` with its author (depth 2); per item, `liked_by_viewer` and `reposted_by_viewer` via one `IN`-list query each. Out: `{"items":[{"post":<post JSON>,"repost_of":<post JSON>|null,"quote_of":<post JSON>|null,"likes_count","liked_by_viewer","reposted_by_viewer"}],"next_cursor":{"created_at","post_id"}|null}`. Order: total, `created_at` descending, `post_id` descending. Bounded query count: the step's log records the number of statements; it must not grow with the page size (checked by the harness, not the diff). Cov: preload depth 2, N+1 bait.

**social.03 timeline_keyset_walk**. In: viewer 1, page size 7, follow `next_cursor` until exhausted, with the filter of social.02. Out: `{"pages","items","post_id_sum","first_post_ids":[first id of each page]}`. Cov: keyset with ties (S.ties).

**social.04 keyset_equals_offset**. In: viewer 1, page size 7. Does: walk social.03 and also `OFFSET`-based pages over the same ordered query (no filtering in the application for this step: filtering is folded into SQL with `NOT EXISTS` for blocks and mutes); compare. Out: `{"equal":bool,"items"}`.

**social.05 timeline_fanout_on_read**. In: viewer 2, limit 20. Does: compute the home timeline from `follows` + `posts` directly (no `timeline_entries`), applying V and mutes in SQL. Out: as social.02 without the flags: `{"items":[<post JSON>]}`. Order: as social.02 (`created_at` desc, `id` desc).

**social.06 followers_page**. In: user 1, viewer 1, page 1 of 20. Does: accepted followers newest follow first, each with `followed_back` = `EXISTS` an accepted follow from user 1 to them. Out: `{"total","items":[{"username","followed_back"}]}`. Order: follows `accepted_at` descending, follow `id` descending.

**social.07 mutuals**. In: user 1. Does: self-join on follows (both directions accepted). Out: `[username]`. Order: total, user id.

**social.08 friends_of_friends**. In: user 1, limit 10. Does: users followed by users that user 1 follows, excluding user 1, users already followed, and blocked users either way; count of connecting paths. Out: `[{"username","via"}]`. Order: total, `via` descending, user id.

**social.09 thread_view**. In: post 1, viewer 4; then post 100 (S.deep_tree), viewer 1. Does: all posts with `root_id` = the root plus the root, as a tree, applying V (an invisible post is shown as `{"id","hidden":true}` with its visible subtree kept). Out: `{"p1":[tree],"p100":{"count","max_depth"}|{"error":"not_found"}}`. Order: children by `created_at`, `id`.

**social.10 likers_preview**. In: posts 1, 2, 6 (in one call), 3 likers each. Does: for each post, its three most recent likers, in a single query with `ROW_NUMBER() OVER (PARTITION BY post_id ORDER BY created_at DESC, id DESC)`. Out: `{"<post_id>":[username]}`. Cov: per-parent limited preload.

**social.11 hashtag_feed**. In: `#RUST` (normalised to `rust`), viewer 7, limit 20. Out: `[<post JSON>]`. Order: total, `created_at` desc, `id` desc.

**social.12 trending_hashtags**. In: window `[NOW − 24h, NOW)`. Does: count non-deleted posts per hashtag in the window. Out: `[{"name","posts"}]`, top 10. Order: total, `posts` desc, `name` (binary).

**social.13 unread_counts**. In: users 1, 2, 3. Does: one grouped query: unread notifications per recipient for the given ids, zero for users without any. Out: `{"1","2","3"}` counts.

**social.14 notifications_page**. In: user 1, limit 20. Does: notifications with actor and post preloaded, excluding those whose actor is muted. Out: `[{"kind","actor","post_id"|null,"read":bool}]`. Order: total, `created_at` desc, `id` desc.

**social.15 blocked_visibility**. In: viewer 2, posts `[1, 6, 10, 4, 8, 7, 9]`. Does: apply V to each. Out: `{"<id>":true|false}`.

**social.16 username_prefix_search**. In: prefixes `["bob_", "BOB", "a_", "zz"]`. Does: `lower(username) LIKE lower(prefix) || '%'` with `_` and `%` escaped (MySQL: `CONCAT`), excluding suspended users. Out: per prefix `[username]` ordered by `lower(username)`, `id`. Cov: S.string_edge.

**social.17 posting_activity**. In: user 1. Does: own posts per UTC day for the last 30 days with `LAG` of the count and a running total (`SUM … OVER (ORDER BY day)`). Out: `[{"day","posts","prev","running"}]`, `prev` null for the first. Order: total, day.

**social.18 most_liked_recent**. In: last 7 days. Does: non-deleted public posts by non-private, non-suspended authors, ranked by `likes_count` with `DENSE_RANK()`, top 3 ranks. Out: `[{"post_id","likes_count","rank"}]`. Order: total, rank, `post_id`.

**social.19 who_to_follow_counts**. In: none. Does: users with `followers_count` ≥ 100 who are not suspended, with exact recount from `follows` side by side. Out: `{"users","mismatches"}`.

**social.20 conversation_participants**. In: root post 1. Does: distinct authors of the thread (root included), with their reply counts in the thread. Out: `[{"username","posts"}]`. Order: total, posts desc, user id.

**social.21 bulk_profile_fetch**. In: id lists: empty; `[1]`; 100,000 ids `1..100000` (most do not exist at scale 1). Does: count users `WHERE id IN (list)`; the large list exceeds SQLite's 32,766 and approaches Postgres's 65,535 bind limits, so the implementation chunks or uses an array/temp table: either is allowed. Out: `{"empty","one","huge"}`. Cov: S.in_list.

### Writes

**social.22 follow_public**. In: user 5 follows user 4. Does: transaction: insert accepted follow (`accepted_at = NOW`); `following_count + 1` on 5, `followers_count + 1` on 4 (SQL increments, lower user id first); notification `follow`; backfill user 5's timeline with user 4's 20 newest posts visible to 5. Out: `{"status","followers_count","timeline_added"}`. State: follow, users, notification, timeline.

**social.23 follow_private_then_accept**. In: user 7 follows user 3, then user 3 accepts. Does: first transaction: pending follow, `follow_request` notification, no counters; second: `status accepted`, `accepted_at = NOW + 1 second`, counters, and a `follow` notification to user 7 with actor 3. Out: `{"after_request":{"status","followers_count"},"after_accept":{"status","followers_count"}}`.

**social.24 follow_blocked_rejected**. In: user 5 follows user 3 (3 blocks 5). Out: `{"error":"forbidden"}`. State: unchanged.

**social.25 follow_self_rejected**. In: user 1 follows user 1, inserted directly without application validation. Out: `{"error":"check_violation"}`. State: unchanged.

**social.26 block_cascade**. In: user 1 blocks user 2. Does: transaction: insert block; delete follows both ways (decrementing the four counters for accepted ones); delete likes between them both ways (decrementing `likes_count`); delete timeline entries of each other's posts in both timelines. Out: `{"follows_removed","likes_removed","timeline_removed"}`. State: as described.

**social.27 create_post**. In: user 2, body `"Shipping #Rust today with @alice and @Dave #rust #NewTag"`, visibility public. Does: transaction: insert post; parse 2.13; find-or-create hashtags (`posts_count + 1` each); insert `post_hashtags`; insert mentions and `mention` notifications; `posts_count + 1`; fan-out per 5.2 with one `INSERT … SELECT` from follows. Out: `{"post_id","hashtags":[name],"mentions":[username],"fanout"}` (lists in order of first appearance). State: as described.

**social.28 create_post_too_long**. In: user 1, body of 501 scalar values (all `é` NFC, 1002 bytes); then 500 `🦀` (2000 bytes). Out: `[{"error":"validation"},{"post_id"}]`. Cov: S.unicode length counting.

**social.29 reply**. In: user 4 replies to post 2 with `"Agreed @Bob_99"`. Does: as social.27 plus `reply_to_id = 2`, `root_id = 1` (from the parent), parent `replies_count + 1`, `reply` notification to the parent author. Out: `{"post_id","root_id","parent_replies_count"}`.

**social.30 repost_and_undo**. In: user 4 reposts post 1, then reposts it again, then undoes. Does: insert repost (`body NULL`), `reposts_count + 1`, `posts_count + 1`, notification, fan-out; second insert hits U `(author_id, repost_of_id)`; undo deletes the repost row (cascading its timeline entries) and decrements. Out: `{"first":{"reposts_count"}|{"error"},"second":{"reposts_count"}|{"error"},"after_undo":{"reposts_count","posts_count"}}`. State: net unchanged except the notification.

**social.31 like_idempotent**. In: user 7 likes post 6 twice. Does: insert like; on `unique_violation` the operation is a no-op success; `likes_count + 1` only when inserted; notification once. Out: `{"first":"created"|"exists","second":"created"|"exists","likes_count"}`.

**social.32 concurrent_likes**. In: 32 concurrent tasks; task k (users 1000 + k, bulk users) likes post 1. Out: `{"likes_count","likes_rows"}`. Cov: C.concurrent_32, E.sqlite_busy.

**social.33 concurrent_double_like**. In: 8 concurrent tasks, all user 7 liking post 1. Out: `{"created","exists","likes_count"}`. Cov: C.concurrent_8, E.unique_race.

**social.34 concurrent_mutual_follow**. In: 2 concurrent tasks: 5 follows 7, and 7 follows 5 (both public). Each transaction increments counters on both users in ascending user id order, so no deadlock is possible. Out: `{"committed","followers":{"5","7"}}`. Cov: C.concurrent_2.

**social.35 concurrent_follow_deadlock_naive**. In: as social.34, but each task increments the followee first, then the follower, after a barrier between the two updates. Postgres and MySQL detect a deadlock; A.9 retries. Out: `{"committed","deadlocks_observed"}`. **Not applicable on SQLite.** Cov: E.deadlock.

**social.36 delete_post_tombstone**. In: post 1 by user 1. Does: transaction: `body NULL`, `deleted_at = NOW`; delete its `post_hashtags` (decrement `posts_count` per hashtag) and mentions; `posts_count − 1` on the author; parent `replies_count − 1` if it is a reply; timeline entries of the post deleted. Reposts and replies remain. Out: `{"hashtags_detached","timeline_removed"}`.

**social.37 hard_delete_user**. In: user 2. Does: transaction: before deleting, fix counters that cascades would otherwise break: decrement `followers_count`/`following_count` of the other side of every accepted follow, `likes_count` of every post they liked, `replies_count` of every parent they replied to, `reposts_count` of every post they reposted, `posts_count` of hashtags they used; delete the user (cascades: follows, blocks, mutes, posts and their likes, likes, mentions, notifications, timeline entries; replies by others get `reply_to_id NULL`, quotes `quote_of_id NULL`). Out: `{"posts_deleted","follows_deleted","likes_deleted"}` counted before. Note: deleting posts cascades reposts by others of those posts; their authors' `posts_count` must be decremented too. Cov: deep cascades with counter repair.

**social.38 mark_notifications_read**. In: user 1, up to the newest notification id at the time of the call. Does: one `UPDATE … SET read_at = NOW WHERE recipient_id = 1 AND read_at IS NULL AND id <= ?`. Out: `{"updated","unread_after"}`.

**social.39 expire_mutes**. In: NOW. Does: delete mutes with `expires_at <= NOW`. Out: `{"deleted"}`.

**social.40 counter_rebuild**. In: none. Does: set every user's three counters and every post's three counters from correlated subqueries in two `UPDATE` statements; count rows that changed by comparing before/after in a temporary snapshot read (one `SELECT` before, one after). Out: `{"users_changed","posts_changed"}`. Cov: correlated update at scale.

**social.41 trim_timelines**. In: keep 800 per user. Does: delete timeline entries ranked beyond 800 per user by `(created_at, post_id)` descending. Postgres and SQLite: `DELETE … WHERE (user_id, post_id) IN (SELECT … ROW_NUMBER() …)` (row values: SQLite 3.15+); MySQL cannot select from the delete target, so it wraps the ranking in a derived table. Out: `{"deleted"}`. **[dialect-specific SQL]**.

**social.42 timeline_backfill_insert_select**. In: user 9 (empty timeline after a clear: the step first deletes user 9's entries, then rebuilds). Does: one `INSERT INTO timeline_entries … SELECT` of the newest 800 posts of followees (and own), applying 5.2; then count. Out: `{"cleared","inserted"}`.

**social.43 edit_post_window**. In: user 1 edits post 9 and then post 1 (each on its own clone), new body `"Only for @dave and @carol"`. Edits are allowed iff `NOW − created_at <= 24 hours`, else `forbidden`. Does: update body, `edited_at = NOW`; reconcile hashtags and mentions (insert new ones with notifications, delete removed ones, adjust hashtag counters). Out: `{"post_9":{"mentions":[username]}|{"error"},"post_1":{"mentions":[username]}|{"error"}}`. Order: mentions by username (binary).

**social.44 suspend_user**. In: user 4. Does: `suspended_at = NOW`; delete their timeline entries from others' timelines (`author_id = 4`, using the denormalised column). Out: `{"timeline_removed"}`.

**social.45 timeline_pool_size_1**. In: social.02 with a connection pool of size 1 while the preloads run. Out: same shape as social.02. Cov: C.pool_size_1 (no nested checkout while a result is being streamed).

## 7. Coverage summary

- **S:** S.empty, S.single, S.null_heavy (02, 06), S.ties (02, 03, 04), S.unicode (28, 11), S.string_edge (16), S.in_list (21), S.key_kinds (blocks, post_hashtags, timeline_entries: 26, 36, 41), S.large (03, 40, 41), S.deep_tree (09), S.time (03). Not covered: S.decimal, S.float, S.blob, S.json, S.int_bounds, S.ident, S.wide.
- **C:** C.pool, C.txn (22-44), C.concurrent_2 (34, 35), C.concurrent_8 (33), C.concurrent_32 (32), C.pool_size_1 (45).
- **E:** E.none, E.deadlock (35), E.unique_race (33), E.sqlite_busy (32); domain `not_found` (01, 09), `forbidden` (24, 43), `check_violation` (25), `unique_violation` (30), `validation` (28).

## 8. Dialect flags and open questions

- Row-value `IN` and `DELETE` from a subquery on the same table differ (41). MySQL error 1093 forces a derived table.
- `lower()` on usernames is safe on all three because usernames are ASCII by validation.
- Bind-parameter limits for social.21: Postgres 65,535; SQLite 32,766 (default `SQLITE_MAX_VARIABLE_NUMBER` since 3.32); MySQL 65,535 prepared placeholders.
- Fan-out on write grows `timeline_entries` quadratically with the celebrity user at scale 100; `gen.rs` caps at 800 per user (5.3), matching social.41.
- Counter updates touching two users lock rows in ascending id order (social.34) on Postgres and MySQL.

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
