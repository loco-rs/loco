# Corpus app: messaging — ORM-neutral specification

Unit M-O1b. Status: draft v1 (2026-12-02). Read with PLAN §5A.3. Expected values are never written here; they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, concurrency, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". Coverage ids are the ids of `maturity/taxonomy.toml`; the provisional ids earlier drafts used are mapped in [`../ID-MAP.md`](../ID-MAP.md).

App-specific additions: none beyond `NOW` (section 1), the anchor rows and shape table of section 5, and the **[D]** dialect notes in the sections that use them.


## 1. Domain

Team chat in the style of a workplace messenger: workspaces, users with push devices, channels, groups and direct messages, messages numbered per conversation, threads, reactions, mentions, attachments with JSON metadata and binary thumbnails, and an edit history. Clients send with a client-generated id and retry freely; importers load history from other products in bulk; mobile clients upsert push tokens on every launch. Five years of production use: `client_msg_id` was added in year two (older rows NULL), `message_edits` in year three.

**What it stresses:** UUID primary keys (`S.key.uuid`) and UUID input normalisation; bulk insert and bulk upsert (`ON CONFLICT` / `ON DUPLICATE KEY` / `INSERT OR …`), with counts derived from the database afterwards; per-conversation sequence allocation under contention; idempotent writes; monotonic counters; deep eager loading (6 levels); keyset versus offset pagination over ties; case-sensitive search with literal `%`, `_` and `\`; JSON and blob round trips; a self-referencing FK with `ON DELETE SET NULL`; large batched deletes; cancellation in the middle of a bulk load.

`NOW` = `2026-03-01T12:00:00.000000Z`.

### 1.1 Identifier rule

New rows a step creates take their UUIDs from the step's inputs, so both implementations write the same ids. `U(k)` denotes `00000000-0000-4000-8000-` followed by `k` as 12 lowercase hexadecimal digits (`U(1)` = `00000000-0000-4000-8000-000000000001`). Steps use `U(k)` with `k` ≥ 1; `gen.rs` never generates ids with the prefix `00000000-0000-4000-8000-` except for the anchors of §5.1, which use `k` ≥ `0x100000000`. Bigint auto ids (`reactions`, `devices`, `message_edits`) are never emitted.

### 1.2 Message rules

- **R1 Sequence.** Sending to conversation *c* runs in one transaction: lock *c*'s row (`SELECT … FOR UPDATE`; **[D]** on SQLite the write transaction itself serialises), `seq` = `last_message_seq` + 1, insert the message (`created_at` NOW), set `last_message_seq` = `seq`, `last_message_at` = the message's `created_at`, `message_count` + 1, `updated_at` NOW. Mentions are parsed from the body as `@` followed by a handle of the workspace (`[a-z0-9_]{1,32}`, matched whole, case-sensitive, preceded by start or a non-word character); one `mentions` row per distinct mentioned **member** of *c*; non-members and unknown handles are ignored.
- **R2 Idempotency.** If `(sender_id, client_msg_id)` already exists, a send returns that message and writes nothing. A concurrent duplicate that loses the unique race re-reads and returns the winner.
- **R3 Unread.** A member's unread count in *c* = messages of *c* with `seq` > `last_read_seq`, `deleted_at` NULL, `sender_id` ≠ the member.
- **R4 Mark read.** `last_read_seq` only grows: setting it to *n* stores max(current, *n*) in one statement; *n* > `last_message_seq` is clamped to `last_message_seq`. **[D]** PostgreSQL and MySQL use `GREATEST`, SQLite the scalar `MAX(a, b)`.
- **R5 Soft delete.** Sets `deleted_at` NOW and `body` NULL, deletes the message's mentions and reactions; keeps attachments, edits and `seq`; `message_count` unchanged.
- **R6 DM key.** A DM's `dm_key` is the two member user ids, lowercase, sorted ascending as strings, joined by `:`.
- **R7 Display handle.** Where a step shows a sender, it emits `handle`; a deactivated sender shows as `handle` unchanged plus `"deactivated":true` only where the step lists that key.

## 2. Schema

Ten tables. `uuid`, `json` and `blob` follow CONVENTIONS section 7.

### 2.1 `workspaces`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `slug` | string(32) | no | | UQ |
| `name` | string(100) | no | | |
| `created_at` | timestamp | no | | |

### 2.2 `users`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | uuid | no | | PK |
| `workspace_id` | bigint | no | | FK → `workspaces.id` |
| `handle` | string(32) | no | | UQ with `workspace_id`; `[a-z0-9_]` only |
| `display_name` | string(100) | no | | any Unicode |
| `email` | string(254) | yes | NULL | bots have none |
| `is_bot` | boolean | no | false | |
| `deactivated_at` | timestamp | yes | NULL | |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.3 `devices`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `user_id` | uuid | no | | FK → `users.id` ON DELETE CASCADE |
| `token` | string(200) | no | | UQ; push token, case-sensitive ASCII |
| `platform` | string(8) | no | | `CHECK IN ('ios','android','web')` |
| `last_seen_at` | timestamp | no | | |
| `created_at`, `updated_at` | timestamp | no | | |

**[D]** Under MySQL's default collation two tokens differing only in case collide on the unique key; the generator never produces such pairs, and `token` should use a binary collation there.

### 2.4 `conversations`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | uuid | no | | PK |
| `workspace_id` | bigint | no | | FK → `workspaces.id` |
| `kind` | string(8) | no | | `CHECK IN ('dm','group','channel')` |
| `title` | string(100) | yes | NULL | NULL for DMs; UQ with `workspace_id` for channels is **not** enforced (two archived channels share a title) |
| `dm_key` | string(73) | yes | NULL | UQ; set iff `kind` = `dm` (R6) |
| `last_message_seq` | bigint | no | 0 | |
| `last_message_at` | timestamp | yes | NULL | NULL iff no messages |
| `message_count` | integer | no | 0 | counter cache of `messages` rows |
| `archived` | boolean | no | false | |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.5 `memberships` (composite key of 2)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `conversation_id` | uuid | no | | PK part 1; FK → `conversations.id` ON DELETE CASCADE |
| `user_id` | uuid | no | | PK part 2; FK → `users.id` |
| `role` | string(8) | no | `'member'` | `CHECK IN ('owner','member')` |
| `last_read_seq` | bigint | no | 0 | |
| `muted` | boolean | no | false | |
| `joined_at` | timestamp | no | | |

Index `ix_memberships_user (user_id)`.

### 2.6 `messages`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | uuid | no | | PK |
| `conversation_id` | uuid | no | | FK → `conversations.id` |
| `seq` | bigint | no | | UQ with `conversation_id` |
| `sender_id` | uuid | no | | FK → `users.id` |
| `parent_id` | uuid | yes | NULL | FK → `messages.id` ON DELETE SET NULL; same conversation; replies are one level deep |
| `body` | text | yes | NULL | NULL when deleted or attachment-only |
| `client_msg_id` | string(64) | yes | NULL | UQ with `sender_id`; NULL on rows older than 2022 |
| `reply_count` | integer | no | 0 | counter cache of non-deleted replies |
| `edited_at` | timestamp | yes | NULL | |
| `deleted_at` | timestamp | yes | NULL | |
| `created_at` | timestamp | no | | non-decreasing in `seq` within a conversation; many ties |

Indexes: `ix_messages_conv_created (conversation_id, created_at, seq)`, `ix_messages_parent (parent_id)`. **[D]** SQLite enforces FKs (and so `ON DELETE SET NULL`) only with `PRAGMA foreign_keys = ON`, which both implementations must set.

### 2.7 `reactions`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `message_id` | uuid | no | | FK → `messages.id` ON DELETE CASCADE |
| `user_id` | uuid | no | | FK → `users.id` |
| `emoji` | string(32) | no | | a Unicode emoji sequence or a `:shortcode:` |
| `created_at` | timestamp | no | | |

UQ `(message_id, user_id, emoji)`. **[D]** MySQL's default collation treats many distinct emoji as equal (they share a weight); `emoji` must use a binary collation there, or the unique key rejects legitimate rows.

### 2.8 `mentions` (composite key of 2)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `message_id` | uuid | no | | PK part 1; FK → `messages.id` ON DELETE CASCADE |
| `user_id` | uuid | no | | PK part 2; FK → `users.id` |

### 2.9 `attachments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | uuid | no | | PK |
| `message_id` | uuid | no | | FK → `messages.id` ON DELETE CASCADE |
| `filename` | string(255) | no | | any Unicode, may contain `/`, `\`, quotes |
| `content_type` | string(100) | no | | |
| `byte_size` | bigint | no | | `CHECK >= 0`; up to 5 GiB (beyond 32-bit) |
| `sha256` | char(64) | no | | lowercase hex of the file |
| `metadata` | json | yes | NULL | object; keys vary by content type |
| `thumbnail` | blob | yes | NULL | 0 bytes to 1 MiB |
| `created_at` | timestamp | no | | |

UQ `(message_id, sha256)`.

### 2.10 `message_edits`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `message_id` | uuid | no | | FK → `messages.id` ON DELETE CASCADE |
| `edit_no` | integer | no | | 1-based; UQ with `message_id` |
| `previous_body` | text | no | | body before this edit |
| `edited_at` | timestamp | no | | |

## 3. Relations

- A workspace has many users and conversations.
- A user has many devices (owned, deleted with the user), memberships, sent messages, reactions and mentions.
- A conversation has many memberships, and through them many users; it has many messages.
- A message belongs to a conversation and a sender; it may have a parent message in the same conversation (a thread root) and has many replies, reactions, mentions, attachments and edits.
- The deep preload chain of step M06 is workspace → conversations → root messages → replies → reactions → reacting user → that user's devices (6 hops).

## 4. Invariants

| Id | Invariant |
|---|---|
| messaging.inv01 | Per conversation: `message_count` = number of message rows; `last_message_seq` = max `seq` (0 if none); `last_message_at` = `created_at` of the max-`seq` message (NULL if none). |
| messaging.inv02 | Per conversation, `seq` values are exactly 1..`last_message_seq` with no gaps. |
| messaging.inv03 | `kind` = `dm` iff `dm_key` is set; a DM has exactly two memberships and `dm_key` equals R6 of them. The R6 part is checked in application code; the SQL checks the count and the iff. |
| messaging.inv04 | A reply's parent is in the same conversation and is itself not a reply. |
| messaging.inv05 | `reply_count` = number of non-deleted replies. |
| messaging.inv06 | A deleted message has `body` NULL, no mentions and no reactions. |
| messaging.inv07 | 0 ≤ `last_read_seq` ≤ the conversation's `last_message_seq`. |
| messaging.inv08 | A conversation with members has at least one `owner`. |
| messaging.inv09 | Edits of a message are numbered 1..n; `edited_at` is set iff n ≥ 1 and equals the last edit's `edited_at`. |
| messaging.inv10 | A deactivated user has no devices and no memberships. |
| messaging.inv11 | `created_at` is non-decreasing in `seq` within a conversation. |
| messaging.inv12 | `sha256` is 64 characters from `0-9a-f`. |
| messaging.inv13 | Mentions and reactions name users of the message's workspace. |

INV note: messages are hard-deleted only by M30 (whole conversation) and M34 (one message, leaving a seq gap). messaging.inv02 is checked after every step except M34; messaging.inv01 holds after M34 because M34 recomputes the counters. Both skip `acme-drifted` until M33 has run (§5.1).

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows

Anchor UUIDs are `U(0x100000000 + n)` written here as `A(n)`.

- **Workspace `tiny`** (fixed content, the deep-preload fixture):
  - users `tiny_a` A(1), `tiny_b` A(2), `tiny_c` A(3), each with devices: `tiny_a` tokens `tok-a1`, `tok-a2`; `tiny_b` `tok-b1`; `tiny_c` none.
  - conversations `tiny-general` A(11) (channel, members a owner, b, c) and `tiny-quiet` A(12) (group, members a owner, b; no messages).
  - `tiny-general` messages seq 1–6, `created_at` NOW − 6 h + seq minutes: 1 root by a `hello`; 2 reply to 1 by b `hi`; 3 reply to 1 by c `hey @tiny_a`; 4 root by b `lunch?`; 5 root by c, deleted; 6 reply to 4 by a `yes`. Reactions: on 1 `👍` by b and c, `🎉` by c; on 2 `👍` by a; on 4 `:pizza:` by a. Mentions: message 3 → `tiny_a`.
- **Workspace `acme`:**
  - users `alice` A(101) (owner of most anchor conversations), `bob` A(102), `carol` A(103), `dave` A(104) (to be deactivated; 3 devices, 5 memberships), `erin` A(105), `zoe` A(106) (display name `Zoë 🦊`), `bot` A(107) (`is_bot`, email NULL).
  - `acme-general` A(201): channel, all anchor users plus 1,000 generated members; 500 messages.
  - `acme-history` A(202): channel, alice and bob; 1,050 messages by bob and alice alternately; `created_at` advances by one second every 10 messages, so seqs 1–10 share a `created_at`, 11–20 the next, etc. (`S.sort.ties`). alice `last_read_seq` 1,000; bob 1,050.
  - `acme-thread` A(203): root message `thread-root` A(301) at seq 1 with 25 replies (seq 2–26); replies 5, 10 and 15 deleted; `reply_count` 22.
  - `acme-search` A(204): 12 messages whose bodies are, by seq: `Café open`, `CAFÉ OPEN`, `cafe open`, `Café` written NFD (`Cafe` + U+0301), `50%_off today`, `50% off today`, `500_off`, `path a\b`, `path a\\b`, `percent %`, `under_score`, `` (empty string).
  - `acme-files` A(205): message A(311) with attachments A(401) `report.pdf` (metadata `{"pages":12,"author":"Ålice"}`, thumbnail 16 bytes `00..0f`), A(402) `photo.jpg` (metadata `{"width":4032,"height":3024,"exif":{"iso":100,"lens":null}}`, thumbnail NULL), A(403) `empty.bin` (`byte_size` 0, metadata `{}`, thumbnail empty blob), A(404) `huge.iso` (`byte_size` 5368709120, metadata NULL).
  - `acme-purge` A(206): channel with 2,345 messages, each with 0–3 reactions, 0–2 mentions, 10% with an attachment, 5% with edits, 100 thread replies.
  - `acme-drifted` A(207): 40 messages but `message_count` 37, `last_message_seq` 39 (a counter drift left by an old bug; it violates messaging.inv01 on purpose until M33 runs; messaging.inv01 and messaging.inv02 skip this id before M33).
  - DM alice–bob A(208) (`dm_key` per R6) with 30 messages; alice `muted` false; group `acme-ops` A(209) (alice owner, bob, carol, dave) with 200 messages; alice muted.
  - `acme-race` A(210): channel, members alice and `race01`–`race32` (generated handles, fixed ids A(501)–A(532)); 10 messages.
  - Devices with tokens `dev-0001` … `dev-0200` belonging to generated acme users (used by M26).
  - Message `popular` A(321) in `acme-general` with reactions: `👍` ×40, `🎉` ×40, `❤️` ×12, `:+1:` ×3.
- **Workspace `bulk`:** generated content only.

### 5.2 Generated rows

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| `workspaces` | 3 | 3 | 3 | anchors; generated rows go to `acme` (70%) and `bulk` (30%) |
| `users` | 3,000 | 30,000 | 300,000 | 2% bots, 3% deactivated; at least 1,300 active non-bot `acme` users at every scale (M26) |
| `devices` | 3,000 | 30,000 | 300,000 | 0–4 per active user |
| `conversations` | 600 | 6,000 | 60,000 | DM 60%, group 25%, channel 15% |
| `memberships` | 20,000 | 200,000 | 2,000,000 | channel sizes Zipf, max 5,000 |
| `messages` | 200,000 | 2,000,000 | 20,000,000 | per conversation Zipf; 8% replies; 2% deleted; 4% edited; 70% with `client_msg_id` |
| `reactions` | 100,000 | 1 M | 10 M | 70% `👍` |
| `mentions` | 15,000 | 150,000 | 1.5 M | |
| `attachments` | 10,000 | 100,000 | 1 M | thumbnails 0–64 KiB |
| `message_edits` | 12,000 | 120,000 | 1.2 M | 1–5 per edited message |

### 5.3 Shapes this app must include

| Shape | Table(s) | What `gen.rs` does |
|---|---|---|
| `S.key.uuid` | `users`, `conversations`, `messages`, `attachments` | random v4 ids, including ids that differ only in the last hex digit and ids with leading `0`/`f` |
| `S.key.composite2` | `memberships`, `mentions` | |
| `S.sort.ties` | `messages.created_at` | bursts of up to 50 messages sharing `created_at` |
| `S.uni.normalization`, `S.uni.astral`, `S.uni.bidi_invisible` | `display_name`, `body`, `filename`, `emoji` | NFC/NFD pairs, ZWJ emoji sequences, RTL, astral-plane characters |
| `S.str.empty_ws`, `S.str.quoting`, `S.str.like_meta` | `body` | empty, whitespace-only, 100,000 characters, `%`, `_`, `\`, quotes, U+0000-free control characters |
| `S.null.heavy` | `messages.client_msg_id`, `parent_id`, `body` | NULL on rows older than 2022 |
| `S.json.structure` | `attachments.metadata` | nested objects, arrays, `null` values, empty object, numbers up to 2^53 |
| `S.blob.edge` | `attachments.thumbnail` | empty, single `00`, all 256 byte values, 1 MiB |
| `S.in.empty` | — | step inputs with 1,000 and 0 ids |
| `S.int.bounds` | `attachments.byte_size`, `seq` | values above 2^32; one generated conversation with `last_message_seq` 2^40 |
| `S.rows.large_1e6` | `messages`, `reactions` | |
| `S.tree.self_ref_50` | `messages.parent_id` | n/a: replies are one level deep by rule (messaging.inv04); the self-reference is exercised by M05, M20 and M34 |
| `S.rows.empty` | `reactions`, `mentions`, `attachments`, `message_edits` | non-anchor rows removed |

## 6. Workload steps

Users and conversations are named by handle and anchor name. "Message shape" is `{id, seq, sender, parent_id, body, edited, deleted}` with `sender` the handle, `edited` = `edited_at` is set, `deleted` = `deleted_at` is set.

### 6.1 Reads

**M01 `conversation_list`.** alice's conversations in `acme` (via memberships), not archived. Returns `[{id, kind, title, last_message_seq, unread, muted}]` (`unread` per R3), total order by `last_message_at` descending with NULLs last, then `id` ascending.

**M02 `history_latest_page`.** `acme-history`, the 50 messages with the highest `seq`. Returns message shapes, total order by `seq` descending.

**M03 `keyset_walk`.** `acme-history` in order (`created_at`, `seq`) ascending, pages of 100, each page fetched with the keyset condition `(created_at, seq) > (last created_at, last seq)` written as `created_at > x OR (created_at = x AND seq > y)`. Returns `[{first_seq, last_seq, count}]` for every page until an empty page (11 entries; the empty page is not listed).

**M04 `offset_vs_keyset`.** Page 7 (rows 601–700) of the same ordering, by `LIMIT 100 OFFSET 600` and by keyset from the last row of page 6. Returns `{offset_seqs, keyset_seqs, equal}`.

**M05 `thread_view`.** `thread-root` and its replies. Returns `{root, replies}`: message shapes, replies in total order by `seq`; deleted replies appear with `body` NULL.

**M06 `deep_preload_tiny`.** Workspace `tiny`, nested: `{slug, conversations:[{title, messages:[{seq, sender, body, replies:[{seq, sender, body, reactions:[{emoji, user:{handle, devices:[token…]}}]}], reactions:[…same…]}]}]}`. Conversations ordered by `title`; messages = root messages (no parent) not deleted, by `seq`; replies by `seq`; reactions by `emoji` code points then `user.handle`; devices tokens ascending. The query count is not part of the output (the perf harness measures it).

**M07 `mentions_inbox`.** Messages mentioning `tiny_a` in workspace `tiny`, plus messages mentioning alice in `acme`, each newest first by (`created_at` desc, `seq` desc), at most 20. Returns `{tiny:[{conversation, seq, body}], acme:[…]}` with `conversation` the title (NULL for DMs).

**M08 `search_case_sensitive`.** In `acme-search`, messages whose body contains the substring `Café` (NFC, case-sensitive, accent-sensitive, byte comparison). Returns seqs ascending. **[D]** MySQL `LIKE` under the default collation is case- and accent-insensitive; use a binary collation for this predicate.

**M09 `search_literal_wildcards`.** In `acme-search`: bodies containing `50%_off` literally; bodies containing `a\b` (one backslash) literally; bodies containing `_` literally. Returns `{percent_underscore, backslash, underscore}` seq lists ascending. User input is escaped before use in a pattern. **[D]** MySQL treats `\` as the default `LIKE` escape and as a string-literal escape; PostgreSQL treats `\` as the default `LIKE` escape; SQLite has no default escape. Use an explicit `ESCAPE` character.

**M10 `attachments_of_message`.** Attachments of A(311). Returns `[{id, filename, byte_size, sha256, metadata, thumbnail}]` total order by `filename`. `huge.iso`'s `byte_size` exceeds 32 bits; `empty.bin`'s thumbnail is `""`, `photo.jpg`'s is `null`.

**M11 `in_list_lookup`.** Input: a list of 1,000 UUIDs, the ids of `acme-history` messages with seq 1..900 in descending seq order followed by `U(0x7f0001)` … `U(0x7f0064)` (100 absent ids). Returns `{found, seqs}`: the count and the found seqs ascending. Then the empty list: `{found:0, seqs:[]}`; value `{thousand, empty}`. **[D]** An empty `IN ()` is a syntax error on PostgreSQL and MySQL; implementations must short-circuit.

**M12 `uuid_case_input`.** Look up conversation by the id of `acme-files` written in upper case and of `acme-history` written with surrounding braces `{…}`. Inputs are normalised to lowercase `8-4-4-4-12` before querying. Returns `[{input_index, id, title}]`. **[D]** PostgreSQL `uuid` parses both forms; MySQL `char(36)` would match the upper-case form by collation but not the braced one; SQLite matches neither without normalisation.

**M13 `json_metadata_filter`.** Attachments in `acme` whose `metadata` has a numeric `width` ≥ 1000 (`photo.jpg` and generated rows). Returns ids ascending. Filtering with the dialect's JSON operators or in application code are both allowed; the output is the same.

**M14 `reaction_summary`.** Message `popular`. Returns `[{emoji, count, first_users}]` with `first_users` the 3 smallest handles of reacting users ascending, total order by `count` desc then `emoji` by Unicode code points ascending (sort in application code; collations disagree on emoji).

**M15 `active_senders_week`.** For each `acme` conversation with at least one message in [NOW − 7 days, NOW): the number of distinct senders. Returns `[{id, senders}]` total order by `senders` desc, `id` asc; first 25.

**M16 `unread_total`.** alice's total unread (R3) over non-muted memberships in `acme`, and the number of conversations contributing. Returns `{total, conversations}`.

### 6.2 Single-connection writes

**M17 `send_message`.** alice sends `hi @bob and @nobody and @carol` to `acme-general` with id `U(1)`, `client_msg_id` `m17`. Returns `{message, conversation:{last_message_seq, message_count}, mentions}` with `mentions` the mentioned handles ascending (`bob`, `carol`; `nobody` does not exist).

**M18 `send_idempotent`.** alice sends `once` to `acme-general` with `client_msg_id` `m18` and id `U(2)`, then sends `once again` with the same `client_msg_id` and id `U(3)`. Returns `{first, second, rows}`: message shapes (identical), and the number of messages with that `client_msg_id` (1).

**M19 `send_reply`.** bob replies `ack` (id `U(4)`) to `thread-root`. Returns `{reply, root_reply_count}`.

**M20 `edit_twice`.** alice edits `tiny-general` seq 1 (`hello`) to `hello all` then `hello everyone`, each edit at NOW and NOW + 1 s. Returns `{message, edits:[{edit_no, previous_body, edited_at}]}` by `edit_no`.

**M21 `soft_delete`.** Delete `tiny-general` seq 1 per R5. Returns `{message, reactions, mentions, attachments, reply_count_of_parent}` — the message shape and counts after (seq 1 is a root: last key is `null`).

**M22 `reaction_toggle`.** bob adds `🎉` to `tiny-general` seq 4 (insert, ignore if present), adds it again, removes it, removes it again. Returns the reaction count for (seq 4, `🎉`) after each of the four operations, as a list.

**M23 `mark_read_monotonic`.** alice in `acme-history`: mark read 1,040, then 500, then 2,000 (clamped). Returns the three stored `last_read_seq` values.

**M24 `bulk_import`.** Create conversation `import` id `U(0x10)` (channel, workspace `acme`, alice owner) and import 10,000 messages from bob and alice alternately, bodies `imported <i>`, ids `U(0x100000 + i)`, `client_msg_id` NULL, `created_at` 2025-01-01T00:00:00Z + *i* seconds, for *i* = 1 … 10,000, in 10 multi-row inserts of 1,000 rows, each in its own transaction; counters updated once at the end. Returns `{count, min_seq, max_seq, last_message_at, message_count}`.

**M25 `bulk_upsert_devices`.** 500 device tokens `dev-0001` … `dev-0500` for user `erin`, platform `ios`, `last_seen_at` NOW: one multi-row upsert keyed on `token` (existing rows get `user_id`, `platform`, `last_seen_at`, `updated_at` replaced; `created_at` kept). Returns `{inserted, updated, erin_devices}` where `inserted` = rows with `created_at` = NOW and `updated` = rows with `token` in the input and `created_at` ≠ NOW, both counted from the database after the statement (not from the driver's affected-row count). **[D]** MySQL's affected-rows reports 2 per updated row; PostgreSQL and SQLite report 1.

**M26 `bulk_add_members`.** Add 1,000 generated `acme` users (the 1,000 smallest ids among non-deactivated, non-bot users, of which the generator guarantees 300 are already members of `acme-general`) as `member`s with `joined_at` NOW, inserting and ignoring conflicts; existing memberships keep `role`, `last_read_seq` and `joined_at`. Returns `{members, new_members, owners}`.

**M27 `mark_all_read`.** For alice, set every `acme` membership's `last_read_seq` to the conversation's `last_message_seq` in one statement. Returns `{rows_changed, unread_total_after}` with `rows_changed` = memberships whose value changed (counted before and after, not from the driver).

**M28 `leave_last_owner`.** alice leaves `acme-ops` (the only owner). In one transaction: delete her membership; the remaining member with the earliest `joined_at` (ties: smallest `user_id`) becomes `owner`. Returns `[{handle, role}]` ascending by handle.

**M29 `deactivate_user`.** Deactivate `dave`: `deactivated_at` NOW, devices deleted, memberships deleted (with M28's owner rule for any conversation where he was the only owner), messages kept. Returns `{devices, memberships, messages}` counts for dave after.

**M30 `purge_conversation`.** Delete `acme-purge` and everything under it in batches: repeatedly, in one transaction each, take the 500 messages with the smallest `seq`, delete their edits, attachments, mentions and reactions, then those messages (replies referencing a message in a later batch get `parent_id` NULL by the FK); finally delete memberships and the conversation. Returns `{batches, messages_left, conversation_exists}`.

**M31 `dm_get_or_create`.** Get-or-create the DM alice–bob (exists) and alice–carol (new, id `U(0x20)`, both `member`). Returns `[{pair, id, created}]` in input order.

**M32 `dm_key_conflict`.** Insert a DM with id `U(0x21)` and the alice–bob `dm_key` directly. Returns `{"error":"unique_violation"}`.

**M33 `recount_counters`.** Recompute `message_count`, `last_message_seq` and `last_message_at` for every conversation in `acme` in one statement or one per conversation, inside one transaction. Returns the ids whose values changed, ascending (`acme-drifted`).

**M34 `hard_delete_root`.** Hard-delete `thread-root` (moderation removal). Its replies get `parent_id` NULL by `ON DELETE SET NULL`; its reactions, mentions, attachments and edits go by cascade; conversation counters are recomputed (INV note in §4). Returns `{replies_with_null_parent, message_count, last_message_seq}`.

**M35 `duplicate_attachment`.** Add to A(311) an attachment id `U(0x30)` with the same `sha256` as `report.pdf`. Returns `{"error":"unique_violation"}`.

**M36 `long_body_roundtrip`.** alice sends to `acme-general` (id `U(5)`) a body of 100,000 code points: the sequence `a`, `é`, `𝄞`, `👩‍💻` (4 code points), `\`, `%`, `'`, `"` repeated, truncated to exactly 100,000 code points. Read it back. Returns `{code_points, utf8_bytes, sha256}` of the stored body (sha256 lowercase hex of its UTF-8 bytes).

