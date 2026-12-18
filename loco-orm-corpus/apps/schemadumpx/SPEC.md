# schemadumpx (D2616)

The schema dump on both databases against Rails' `schema.rb`. One migration builds `sink` (one column of every portable type
with its options), `sink_parts` (a foreign key with `on_delete`) and indexes, a check constraint and a comment; the Loco side
dumps with `Db::dump_schema(..).render()` and the Ruby side with `ActiveRecord::SchemaDumper.dump`. Each text is reduced to
the same structure, one entry per column, index, foreign key and check (type, name, limit, precision, scale, null, default, comment),
so the two syntaxes can be compared. Rails wins.

| Step | Does |
|---|---|
| D01 | the columns of `sink` |
| D02 | the indexes of `sink` |
| D03 | the foreign keys and check constraints Cov: E.violation.fk, E.violation.check |
