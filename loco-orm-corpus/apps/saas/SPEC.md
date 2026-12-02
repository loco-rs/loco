# saas: multi-tenant project tracker

Corpus app spec, unit M-O1a. ORM-neutral: no Ruby, no Rust, no ORM API names. **Read Appendix A (shared conventions) before anything else**: run model, clock, output format, error labels and logical types are defined there and used without repetition below.

`NOW = 2025-03-10T15:30:00.000000Z` (a Monday, the day after US daylight-saving time began at 2025-03-09T07:00:00Z).

## 1. Domain

A B2B issue tracker sold per seat, in production since 2019. Each customer is an account (tenant) on its own subdomain; users are global identities who belong to one or more accounts through memberships with a role. Accounts own projects, projects own numbered issues (`OPS-42`), issues carry labels and comments, and every change writes an audit row.

**What it stresses** (PLAN §5A.3: tenant scoping, roles, soft delete, audit log, per-tenant uniqueness), expanded:
- **Tenant scoping on every query.** Every tenant-owned table carries `account_id`, including the denormalised copy on `issues` and `comments`; every read step is parameterised by account and must not leak another tenant's rows, even when ids are guessed (step 04).
- **Roles** as a string enum with an explicit rank (owner > admin > member > guest) that is ordered by `CASE`, not by the label.
- **Soft delete** on accounts, memberships, projects, issues and comments, with three visibilities (default, with deleted, only deleted), cascading soft delete, and restore.
- **Per-tenant uniqueness** that must ignore soft-deleted rows (partial unique indexes, with a generated-column variant on MySQL), and case-insensitive uniqueness through expression indexes.
- **Audit log**: append-only, no foreign keys, polymorphic subject and polymorphic actor, JSON change sets, a NULL tenant for platform events, about 10^6 rows at scale 100.
- Per-project issue numbering under concurrency, optimistic locking, counter caches, a reserved-word column (`key`), and an `int` sequence that reaches its maximum.

## 2. Schema

Eleven tables. Types are the logical types of A.7. "PK" = primary key, "U" = unique, "IX" = plain index, "FK" = foreign key with its `ON DELETE` action. Every `created_at`/`updated_at` is `timestamp NOT NULL` with no default (A.2).

### 2.1 `accounts`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| name | string(255) | no | | |
| subdomain | string(63) | no | | U `index_accounts_on_subdomain`; `CHECK (subdomain = lower(subdomain))`; MySQL collation `utf8mb4_bin` |
| plan | enum_str(free, team, business, enterprise) | no | `'free'` | |
| status | enum_int{0: active, 1: suspended, 2: cancelled} | no | `0` | Rails-style integer enum |
| seats_limit | int | yes | | NULL = unlimited; not enforced by the database (overage is billed) |
| trial_ends_at | timestamp | yes | | |
| billing_email | string(255) | yes | | |
| settings | json | no | `'{}'` | MySQL: expression default `(JSON_OBJECT())` (**dialect-specific**) |
| deleted_at | timestamp | yes | | soft delete |
| created_at, updated_at | timestamp | no | | |

### 2.2 `users` (global, not tenant-owned)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| email | string(255) | no | | U on expression `lower(email)` (`index_users_on_lower_email`); stored as typed, so mixed case exists |
| name | string(255) | no | | S.unicode |
| password_digest | string(60) | yes | | NULL for SSO-only users |
| locale | string(10) | yes | | |
| time_zone | string(64) | no | `'Etc/UTC'` | IANA name |
| last_sign_in_at | timestamp | yes | | |
| sign_in_count | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.3 `memberships`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE |
| user_id | ref → users | no | | FK CASCADE; IX `(user_id)` |
| role | enum_str(owner, admin, member, guest) | no | `'member'` | |
| invited_by_id | ref → users | yes | | FK SET NULL |
| accepted_at | timestamp | yes | | NULL = legacy pending membership (pre-2022 invite flow) |
| deleted_at | timestamp | yes | | soft delete |
| created_at, updated_at | timestamp | no | | |

Unique "one live membership per user per account": Postgres/SQLite partial U `(account_id, user_id) WHERE deleted_at IS NULL`. **MySQL variant:** stored generated column `live_flag TINYINT AS (IF(deleted_at IS NULL, 1, NULL)) STORED`, U `(account_id, user_id, live_flag)`. The generated column exists only on MySQL and is excluded from table dumps and outputs.

### 2.4 `projects`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE; IX `(account_id, position)` |
| key | string(10) | no | | **reserved word on MySQL** (S.ident); `CHECK (key = upper(key))` (quoted in every clause) |
| name | string(255) | no | | |
| description | text | yes | | |
| lead_id | ref → users | yes | | FK SET NULL |
| position | int | no | `0` | |
| issues_count | int | no | `0` | counter cache: issues of this project with `deleted_at IS NULL` |
| next_issue_number | int | no | `1` | per-project sequence |
| archived_at | timestamp | yes | | |
| deleted_at | timestamp | yes | | soft delete |
| created_at, updated_at | timestamp | no | | |

Partial U `(account_id, key) WHERE deleted_at IS NULL` (per-tenant key reuse after soft delete). MySQL variant as in 2.3 (`live_flag`).

### 2.5 `issues`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE; denormalised tenant key; IX `(account_id, status)` |
| project_id | ref → projects | no | | FK CASCADE; IX `(project_id, created_at)` |
| number | int | no | | U `(project_id, number)` |
| title | string(500) | no | | may be `''` (pre-validation legacy rows) |
| body | mediumtext | yes | | MySQL `MEDIUMTEXT` so the 1 MiB shape fits (**dialect-specific**) |
| status | enum_str(open, in_progress, blocked, done, wontfix) | no | `'open'` | |
| priority | smallint | no | `2` | `CHECK (priority BETWEEN 0 AND 4)`; 0 = urgent |
| assignee_id | ref → users | yes | | FK SET NULL; IX |
| reporter_id | ref → users | no | | FK RESTRICT (users with issues are never hard-deleted) |
| due_on | date | yes | | |
| estimate_points | decimal(5,1) | yes | | `CHECK (estimate_points >= 0)` **[sqlite-decimal]** |
| closed_at | timestamp | yes | | |
| lock_version | int | no | `0` | optimistic lock |
| deleted_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.6 `labels`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE |
| name | string(50) | no | | U expression `(account_id, lower(name))` |
| color | string(7) | no | `'#cccccc'` | |
| created_at, updated_at | timestamp | no | | |

