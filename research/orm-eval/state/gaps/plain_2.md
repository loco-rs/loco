# Gaps, rows whose port asserted less than Rails

The ports below check what Rails checks; they stop at the gap until loco-orm has the behaviour.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__belongs_to_associations__test_belongs_to_counter_after_touch | `counter-cache-in-memory`: the topic in hand keeps its old `replies_count` after a reply with it as parent is created or destroyed; Rails moves it in memory | as the other rows of this gap | - |
| associations | associations__belongs_to_associations__test_polymorphic_assignment_foreign_type_field_updating | `association-target-memory`: the foreign type of a record that holds a polymorphic parent not saved yet cannot be read before the save (`sponsor.sponsorable = Member.new; sponsor.sponsorable_type`) | read the type of the attached record on `Graph` | - |
| associations | associations__eager__test_including_association_based_on_sql_condition_and_no_database_column | `association-on-selected-column`: a `belongs_to` whose key is a selected value and no column (`select("owners.*, (..) as last_pet_id").includes(:last_pet)`) has no form | a relation over a selected column | - |
| associations | associations__join_model__test_has_many_with_piggyback | `partial-select`: the scope of a through association cannot select a column of the join table (`select("authors.*, categorizations.post_id")`), so its records do not carry it | a select on a relation scope that returns a typed shape | §4.4 |
| associations | associations__join_model__test_create_through_has_many_with_piggyback | `partial-select`: the scope of a through association cannot select a column of the join table (`select("authors.*, categorizations.post_id")`), so its records do not carry it | a select on a relation scope that returns a typed shape | §4.4 |
