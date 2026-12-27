# Gaps of the `has_many .. through` rows

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__has_many_through_associations__test_has_many_through_with_through_scope_with_includes | `scope-includes-reference`: an association scope that includes a relation and has a condition on its table (`-> { includes(:comments).where("comments.id" => nil) }`). A query of its own reads such an include through a join; in the scope of an association it is a statement of its own, and the condition fails with an unknown column | in the scope, `left_joins(Post::comments)` with the typed condition reads the same rows | - |
