# Datetimex corpus app (D2402, unit XE)
`stamps` keeps one instant in a `datetime` (PostgreSQL `timestamp`, Rails' default `datetime_type`) and in a `timestamptz` column, at precision 6, 3 and 0,
plus a `date` and a `time`. Steps DX01..DX08: the same instant in both column types and what is stored; an instant given with an offset; truncation
at 6/3/0 on each type; `where` ranges (closed, exclusive, beginless, endless) and ordering on both; date columns (between, group, min/max);
time-of-day columns; PostgreSQL `infinity` / `-infinity` in a date, a timestamp and a timestamptz column (SQLite prints `{"n_a":"sqlite"}`); the
statements' time zone (the session is UTC on both sides). No clock: every value is written by the step.