### 2.7 `issue_labels` (no surrogate key)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| issue_id | ref → issues | no | | FK CASCADE |
| label_id | ref → labels | no | | FK CASCADE; IX `(label_id)` |
| created_at | timestamp | no | | no `updated_at` |

PK `(issue_id, label_id)` (S.key_kinds: composite of 2).

### 2.8 `comments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE |
| issue_id | ref → issues | no | | FK CASCADE; IX `(issue_id, created_at)` |
| author_id | ref → users | yes | | FK SET NULL |
| body | text | no | | |
| edited_at | timestamp | yes | | |
| deleted_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.9 `api_keys`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE; IX |
| name | string(100) | no | | |
| token_digest | string(64) | no | | U; lowercase hex SHA-256 of the token |
| prefix | string(8) | no | | shown in UI |
| scopes | string(255) | no | `'read'` | comma-separated legacy list; entries may carry spaces |
| created_by_id | ref → users | yes | | FK SET NULL |
| last_used_at | timestamp | yes | | |
| expires_at | timestamp | yes | | NULL = never |
| revoked_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.10 `audit_events` (append-only, no foreign keys)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | bigint | yes | | **no FK** (rows outlive hard-deleted accounts); NULL for platform events; IX `(account_id, created_at, id)` |
| actor_type | enum_str(User, ApiKey, System) | no | | polymorphic actor |
| actor_id | bigint | yes | | NULL iff `actor_type = 'System'` |
| action | string(100) | no | | dotted, e.g. `issue.updated`, `platform.maintenance` |
| auditable_type | string(50) | yes | | polymorphic subject: `Account`, `Project`, `Issue`, `Membership`, `ApiKey` |
| auditable_id | bigint | yes | | IX `(auditable_type, auditable_id)` |
| audited_changes | json | yes | | `{"column":[old,new],...}`; `changes` was avoided because it collides with ActiveRecord's dirty-tracking method |
| ip_address | string(45) | yes | | IPv4 or IPv6 text |
| request_id | uuid_s | yes | | |
| created_at | timestamp | no | | no `updated_at` |

### 2.11 `invitations`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| account_id | ref → accounts | no | | FK CASCADE; IX `(account_id, email)` |
| email | string(255) | no | | |
| role | enum_str(admin, member, guest) | no | | |
| token | string(32) | no | | U; MySQL collation `utf8mb4_bin` |
| invited_by_id | ref → users | no | | FK CASCADE |
| expires_at | timestamp | no | | |
| accepted_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

## 3. Relations

- An account **has many** memberships, projects, issues, labels, comments, api keys, invitations; it **has many users through** memberships (live ones only, by default).
- A user **has many** memberships and **many accounts through** memberships (many-to-many through a model with its own attributes: role, acceptance, soft delete).
- A membership **belongs to** an account, a user, and optionally an inviting user (second, nullable association to the same table).
- A project **belongs to** an account and optionally a lead user; **has many** issues.
- An issue **belongs to** an account, a project, a reporter (user), optionally an assignee (user): two associations to `users` from one table. It **has many** comments and **many labels through** `issue_labels` (join table without its own id).
- A comment **belongs to** an issue, an account, and optionally an author.
- An audit event has a **polymorphic belongs-to** subject (`auditable_type`, `auditable_id`) over Account, Project, Issue, Membership, ApiKey, and a **polymorphic actor** (`actor_type`, `actor_id`) over User and ApiKey, with `System` meaning no actor row. An issue **has many** audit events as its auditable subject (polymorphic has-many).
- An invitation **belongs to** an account and an inviting user.

## 4. Invariants

Each is in `invariants.sql` with the same id.

| Id | Statement |
|---|---|
| saas.inv01 | An issue's `account_id` equals its project's `account_id`. |
| saas.inv02 | A comment's `account_id` equals its issue's `account_id`. |
| saas.inv03 | An `issue_labels` row links an issue and a label of the same account. |
| saas.inv04 | `projects.issues_count` equals the number of its issues with `deleted_at IS NULL`. |
| saas.inv05 | `projects.next_issue_number` is greater than every `number` of its issues, deleted ones included. |
| saas.inv06 | `closed_at IS NOT NULL` exactly when `status IN ('done','wontfix')`. |
| saas.inv07 | Every account with `deleted_at IS NULL` and status active or suspended has at least one live, accepted owner membership. |
| saas.inv08 | No two live memberships share `(account_id, user_id)` (also enforced by an index; checked because the MySQL variant relies on a generated column). |
| saas.inv09 | Every issue of a soft-deleted project is soft-deleted. |
| saas.inv10 | A live issue's assignee, if any, has a live membership in the issue's account. |
| saas.inv11 | `audit_events.account_id IS NULL` exactly when `action` starts with `platform.`. |
| saas.inv12 | `audit_events.actor_id IS NULL` exactly when `actor_type = 'System'`. |
| saas.inv13 | `lock_version >= 0` and `sign_in_count >= 0`. |
| saas.inv14 | A label's name is unique per account case-insensitively (index-backed; checked because ASCII-only `lower()` on SQLite makes the index weaker there, see section 8). |

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows (every shape-set; S.empty removes those named in 5.4)

**accounts**

| id | name | subdomain | plan | status | seats_limit | trial_ends_at | deleted_at | settings | created_at |
|---|---|---|---|---|---|---|---|---|---|
| 1 | Acme Corp | acme | business | active | 50 | NULL | NULL | `{"features":{"beta_board":false,"sso":true},"legacy_theme":"dark","week_start":1}` | 2019-04-02T09:00:00Z |
| 2 | Globex | globex | team | active | 10 | NULL | NULL | `{}` | 2020-01-15T12:00:00Z |
| 3 | Solo Studio | solo | free | active | 3 | 2025-03-24T00:00:00Z | NULL | `{"features":{}}` | 2025-02-24T08:00:00Z |
| 4 | Defunct Ltd | defunct | team | cancelled | 5 | NULL | 2025-02-08T15:30:00Z | `{}` | 2021-05-05T05:05:05Z |
| 5 | Suspended Inc | suspended | team | suspended | 5 | NULL | NULL | `{}` | 2022-02-22T22:22:22Z |
| 6 | Overflow Labs | overflow | enterprise | active | NULL | NULL | NULL | `{}` | 2023-07-01T00:00:00Z |

