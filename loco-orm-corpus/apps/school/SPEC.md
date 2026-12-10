# Corpus app: school (LMS) — ORM-neutral specification

KPI 16 maturity round. Shared rules: [`../CONVENTIONS.md`](../CONVENTIONS.md). `NOW` as in CONVENTIONS.

## Domain
Courses with credits and a seat capacity; prerequisites are a self-join over courses (a course requires another at a minimum grade); students enrol per term; a full course waitlists; grades are decimals 0.00-4.00 on completed enrolments.

**Stresses:** enrolment gated by a prerequisite check, capacity/waitlist under a locked course row, a 12-racer last-seat race, drop with waitlist promotion, transitive prerequisites by recursive CTE, aliased self-joins (prerequisite listing, courses sharing a prerequisite), weighted grade sums, group/having, closed error labels (unique, FK, CHECK), left-join/anti-join with zero counts, insert_many ignoring conflicts, cascade vs FK delete, window row_number top-2, limit/offset paging, bulk update_all with a CHECK failure.

## Steps
L01 gated enrolment; L02 12-racer last seat; L03 drop + promote; L04 transitive prerequisites; L05 prerequisite listing (aliased join); L06 courses sharing a prerequisite; L07 weighted grade points; L08 honours group/having; L09 eight error labels; L10 anti-join and zero counts; L11 insert_many on-conflict-ignore; L12 delete cascade vs FK; L13 top-2 per course; L14 paging; L15 bulk grade update and CHECK rollback.

Racing steps purge what they write. Expected values come from the recorded ActiveRecord run.
