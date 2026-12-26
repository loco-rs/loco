# KPI 9 trial 11 (MG): multi-model tasks, newcomer11_01..12

Fresh guide-only Sonnet solvers (4 parallel, 3 tasks each), 12 new tasks, each spanning >=3 models
(associations + transaction + aggregate query), each with >=3 assertions.

First compile, repo unmodified: 7/12 pass with no edit (58%). Target (85%) NOT met; KPI 9 stays open.
Failing first try: 01 shop, 02 school, 04 bank, 08 forum, 11 audit.

Failure classes
- A (01, 04, 08): record moved by `change()`/`delete()` then a field re-read inside the same expression
  (`p.change().stock(p.stock - n)`, `p.delete(db)` then `p.id`). E0382. Guide had the rule but not this shape.
- B (02): `#[has_many(courses: Course, through = enrollments)]` inferred source `cours` (`ses` -> `s`). Framework bug.
- C (04): `Entry::transfer_id.eq(Some(t.id))` on a non-null `Id<_>` column. E0277.
- D (11): `#[has_many(documents: Document)]` on User while Document has `belongs_to(owner: User)`; needs `foreign_key = owner_id`. E0599.

Fixes (D758)
- B: macro `singular` follows Rails (`xes/ches/sses/shes/aliases/statuses/buses` take `es`; any other `s` just goes). Taken verbatim from origin/claude/orm-unit-cb and -cw (dup-check found it there), so the later merge is clean. 02 then passes unedited.
- A, C, D: guide basics (§460 and the model section) gain the inline-expression case with a compiled example, the `Id` vs `Option` note, and the `foreign_key` note.

After one repair per failing file (01, 04, 08, 11 edited; 02 needed none): 12/12 pass.
Guide doctests: 215 pass, 16 fail (the same base-owned unfenced blocks).

Follow-up (D759, COORD asked for API fixes): `change`/`delete` now borrow (class A), `Operand` diagnostic note (C), `<parent>_id` alias const on a lone `belongs_to` (D), SX inflector merged (B). Trial 12 follows on fresh tasks.
