# inheritance2 — STI with namespaced class names and a disabled inheritance column (queue 128, D2304)

`sti` (XF) owns the three-level hierarchy, `sti_name`, `find_sti_class`, `becomes`/`becomes!`, abstract classes; `stiassoc` the associations over
STI and a custom column `kind`. This app adds what neither has: a namespaced subclass stored under its full class name
(`Admin::Boss`, Rails `store_full_sti_class = true`), and a table whose `type` column is a plain attribute because the model
sets `inheritance_column = nil` (Rails `self.inheritance_column = nil`; Loco: a model with no `sti(..)`).

Tables `staff` (`type`, `name`, `level`) and `notes` (`type`, `body`). Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| I01 | reading `staff` through the base: stored type and the class each row is Cov: S.enum.values |
| I02 | counts: base, `Admin::Boss` (with `Admin::Director`), `Worker` Cov: S.enum.values |
| I03 | create through `Admin::Boss`: the stored type is the full name |
| I04 | `where(type: "Admin::Boss")` is exact; the subclass query includes its own subclasses Cov: S.enum.values, S.str.like_meta |
| I05 | `becomes!` from `Worker` to `Admin::Boss`: the stored type changes Cov: S.enum.values |
| I06 | `inheritance_column = nil`: `notes.type` reads and writes as a plain column, any value |