`updated_at = created_at` for anchors unless stated. `billing_email` NULL.

**users** (all `created_at = 2019-04-02T09:00:00Z + id hours`, `sign_in_count = 0` except U1 = 41, `time_zone 'Etc/UTC'` except U1 `America/New_York`)

| id | email | name | password_digest |
|---|---|---|---|
| 1 | alice@acme.test | Alice Archer | `$2a$12$` + 53 × `a` |
| 2 | bob@acme.test | Bob Baker | same pattern with `b` |
| 3 | carol@globex.test | Carol Chen | `c` |
| 4 | Dave@Example.TEST | Dave Diaz | `d` |
| 5 | erin@solo.test | Erin Ek | NULL (SSO) |
| 6 | frank@acme.test | Frank Ford | `f` |
| 7 | gina@defunct.test | Gina Gold | `g` |
| 8 | hank@acme.test | Hank Hill | `h` |
| 9 | ivy@overflow.test | Ivy Ito | `i` |

**memberships** (`created_at 2024-01-01T00:00:00Z + id minutes`; accepted_at = created_at unless stated)

| id | account | user | role | accepted_at | deleted_at |
|---|---|---|---|---|---|
| 1 | 1 | 1 | owner | | |
| 2 | 1 | 2 | admin | | |
| 3 | 1 | 4 | member | | |
| 4 | 1 | 6 | member | | 2025-01-15T10:00:00Z |
| 5 | 1 | 8 | guest | | |
| 6 | 2 | 3 | owner | | |
| 7 | 2 | 1 | member | | |
| 8 | 3 | 5 | owner | | |
| 9 | 4 | 7 | owner | | |
| 10 | 5 | 7 | owner | | |
| 11 | 6 | 9 | owner | | |
| 12 | 2 | 2 | member | NULL | |

**projects** (`created_at 2024-02-01T00:00:00Z + id days`; counters computed by `gen.rs` after all issues exist: `issues_count` per inv04, `next_issue_number = max(number) + 1` or 1)

| id | account | key | name | lead | position | archived_at | deleted_at |
|---|---|---|---|---|---|---|---|
| 1 | 1 | OPS | Operations | 2 | 1 | | |
| 2 | 1 | WEB | Website | NULL | 2 | | |
| 3 | 1 | OLD | Legacy | 1 | 9 | | 2024-06-01T00:00:00Z |
| 4 | 1 | OLD | Old Reboot | 1 | 3 | | |
| 5 | 2 | OPS | Globex Ops | 3 | 1 | | |
| 6 | 3 | SOLO | Only Project | 5 | 1 | | |
| 7 | 2 | ARC | Archive | NULL | 2 | 2024-01-01T00:00:00Z | |
| 8 | 6 | MAX | Max numbers | 9 | 1 | | |
| 9 | 4 | DEF | Defunct work | 7 | 1 | | |

Project 8 has no issues and `next_issue_number = 2147483647` (override after the counter pass).

**issues** (`updated_at = created_at`, `lock_version 0`, `body` NULL unless stated)

| id | project | # | title | status | pri | assignee | reporter | due_on | estimate | closed_at | lock | deleted_at | created_at |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | Login fails with SSO | open | 0 | 2 | 1 | 2025-03-07 | 3.0 | | 0 | | 2025-03-01T10:00:00.000000Z |
| 2 | 1 | 2 | Upgrade database | done | 2 | 2 | 1 | | 5.0 | 2025-03-05T12:00:00Z | 2 | | 2025-02-20T09:00:00Z |
| 3 | 1 | 3 | Write runbook | in_progress | 1 | 4 | 2 | 2025-03-20 | 2.5 | | 3 | | 2025-02-21T09:00:00Z |
| 4 | 1 | 4 | Duplicate of OPS-1 | wontfix | 2 | | 2 | | | 2025-03-02T08:00:00Z | 1 | 2025-03-02T08:00:00Z | 2025-03-01T11:00:00Z |
| 5 | 5 | 1 | Login fails with SSO | open | 0 | 3 | 3 | | | | 0 | | 2025-03-01T10:00:00Z |
| 6 | 6 | 1 | Only issue | open | 2 | | 5 | | | | 0 | | 2025-02-25T08:00:00Z |
| 7 | 3 | 1 | Old thing | open | 2 | | 1 | | | | 0 | 2024-06-01T00:00:00Z | 2024-02-10T00:00:00Z |
| 8 | 1 | 5 | Get 50%_off coupon | open | 3 | | 1 | 2025-03-09 | | | 0 | | 2025-03-09T06:30:00Z |
| 9 | 1 | 6 | Get 50 percent off | open | 3 | | 1 | 2025-03-08 | | | 0 | | 2025-03-09T07:30:00Z |
| 10 | 1 | 7 | 50x off banner | blocked | 2 | | 2 | | 1.0 | | 0 | | 2025-03-10T04:30:00Z |
| 11 | 2 | 1 | Edge of day | open | 2 | 1 | 1 | | | | 0 | | 2025-03-10T03:59:59.999999Z |
| 12 | 2 | 2 | Before the day | open | 2 | 1 | 1 | | | | 0 | | 2025-03-09T04:59:59.999999Z |
| 13 | 4 | 1 | Reboot plan | open | 1 | 2 | 1 | | 0.0 | | 0 | | 2025-01-05T00:00:00Z |
| 14 | 9 | 1 | Defunct issue | open | 2 | 7 | 7 | | | | 0 | | 2023-01-01T00:00:00Z |

`account_id` of each issue is its project's account. Issues 8 to 12 bracket the America/New_York local day 2025-03-09 (which spans 2025-03-09T05:00:00Z to 2025-03-10T04:00:00Z, 23 hours).

**labels**: 1 (A1, `bug`, `#d73a4a`), 2 (A1, `feature`, `#a2eeef`), 3 (A2, `bug`, `#d73a4a`), 4 (A1, `needs-triage`, `#cccccc`), 5 (A1, `ünïcödé 🚀`, `#123456`). All `created_at 2024-03-01T00:00:00Z`.

