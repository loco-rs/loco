# Migrations corpus app (D1854, unit XE)
No models and no rows: sixteen migrations, one per step (M01..M16), each applied by Loco's `Migrator` on one side and by
an ActiveRecord migration class on the other. After each step both sides read the live schema of every table with the same
SQL (columns, types, defaults, nullability, primary keys, indexes with their definitions, foreign keys with their actions,
check constraints) and print it; step M17 round-trips the final schema through a structure dump and load into an emptied
database and reads it again. The steps cover create_table with every column type and option, change_table, rename_column /
rename_table (and the index renames that follow), add / remove index (unique, partial, expression), foreign keys with
on_delete, check constraints, change_column / change_column_default / change_column_null, and a reverted-then-reapplied
migration.
