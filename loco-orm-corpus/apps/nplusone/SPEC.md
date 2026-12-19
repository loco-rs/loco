# Corpus app: nplusone

Cov: a strict query: lazy reads fail, the preloaded one reads; one record marked strict (`strict_loading!`); `has_many :x, strict_loading: true` guards the association: a lazy read fails, a preload reads,; `strict_loading_by_default` on a model, and 4 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| S01 | a strict query: lazy reads fail, the preloaded one reads |
| S02 | one record marked strict (`strict_loading!`) |
| S03 | `has_many :x, strict_loading: true` guards the association: a lazy read fails, a preload reads, |
| S04 | `strict_loading_by_default` on a model |
| S05 | the violation propagates to nested preloads of a strict query Cov: S.tree.eager_depth |
| S06 | `action_on_strict_loading_violation = :log`: the lazy read runs and is reported |
| S07 | `Preloader`: rows already in hand get the association loaded; the one preloaded reads, the rest stay strict Cov: S.rel.fanout |
| S08 | `strict_loading!(mode: :n_plus_one_only)` on a record: it may lazy-load anything, and the rows a |