**issue_labels**: (1,1), (1,4), (3,2), (8,2), (5,3); `created_at 2025-03-01T10:00:00Z`.

**comments** (issue 1 unless stated; account follows the issue)

| id | issue | author | body | deleted_at | created_at |
|---|---|---|---|---|---|
| 1 | 1 | 1 | Seeing this on Safari. | | 2025-03-01T10:05:00Z |
| 2 | 1 | 2 | Repro'd — it's the "SameSite" cookie. | | 2025-03-01T10:05:00Z |
| 3 | 1 | NULL | (author account removed) | | 2025-03-01T11:00:00Z |
| 4 | 1 | 1 | wrong thread | 2025-03-01T11:01:00Z | 2025-03-01T11:00:30Z |
| 5 | 3 | 2 | Draft in the wiki. | | 2025-02-22T09:00:00Z |

Comments 1 and 2 tie on `created_at` (S.ties).

**api_keys** (`token_digest` is the character shown repeated 64 times; `prefix` is its first 8 characters; `created_at 2024-01-01T00:00:00Z` unless stated)

| id | account | name | digest char | scopes | last_used_at | expires_at | revoked_at | created_at |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | CI | `1` | `read, write ,admin` | 2025-03-09T15:30:00Z | | | |
| 2 | 1 | Old | `2` | `read` | | | 2024-12-01T00:00:00Z | |
| 3 | 1 | Expiring | `3` | `read,write` | | 2025-03-10T15:30:00Z (= NOW) | | |
| 4 | 5 | Susp | `4` | `read` | | | | |
| 5 | 2 | stale | `5` | `read` | 2024-11-10T15:30:00Z | | | |
| 6 | 2 | never used | `6` | `read` | NULL | | | 2024-06-01T00:00:00Z |
| 7 | 2 | fresh | `7` | `write,read` | 2025-03-05T15:30:00Z | | | |
| 8 | 4 | dead | `8` | `read` | | | | |

**invitations** (token is the letter repeated 32 times; `created_at 2025-03-01T00:00:00Z`)

| id | account | email | role | token | invited_by | expires_at | accepted_at |
|---|---|---|---|---|---|---|---|
| 1 | 1 | newbie@acme.test | member | `a`×32 | 1 | 2025-03-17T15:30:00Z | |
| 2 | 1 | late@acme.test | member | `b`×32 | 1 | 2025-03-09T15:30:00Z | |
| 3 | 2 | racer@globex.test | member | `c`×32 | 3 | 2025-03-17T15:30:00Z | |
| 4 | 2 | dave@example.test | guest | `d`×32 | 3 | 2025-03-17T15:30:00Z | |

**audit_events** anchors

| id | account | actor_type | actor_id | action | auditable | audited_changes | created_at |
|---|---|---|---|---|---|---|---|
| 1 | 1 | User | 1 | issue.created | Issue 1 | `{"title":[null,"Login fails with SSO"]}` | 2025-03-01T10:00:00Z |
| 2 | 1 | ApiKey | 1 | issue.updated | Issue 1 | `{"priority":[2,0]}` | 2025-03-01T10:30:00Z |
| 3 | 1 | System | NULL | issue.labeled | Issue 1 | NULL | 2025-03-01T10:30:00Z |
| 4 | NULL | System | NULL | platform.maintenance | NULL | `{"window":null}` | 2025-03-02T00:00:00Z |
| 5 | 1 | User | 2 | membership.removed | Membership 4 | `{"deleted_at":[null,"2025-01-15T10:00:00.000000Z"]}` | 2025-01-15T10:00:00Z |

Event 4 carries a JSON `null` inside the object; event 3 carries SQL NULL (S.json).

### 5.2 Bulk rows (ids from 1000)

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| accounts | 20 | 200 | 2,000 | plan free/team/business/enterprise 50/30/15/5 %; 10 % soft-deleted (status cancelled); 5 % suspended; seats_limit NULL for enterprise else 3-100 |
| users | 60 | 600 | 6,000 | 30 % have mixed-case emails; 20 % SSO (NULL digest); time zones from a list of 12 IANA zones incl. `Asia/Kolkata`, `Australia/Lord_Howe` (30-min DST) |
| memberships | ~130 | ~1,300 | ~13,000 | 2-15 per bulk account (geometric), exactly 1 owner; A1 gets `5·scale` extra members (member/guest 80/20); 3 % soft-deleted; 2 % accepted_at NULL |
| projects | ~90 | ~900 | ~9,000 | 1-8 per account; 5 % soft-deleted (their issues too); 10 % archived |
| issues | 1,500 | 15,000 | 150,000 | 20 % land in A1 projects 1, 2, 4; status open/in_progress/blocked/done/wontfix 35/15/5/35/10 %; priority 0-4 weights 5/15/50/20/10; 4 % soft-deleted; created_at uniform over 2019-04-02 .. NOW; numbers contiguous per project in created_at order |
| labels | ~150 | ~1,500 | ~15,000 | 3-10 per bulk account; anchor accounts have only anchor labels |
| issue_labels | ~1,500 | ~15,000 | ~150,000 | 0-3 per bulk issue, labels of the same account (A1 bulk issues use labels 1, 2, 4, 5) |
| comments | ~3,000 | ~30,000 | ~300,000 | Poisson mean 2 per issue; 10 % author NULL; 2 % soft-deleted |
| api_keys | ~30 | ~300 | ~3,000 | 0-3 per bulk account |
| invitations | ~40 | ~400 | ~4,000 | 0-4 per bulk account; 30 % expired; 40 % accepted |
| audit_events | ~10,000 | ~100,000 | ~1,000,000 | 6 per issue + 1 per membership; actor User/ApiKey/System 80/15/5 %; 1 % platform rows with NULL account |

All invariants hold after seeding: `gen.rs` computes counters, cascaded soft deletes, closed_at and owner memberships to satisfy section 4.

### 5.3 Shapes per table

