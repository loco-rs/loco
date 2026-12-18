# Corpus app: hasone (D1928)

Cov: `create_profile` on an account that has one: the old one is nullified (`dependent: :nullify`); replacing a `dependent: :destroy` has_one destroys the old one; replacing a `dependent: :delete` has_one deletes the old row; replacing a `restrict_with_error` has_one: the new one is created, the old one let go, and 6 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| H01 | `create_profile` on an account that has one: the old one is nullified (`dependent: :nullify`) |
| H02 | replacing a `dependent: :destroy` has_one destroys the old one |
| H03 | replacing a `dependent: :delete` has_one deletes the old row |
| H04 | replacing a `restrict_with_error` has_one: the new one is created, the old one let go |
| H05 | destroying the owner of a `restrict_with_error` has_one is refused with Rails' message |
| H06 | destroying an owner applies each dependent: nullify, destroy, delete |
| H07 | `has_one :through`: read through the profile, and an account that has none |
| H08 | a required belongs_to: "Account must exist" |
| H09 | autosave: a new owner saves its new child; a stored owner does not save an edited child |
| H10 | a has_one is read fresh: an external change shows |