**M37 `blob_roundtrip`.** Insert three attachments on A(311) with ids `U(0x31)`–`U(0x33)` and thumbnails: empty; the single byte `00`; 1,048,576 bytes with byte *i* = *i* mod 251. Read back. Returns `[{id, length, sha256, head}]` in id order, `head` the first 16 bytes as hex.

### 6.3 Concurrency

**M38 `concurrent_send`** (C: 32, E: deadlock/serialization retry). `race01`–`race32` each send one message to `acme-race` (ids `U(0x40)`–`U(0x5f)`) after a barrier, per R1, retrying up to 5 times. Returns `{sent, seqs_contiguous, last_message_seq, message_count}` where `seqs_contiguous` is whether the new seqs are exactly 11–42.

**M39 `dm_race`** (C: 8, E: unique-violation race). 8 tasks get-or-create the DM alice–erin (each with its own candidate id `U(0x60 + task)`). A task that loses the insert on `dm_key` re-reads. Returns `{dm_rows, distinct_ids_returned, outcomes}` with `outcomes` sorted (`created` once, `existing` seven times).

**M40 `reaction_race`** (C: 16). 16 tasks add `🔥` to `tiny-general` seq 4 as `tiny_c` (same user), then, after a second barrier, 16 tasks add `🚀` as 16 distinct `acme-race` users to `popular`. Insert-or-ignore. Returns `{same_user_rows, distinct_user_rows}`.