| S id | Where | What `gen.rs` adds (ids 100-999) |
|---|---|---|
| S.single | anchor A3 | always present: one project with one issue (not a shape-set member) |
| S.null_heavy | issues, users, audit_events | issues: 60 % of bulk rows with assignee, due_on, estimate, body NULL; users: locale NULL; audit: ip_address, request_id NULL |
| S.ties | issues, audit_events, comments | groups of 5-20 rows with identical `created_at` to the microsecond, inside A1 |
| S.unicode | users.name, issues.title, labels.name, comments.body | NFC and NFD forms of `José` as two titles in one project; emoji with ZWJ (`👩‍💻`); RTL (`مرحبا`); zero-width space; combining marks; a user `JOSÉ@acme.test` next to `josé@acme.test` (see section 8) |
| S.string_edge | issues.title/body | `''`, `'   '`, `'it''s'`, `'back\slash'`, `'100%'`, `'a_b'`, a 500-character title (string(500) maximum), a 1 MiB body |
| S.int_bounds | issues.priority, projects.next_issue_number, users.sign_in_count | priority 0 and 4; a project with `next_issue_number = 2147483646`; `sign_in_count = 2147483647` |
| S.decimal | issues.estimate_points | 0.0, 0.1, 9999.9 (max of (5,1)), 1234.5 |
| S.time | issues.due_on, created_at | due_on 2024-02-29, 0001-01-01, 9999-12-31; created_at at DST transitions of America/New_York and Europe/London, at `.000001` and `.999999` microseconds |
| S.json | accounts.settings, audit_events.audited_changes | nesting depth 20; empty object; key with JSON null; numbers 2^53+1 and -0; duplicate keys in the source text (stored as written on SQLite) |
| S.in_list | (inputs, step 16) | no rows; ids span the bulk range |
| S.ident | projects.key | always present (the column is named `key`) |
| S.key_kinds | issue_labels | composite PK, always present |
| S.large | issues, audit_events | scale 100 gives 1.5·10^5 issues and ~10^6 audit rows |

### 5.4 S.empty

With `S.empty` in the shape-set, `issues`, `issue_labels`, `comments` and `audit_events` are empty (anchors included); project counters are 0 and `next_issue_number` is 1 (project 8 keeps 2147483647). Steps that read an anchor issue print `{"error":"not_found"}`.

## 6. Workload steps

Notation: **In** inputs; **Does** what the step executes; **Out** the printed value; **Order**; **State** what changes (writes are compared by table dump too); **Cov** coverage tags beyond `C.pool`/`E.none`. "Live" means `deleted_at IS NULL`. "Visible project" means live and not archived. All tenant-owned reads filter on the given `account_id` in SQL, never after loading.

### Reads

**saas.01 resolve_tenant**. In: subdomains `["acme","ACME","defunct","nope","globex"]`. Does: lowercase the input, find the account by `subdomain` with `deleted_at IS NULL`. Out: array in input order; each element `{"id","name","plan","status"}` or `{"error":"not_found"}`. State: none. Cov: S.unicode-free exact match.

**saas.02 member_accounts_for_user**. In: user 1. Does: accounts reachable through live, accepted memberships of the user, account live. Out: `[{"account_id","subdomain","role"}]`. Order: total, `subdomain` ascending (binary). State: none.

**saas.03 project_list**. In: account 1. Does: visible projects with the lead preloaded (belongs-to, nullable). Out: `[{"id","key","name","issues_count","lead":{"id","name"}|null}]`. Order: total, `position`, `id`. Cov: S.ident.

**saas.04 cross_tenant_guard**. In: account 1; project ids `[5, 1, 3]`. Does: for each id, find the project by `id` **and** `account_id = 1` and live. Out: array in input order of `{"id","key"}` or `{"error":"not_found"}` (5 belongs to account 2; 3 is soft-deleted). State: none.

**saas.05 issue_index_page**. In: account 1, project 1, statuses `open, in_progress, blocked`, page 2, per page 25. Does: live issues of the project with those statuses; count and offset page. Out: `{"total","page","per_page","items":[{"number","title","status","priority","assignee_id","created_at"}]}`. Order: total, `priority` ascending, `created_at` descending, `id` descending. Cov: S.ties.

**saas.06 issue_search_like**. In: account 1; query strings `["50%_off","50% ","OFF"]`. Does: for each query, live issues of the account whose `lower(title)` contains `lower(query)` as a substring; `%`, `_` and `\` in the query are escaped and `ESCAPE '\'` is used. Out: array in input order of arrays of `number` pairs `[project_key, number]`. Order: total, issue `id`. Cov: S.string_edge. Note: ASCII-only queries, so `lower()` agrees across dialects.

**saas.07 issue_detail_preload**. In: account 1, project key `OPS`, number 1. Does: load the issue with project, reporter, assignee, labels (through `issue_labels`) and live comments each with its author (nullable). Out: `{"id","key","number","title","status","priority","lock_version","reporter":{"id","name"},"assignee":{"id","name"}|null,"labels":[{"id","name","color"}],"comments":[{"id","body","created_at","author":{"id","name"}|null}]}`. Order: labels total by `label.id`; comments total by `created_at`, `id`. Cov: preload depth 2, S.ties (comments 1 and 2).

**saas.08 my_open_issues**. In: account 1, user 2. Does: live issues assigned to the user, status not in `done, wontfix`, whose project is visible (join). Out: `[{"project_key","number","due_on"}]` (`due_on` may be null). Order: total, `due_on` ascending **NULLS LAST**, `id`. Cov: S.null_heavy.

**saas.09 status_counts**. In: account 1. Does: `GROUP BY status` count over live issues of the account. Out: object with exactly the keys `open, in_progress, blocked, done, wontfix` in that order, zero for absent groups. State: none.

**saas.10 label_usage**. In: account 1. Does: every label of the account with the count of **live** issues carrying it (left join, labels with zero included). Out: `[{"label_id","name","issues"}]`. Order: total, `issues` descending, `label_id`. Cov: S.unicode (label 5).

**saas.11 overdue_by_assignee**. In: account 1; today = `2025-03-10`. Does: live issues with `due_on < today`, status in `open, in_progress, blocked`; group by `assignee_id` (NULL is its own group); `HAVING count >= 1`. Out: `[{"assignee_id"|null,"count","oldest_due_on"}]`. Order: total, `count` descending, `assignee_id` ascending NULLS FIRST.

