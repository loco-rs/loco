# Guild corpus app (D1841, unit XI)
Guilds, members (a mentor tree: self-referential `belongs_to` / `has_many`), skills (`has_and_belongs_to_many` over
`members_skills`), quests, assignments (join model with a defaulted `hours` column), badges (`has_one`, unique key) and crests
(`has_one … through`). Steps G01..G18: habtm reads and writers (`push`, `delete`, `replace`, `set_ids`, `concat`), `has_one`
and `has_one … through` preload / `missing` / `associated`, `has_many … through` three hops (members, assignments, quests),
through a habtm and through a self-reference, scoped associations (`veterans`, `open_quests`), `inverse_of`, `exists` / `size`,
aggregates over joined associations, `find` through an association, `has_one` replacement with `dependent: :destroy`,
through writers, rollback of habtm and through writes. Fixed seed: 3 guilds (one empty), 9 members, 6 skills (one unused),
6 quests, 13 assignments, 4 badges, 2 crests. Run: `python3 loco-orm-corpus/scripts/corpus_diff.py guild [--pg ADMIN_URL]`.