**M41 `mark_read_race`** (C: 8). 8 tasks each mark `acme-history` read for alice (stored value 1,000) with value 1,000 + 5 × task, task = 1 … 8, per R4. Returns the final `last_read_seq` (1,040).

**M42 `pool_size_one`** (C: pool exhaustion). Pool size 1, acquire timeout 5 s; 8 tasks each run M16 for alice. Returns `{completed, all_equal}`.

**M43 `cancel_mid_bulk`** (E: cancellation). Same as M24 but 5,000 messages in 5 chunk transactions into conversation `U(0x11)` with message ids `U(0x200000 + i)`; the task is cancelled after chunk 2 commits and while chunk 3's transaction is open (Rust: the future is dropped at a barrier inside chunk 3 after its insert and before its commit; Ruby: an exception is raised at the same point). Then counters are recomputed as in M33. Returns `{messages, message_count, open_transactions}` with `open_transactions` = whether a later query on the same pool sees any uncommitted chunk-3 row (must be `false`).

## 7. Coverage summary

| Step | S | C | E |
|---|---|---|---|
| M01 | S.sort.ties, S.null.heavy | pool | |
| M02–M04 | S.sort.ties, S.key.uuid, S.rows.large_1e6 | pool | |
| M05 | S.null.heavy | pool | |
| M06 | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | pool | |
| M07 | S.sort.ties | pool | |
| M08–M09 | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible, S.str.empty_ws, S.str.quoting, S.str.like_meta | pool | |
| M10 | S.json.structure, S.blob.edge, S.int.bounds | pool | |
| M11 | S.in.empty, S.key.uuid | pool | |
| M12 | S.key.uuid | pool | |
| M13 | S.json.structure | pool | |
| M14 | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | pool | |
| M15–M16 | S.time.dst, S.time.range, S.time.precision, S.time.offset | pool | |
| M17–M19 | S.key.uuid | transaction (row lock) | |
| M20–M23 | | transaction | |
| M24 | S.rows.large_1e6 | transaction per chunk | |
| M25 | | upsert | |
| M26 | S.key.composite2 | insert-ignore | |
| M27 | | single statement | |
| M28–M29 | S.sort.ties | transaction | |
| M30 | S.rows.large_1e6 | transaction per batch | |
| M31 | | transaction | |
| M32 | | | unique |
| M33 | | transaction | |
| M34 | | transaction | FK set-null |
| M35 | | | unique |
| M36 | S.str.empty_ws, S.str.quoting, S.str.like_meta, S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | | |
| M37 | S.blob.edge | | |
| M38 | | concurrent 32 | deadlock / serialization retry |
| M39 | | concurrent 8 | unique race |
| M40 | | concurrent 16 | unique race (ignored) |
| M41 | | concurrent 8 | |
| M42 | | pool size 1 | pool exhaustion wait |
| M43 | | transaction | cancellation mid-transaction |