**saas.12 activity_feed_keyset**. In: account 1, page size 50. Does: audit events of the account, page 1 by `created_at` descending, `id` descending; cursor = last row's `(created_at, id)`; page 2 = rows with `created_at < c OR (created_at = c AND id < i)`, same order, 50 rows. Out: `{"page1":[ids],"cursor":"<timestamp>|<id>","page2":[ids]}` (cursor is `null` and `page2` is `[]` if page 1 has fewer than 50 rows). Order: total. Cov: S.ties, S.large.

**saas.13 audit_for_issue_polymorphic**. In: issue 1. Does: audit events with `auditable_type = 'Issue'` and `auditable_id = 1`; resolve each actor: `User` → user name, `ApiKey` → api key name, `System` → the literal `"system"` (polymorphic preload: one query per actor type present, not one per row). Out: `[{"id","action","actor":"<name>","audited_changes":<JSON string per A.3>|null,"created_at"}]`. Order: total, `created_at`, `id`. Cov: S.json, S.ties.

**saas.14 members_with_roles**. In: account 1. Does: live memberships with user. Out: `[{"user_id","email","role","accepted"}]` (`accepted` = `accepted_at IS NOT NULL`). Order: total, role rank (owner 0, admin 1, member 2, guest 3, expressed in SQL as `CASE`), then `user_id`.

**saas.15 seat_usage**. In: accounts 1-6. Does: per account, count live accepted memberships with role other than guest. Out: `[{"account_id","seats_used","seats_limit"|null,"over_limit"}]` where `over_limit = seats_limit IS NOT NULL AND seats_used > seats_limit`. Accounts are reported whether deleted or not. Order: total, `account_id`.

**saas.16 in_list_bounds**. In: account 1; lists: empty; `[1]`; the 70,000 ids `1000..70999`. Does: count live issues of the account with `id IN (list)`. The empty list must send valid SQL (or no SQL) and count 0; the large list exceeds the Postgres (65,535) and SQLite (32,766) bind limits and must be chunked or rejected with a typed error, never a driver error. Out: `{"empty","one","huge"}` (integers). Cov: S.in_list.

**saas.17 api_key_authenticate**. In: digests: `1`×64, `2`×64, `3`×64, `4`×64, `8`×64, `0`×64. Does: find key by `token_digest`; accept iff `revoked_at IS NULL`, (`expires_at IS NULL` or `expires_at > NOW`), and its account is live with status active. Out: array in input order; accepted → `{"account_id","key_id","scopes":[...]}` with scopes split on `,`, trimmed, empty entries dropped, sorted ascending; rejected or missing → `{"error":"forbidden"}`. State: none (this step does **not** touch `last_used_at`).

**saas.18 exists_checks**. In: accounts 1 and 3; today `2025-03-10`. Does: two existence queries per account: any live overdue open issue (`due_on < today`, status open/in_progress/blocked); any live unassigned issue with priority 0. Out: `[{"account_id","has_overdue","has_unassigned_urgent"}]`. Order: total, account id.

**saas.19 distinct_people**. In: account 1. Does: `COUNT(DISTINCT reporter_id)` and `COUNT(DISTINCT assignee_id)` (NULLs not counted) over live issues. Out: `{"reporters","assignees"}`.

**saas.20 points_closed_by_day**. In: account 1, closed in `[2025-02-24T00:00:00Z, 2025-03-10T00:00:00Z)`. Does: live issues with `closed_at` in range, grouped by the UTC date of `closed_at` (Postgres `closed_at::date`, MySQL `DATE(closed_at)`, SQLite `date(closed_at)`: **dialect-specific**), `SUM(estimate_points)` (NULL estimates ignored; a day whose estimates are all NULL prints `"0.0"`) and count. Out: `[{"day","issues","points"}]` with points at scale 1. Order: total, day. Cov: S.decimal.

**saas.21 created_on_local_day**. In: user 1 (time zone America/New_York), account 1, local date 2025-03-09. Does: compute the UTC range of that local day in the application (`[2025-03-09T05:00:00Z, 2025-03-10T04:00:00Z)`; the day has 23 hours), then select live issues of the account with `created_at` in it. Out: `{"from","to","issue_ids":[...]}`. Order: total, id. Cov: S.time (anchors 8, 9, 11 in; 10, 12 out).

**saas.22 soft_delete_visibility**. In: account 1. Does: three counts over projects of the account: live; all; deleted only. Out: `{"live","with_deleted","only_deleted"}`.

### Writes

**saas.23 create_issue**. In: account 1, project 1, user 1 (reporter), title `Fix login redirect`, priority 1. Does, in one transaction: lock the project row (`SELECT .. FOR UPDATE` on Postgres/MySQL; on SQLite the transaction is begun `IMMEDIATE`); `number = next_issue_number`; insert the issue (`status open`, `lock_version 0`, timestamps NOW); `next_issue_number + 1` and `issues_count + 1` on the project (values computed in the application and written as values, see saas.24); insert audit event (`account 1`, `User 1`, `issue.created`, subject the new issue, `audited_changes = {"priority":[null,1],"status":[null,"open"],"title":[null,"Fix login redirect"]}`, ip and request NULL, created_at NOW). Out: `{"id","number","project_issues_count","project_next_issue_number"}`. State: issues +1, projects updated, audit +1. Cov: C.txn.

**saas.24 create_issue_number_overflow**. In: account 6, project 8 (`next_issue_number = 2147483647`), user 9, title `One too many`. Does: as saas.23. The issue gets number 2147483647; the new `next_issue_number` 2147483648 does not fit `int`. Out: `{"error":"out_of_range"}`. State: unchanged (rolled back). Note: SQLite would store the value; the error must come from the client (ActiveRecord raises its range error before sending, so the Ruby side raises on all three dialects). Cov: S.int_bounds, C.txn.

**saas.25 close_issue**. In: issue 1, by user 2. Does: in a transaction, set `status = 'done'`, `closed_at = NOW`, `updated_at = NOW`, `lock_version = lock_version + 1` with optimistic check `WHERE id = 1 AND lock_version = 0`; write only changed columns; insert audit `issue.updated` with `audited_changes` holding exactly the changed user-facing columns `{"closed_at":[null,"2025-03-10T15:30:00.000000Z"],"status":["open","done"]}` (keys sorted; timestamps in A.3 format). Out: `{"status","closed_at","lock_version","updated_at"}`. State: issue 1, audit +1.

