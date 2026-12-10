# Estate corpus app (D1841, unit XI)
Estates owning parcels (`dependent: :destroy`, `autosave`), a deed (`has_one`, `dependent: :destroy`, validated), notes
(`:nullify`), liens (`:delete_all`) and heirs (`:restrict_with_exception`); parcels own leases (`:destroy`), tenants refuse
removal while they hold leases (`:restrict_with_error`), one lease is locked (`before_destroy` aborts). Callback order is
recorded in a log (the Ruby twin appends to a global array). Steps E01..E18: destroy chains and their callback order,
`destroyed_by_association`, restriction by exception and by error, a nested abort rolling the owner's destroy back,
`delete_all` skipping callbacks, autosave of new children, of changes to stored children (only with `autosave`), of a
child marked for destruction, error messages of invalid children (`Parcels label can't be blank`) and of
`validates_associated` (`Deed is invalid`), a new `belongs_to` parent saved first, an all-or-nothing save, `has_one`
replacement, `clear` on a nullify collection, `destroy_all` against `delete_all`. Run:
`python3 loco-orm-corpus/scripts/corpus_diff.py estate [--pg ADMIN_URL]`.
