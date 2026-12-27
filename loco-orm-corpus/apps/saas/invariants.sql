-- saas invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10. Portable unless @dialects says otherwise.

-- @id saas.inv01
-- @dialects all
-- @desc issue.account_id equals its project's account_id
SELECT i.id
FROM issues i
JOIN projects p ON p.id = i.project_id
WHERE i.account_id <> p.account_id;

-- @id saas.inv02
-- @dialects all
-- @desc comment.account_id equals its issue's account_id
SELECT c.id
FROM comments c
JOIN issues i ON i.id = c.issue_id
WHERE c.account_id <> i.account_id;

-- @id saas.inv03
-- @dialects all
-- @desc issue_labels links an issue and a label of the same account
SELECT il.issue_id, il.label_id
FROM issue_labels il
JOIN issues i ON i.id = il.issue_id
JOIN labels l ON l.id = il.label_id
WHERE i.account_id <> l.account_id;

-- @id saas.inv04
-- @dialects all
-- @desc projects.issues_count equals the number of live issues
SELECT p.id
FROM projects p
WHERE p.issues_count <> (
  SELECT COUNT(*) FROM issues i
  WHERE i.project_id = p.id AND i.deleted_at IS NULL
);

-- @id saas.inv05
-- @dialects all
-- @desc next_issue_number exceeds every issue number of the project, deleted included
SELECT p.id
FROM projects p
WHERE p.next_issue_number <= (
  SELECT COALESCE(MAX(i.number), 0) FROM issues i WHERE i.project_id = p.id
);

-- @id saas.inv06
-- @dialects all
-- @desc closed_at is set exactly for done and wontfix issues
SELECT i.id
FROM issues i
WHERE (i.closed_at IS NULL AND i.status IN ('done', 'wontfix'))
   OR (i.closed_at IS NOT NULL AND i.status NOT IN ('done', 'wontfix'));

-- @id saas.inv07
-- @dialects all
-- @desc every live active/suspended account has a live accepted owner
SELECT a.id
FROM accounts a
WHERE a.deleted_at IS NULL
  AND a.status IN (0, 1)
  AND NOT EXISTS (
    SELECT 1 FROM memberships m
    WHERE m.account_id = a.id
      AND m.role = 'owner'
      AND m.deleted_at IS NULL
      AND m.accepted_at IS NOT NULL
  );

-- @id saas.inv08
-- @dialects all
-- @desc at most one live membership per (account, user)
SELECT m.account_id, m.user_id
FROM memberships m
WHERE m.deleted_at IS NULL
GROUP BY m.account_id, m.user_id
HAVING COUNT(*) > 1;

-- @id saas.inv09
-- @dialects all
-- @desc issues of a soft-deleted project are soft-deleted
SELECT i.id
FROM issues i
JOIN projects p ON p.id = i.project_id
WHERE p.deleted_at IS NOT NULL
  AND i.deleted_at IS NULL;

-- @id saas.inv10
-- @dialects all
-- @desc a live issue's assignee has a live membership in the issue's account
SELECT i.id
FROM issues i
WHERE i.deleted_at IS NULL
  AND i.assignee_id IS NOT NULL
  AND NOT EXISTS (
    SELECT 1 FROM memberships m
    WHERE m.account_id = i.account_id
      AND m.user_id = i.assignee_id
      AND m.deleted_at IS NULL
  );

-- @id saas.inv11
-- @dialects all
-- @desc audit account_id is NULL exactly for platform.* actions
SELECT e.id
FROM audit_events e
WHERE (e.account_id IS NULL AND e.action NOT LIKE 'platform.%')
   OR (e.account_id IS NOT NULL AND e.action LIKE 'platform.%');

-- @id saas.inv12
-- @dialects all
-- @desc audit actor_id is NULL exactly for System actors
SELECT e.id
FROM audit_events e
WHERE (e.actor_id IS NULL AND e.actor_type <> 'System')
   OR (e.actor_id IS NOT NULL AND e.actor_type = 'System');

-- @id saas.inv13
-- @dialects all
-- @desc lock_version and sign_in_count are non-negative
SELECT 'issue' AS kind, i.id FROM issues i WHERE i.lock_version < 0
UNION ALL
SELECT 'user' AS kind, u.id FROM users u WHERE u.sign_in_count < 0;

-- @id saas.inv14
-- @dialects all
-- @desc label names are unique per account case-insensitively
-- Note: lower() is ASCII-only on SQLite and collation-dependent elsewhere;
-- the result is compared per dialect only (SPEC.md section 8).
SELECT l.account_id, LOWER(l.name) AS lname
FROM labels l
GROUP BY l.account_id, LOWER(l.name)
HAVING COUNT(*) > 1;