**saas.26 update_issue_noop**. In: issue 1; new title `Login fails with SSO` and status `open` (both equal to stored values). Does: compare, issue no UPDATE when nothing changed, write no audit. Out: `{"changed","lock_version","updated_at"}`, the last two read back after the call. State: none (dump identical). Cov: changeset writes only changed columns.

**saas.27 optimistic_lock_conflict**. In: issue 3 (lock_version 3). Does: load two copies A and B. A sets title `Write runbook v2` and saves (`lock_version` 3 → 4). B sets priority 0 and saves with its stale version 3. Out: `{"first":{"lock_version"}|{"error"},"second":{"lock_version"}|{"error"}}`. A correct run has the first save succeed and the second fail with `stale`. State: issue 3 title changed, priority unchanged.

**saas.28 concurrent_issue_creation**. In: account 1, project 2, 8 concurrent tasks; task k creates title `Concurrent k` (k = 0..7) by the saas.23 procedure. Out: `{"created","numbers":[...]}` with the assigned numbers sorted ascending (a correct run yields `n .. n+7`, n = project 2's `next_issue_number` before the step; numbers are printed because they come from the locked counter, not from scheduling). State: 8 issues, project 2 counters +8, 8 audit rows. Cov: C.concurrent_8, E.sqlite_busy (SQLite serialises writers; busy timeout absorbs it).

**saas.29 soft_delete_project_cascade**. In: project 2, by user 1. Does, in a transaction: set `deleted_at = NOW` and `updated_at = NOW` on the project; set `deleted_at = NOW`, `updated_at = NOW` on its live issues in one UPDATE (no per-row work); set `issues_count = 0`; insert one audit row `project.deleted` (subject Project 2, `audited_changes {"deleted_at":[null,"<NOW>"]}`). Out: `{"issues_soft_deleted":n}`. State: as described. Cov: C.txn.

**saas.30 restore_project_key_conflict**. In: project 3 (`OLD`, deleted) while project 4 (`OLD`) is live. Does: in a transaction, set `deleted_at = NULL` on project 3. The partial unique index (MySQL: generated column) rejects it. Out: `{"error":"unique_violation"}`. State: unchanged.

**saas.31 bulk_relabel**. In: account 1, project 1, label 2 (`feature`). Does: insert `(issue_id, 2, NOW)` for every live issue of project 1 with status `open` that does not already carry label 2, in one INSERT … SELECT … WHERE NOT EXISTS (or a set-based equivalent; one statement or one chunked batch, no per-row SELECT). Out: `{"inserted":n}`. State: issue_labels +n. Cov: S.key_kinds.

**saas.32 remove_member_unassign**. In: account 1, user 2, by user 1. Does, in a transaction: soft-delete membership 2 (`deleted_at = NOW`, `updated_at = NOW`); for every live issue of account 1 assigned to user 2: `assignee_id = NULL`, `updated_at = NOW`, `lock_version + 1`, in one UPDATE; set `lead_id = NULL` on account-1 projects led by user 2; insert audit `membership.removed` (subject Membership 2, actor User 1). Out: `{"unassigned":n,"projects_unled":m}`. State: as described.

**saas.33 remove_last_owner_rejected**. In: account 3, membership 8 (the only owner), by user 5. Does: in a transaction, count other live accepted owners of the account; zero → abort. Out: `{"error":"forbidden"}`. State: unchanged.

**saas.34 accept_invitation**. In: invitation tokens `["aaaa…a" (32), "dddd…d" (32)]`, processed sequentially, each in its own transaction. Does: find the invitation by token; it must be unaccepted and `expires_at > NOW`; find a user with `lower(email) = lower(invitation.email)` or create one (name = the email's local part, `password_digest NULL`, `time_zone 'Etc/UTC'`); create a live membership (role from invitation, `invited_by_id`, `accepted_at = NOW`); set `invitations.accepted_at = NOW`; insert audit `membership.created`. Out: array `[{"user_id","membership_id","created_user"}]`. State: user +1 (first), memberships +2, invitations 1 and 4 accepted, audit +2. Cov: case-insensitive find through the expression index (invitation 4 matches user 4 `Dave@Example.TEST`).

**saas.35 accept_expired_invitation**. In: token `b`×32. Does: as saas.34; expired → abort. Out: `{"error":"validation"}`. State: unchanged.

**saas.36 concurrent_accept_same_invitation**. In: token `c`×32, 2 concurrent tasks. Does: each runs saas.34, where acceptance is the conditional update `UPDATE invitations SET accepted_at = NOW, updated_at = NOW WHERE id = 3 AND accepted_at IS NULL`; if it affects 0 rows the task aborts with `validation`. Out: `{"succeeded","failed","failed_errors":[labels sorted]}`. State: one user, one membership, invitation accepted. Cov: C.concurrent_2, E.unique_race (the loser may also meet the live-membership unique index on MySQL REPEATABLE READ; the step requires the conditional update to come first so the outcome is `validation` on every dialect).

**saas.37 revoke_stale_api_keys**. In: account 2; cutoff `NOW - 90 days` = `2024-12-10T15:30:00Z`. Does, in a transaction: select ids of unrevoked keys where `last_used_at < cutoff`, or `last_used_at IS NULL AND created_at < cutoff`; one UPDATE `revoked_at = NOW, updated_at = NOW` on those ids; one multi-row INSERT of audit rows `api_key.revoked` (actor System, subject ApiKey) in id order. Out: `{"revoked":[ids ascending],"audit_rows":n}`. State: keys 5 and 6 revoked plus bulk matches.

**saas.38 hard_delete_account**. In: account 4. Does: `DELETE FROM accounts WHERE id = 4`; the database cascades to memberships, projects, issues, issue_labels, labels, comments, api_keys, invitations. `audit_events` rows stay (no FK). Out: `{"deleted":1,"audit_rows_remaining":n}` (n = audit rows with `account_id = 4` after the delete). State: cascaded deletion. Cov: FK cascade depth 3 (account → project → issue → issue_labels/comments).

**saas.39 savepoint_partial_import**. In: account 1, project 1; five rows `[{"title":"Imp 1","reporter":1},{"title":"Imp 2","reporter":2},{"title":"Imp 3","reporter":null},{"title":"Imp 4","reporter":1},{"title":"Imp 5","reporter":999999}]`. Does: one outer transaction holding the project lock; each row in its own savepoint, created by the saas.23 procedure without audit; a failing row rolls back to its savepoint and the import continues. Row 3 fails `not_null_violation` (raised by the database, no client validation), row 5 fails `fk_violation`. Numbers are taken from `next_issue_number` only for rows that succeed (the counter update is inside the savepoint). Out: `{"imported":3,"numbers":[...],"failed":[{"index":2,"error":"not_null_violation"},{"index":4,"error":"fk_violation"}]}` (index is 0-based). State: 3 issues, counters +3. Cov: C.savepoint_1.

**saas.40 nested_savepoints**. In: account 2. Does: outer transaction creates label `triage`; savepoint 1 creates label `urgent`; savepoint 2 (inside 1) creates label `TRIAGE`, which fails `unique_violation` on the expression index; roll back savepoint 2; then roll back savepoint 1 deliberately; commit. Out: `{"labels":[...]}`, the names of all labels of account 2 after commit, ascending (binary). State: one label (`triage`) added. Cov: C.savepoint_2.

**saas.41 settings_json_merge**. In: account 1. Does: read `settings`, set `features.beta_board = true`, add `features.audit_export = "csv"`, remove top-level `legacy_theme`, write back the whole document with `updated_at = NOW` (read-modify-write in the application, inside a transaction with the row locked; SQLite `IMMEDIATE`). Out: `{"settings":<JSON string per A.3>}`, read back after commit. State: account 1. Cov: S.json.

**saas.42 touch_last_sign_in**. In: user 1. Does: one UPDATE `last_sign_in_at = NOW, sign_in_count = sign_in_count + 1` (SQL expression, atomic) **without** changing `updated_at`. Out: `{"sign_in_count","last_sign_in_at","updated_at"}` read back. State: user 1.

**saas.43 concurrent_sign_in_counter**. In: user 1, 32 concurrent tasks, each running saas.42. Out: `{"sign_in_count"}` read back after all tasks finish (a lost update shows as a smaller number). State: user 1. Cov: C.concurrent_32, E.sqlite_busy.

**saas.44 estimate_rounding**. In: three independent updates: issue 1 `"2.25"`, issue 3 `"2.35"`, issue 13 `"9999.95"`, each given as a decimal string and written with `updated_at = NOW`, `lock_version + 1`. Does: values are rounded half away from zero to the column scale **before** sending (2.3, 2.4, 10000.0); 10000.0 exceeds `decimal(5,1)`. Out: array in input order of `{"issue_id","estimate_points"}` read back, or `{"issue_id","error"}`. State: issues 1 and 3. Note: SQLite enforces no precision; ActiveRecord on SQLite stores 10000.0. Loco on SQLite must either match or log an intentional divergence. Cov: S.decimal.

**saas.45 purge_old_audit_batches**. In: cutoff `NOW - 365 days` = `2024-03-10T15:30:00Z`, batch 1000. Does: loop: select up to 1000 ids of audit events with `created_at < cutoff` ordered by id; stop if none; `DELETE … WHERE id IN (those ids)` (MySQL cannot `LIMIT` inside `IN (subquery)`, so ids are fetched first on every dialect); each batch its own transaction. Out: `{"batches":b,"deleted":n}` (`b` counts non-empty batches). State: audit rows deleted. Cov: S.large, batching.

**saas.46 stream_export_issues**. In: account 1, batch 500. Does: all issues of the account including deleted, fetched in id-keyset batches (`id > last` ordered by id, limit 500). Out: `{"rows","batches","sum_number","sha256"}` where sha256 is over the concatenation of `"<id>\t<number>\t<title>\n"` for every row in id order (UTF-8, title bytes exactly as stored). Cov: S.unicode (NFC/NFD distinct), S.large, streaming.

## 7. Coverage summary

- **S:** S.empty (5.4), S.single (A3), S.null_heavy (08, 11), S.ties (05, 07, 12, 13), S.unicode (10, 46), S.string_edge (06), S.int_bounds (24, 43), S.decimal (20, 44), S.time (21, DST day of 23 hours, microsecond boundaries), S.json (13, 41), S.in_list (16), S.ident (`key`: 03, 04, 07), S.key_kinds (issue_labels: 31, 38), S.large (12, 45, 46). Not covered here: S.float, S.blob, S.deep_tree, S.wide.
- **C:** C.pool (all), C.txn (23-25, 29-41), C.savepoint_1 (39), C.savepoint_2 (40), C.concurrent_2 (36), C.concurrent_8 (28), C.concurrent_32 (43). Not covered: replica, statement timeout, cancel, pool size 1, savepoint 5 (other apps).
- **E:** E.none; E.unique_race (36); E.sqlite_busy (28, 43); domain errors `stale` (27), `out_of_range` (24, 44), `unique_violation` (30, 40), `not_null_violation`/`fk_violation` (39), `forbidden` (17, 33), `validation` (35, 36).

## 8. Dialect flags and open questions

- **`lower()` on SQLite is ASCII-only.** The unique index on `lower(email)` therefore does not unify `JOSÉ@acme.test` and `josé@acme.test` on SQLite, while Postgres (locale-dependent) and MySQL do. The S.unicode shape inserts both, which fails on Postgres/MySQL. Resolution: `gen.rs` inserts the second only on SQLite, and saas.inv14 / any case-insensitive step is compared per dialect only. Flagged as a real cross-dialect hazard.
- **MySQL `utf8mb4_0900_ai_ci` is accent- and case-insensitive**, so `labels (account_id, lower(name))` also treats `ünïcödé` and `unicode` as equal there. `gen.rs` must not generate such pairs within one account; spec divergence logged as a dialect property.
- Partial unique indexes have a MySQL generated-column variant (2.3, 2.4); the migration DSL must express both (or raw SQL).
- `issues.body` needs `MEDIUMTEXT` on MySQL for the 1 MiB shape.
- `settings` JSON default needs MySQL's expression-default syntax.
- `estimate_points` is decimal on SQLite with REAL storage: saas.20 sums are exact only up to float error; outputs are formatted to scale 1, so differences appear only past ~15 significant digits (not reachable with (5,1)).
- Open: whether Loco treats a client-side `int` range check on SQLite (saas.24) as required. PLAN §5A.4 says yes ("Integer overflow on write is a typed error on all dialects, including SQLite").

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
