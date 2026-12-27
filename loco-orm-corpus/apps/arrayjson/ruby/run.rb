# arrayjson, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Doc < ActiveRecord::Base; end

# `->>` on PostgreSQL, `json_extract` on SQLite; an absent key, a JSON null, a number and an object all read as NULL
# when the value is not a string (Loco's `json_text` is text-only, D945). On PostgreSQL `meta` is a `json` column and
# `jsonb_typeof(json -> text)` does not exist, so the reference script casts it (`meta::jsonb`).
def text(key)
  if DIALECT == :postgres
    "CASE WHEN jsonb_typeof(meta::jsonb -> '#{key}') = 'string' THEN meta::jsonb ->> '#{key}' END"
  else
    "CASE WHEN json_type(meta, '$.\"#{key}\"') = 'text' THEN json_extract(meta, '$.\"#{key}\"') END"
  end
end

STEPS = {}

STEPS["A01"] = lambda do
  { ids: Doc.where("#{text('kind')} = ?", "pro").order(:id).pluck(:id) }
end

STEPS["A02"] = lambda do
  { not_pro: Doc.where("#{text('kind')} <> ?", "pro").order(:id).pluck(:id) }
end

STEPS["A03"] = lambda do
  { by_rank: Doc.order(Arel.sql(text("rank")), :id).pluck(:id) }
end

STEPS["A04"] = lambda do
  { dot: Doc.where("#{text('a.b')} = ?", "dot").order(:id).pluck(:id) }
end

STEPS["A05"] = lambda do
  { null_kind: Doc.where("#{text('kind')} IS NULL").order(:id).pluck(:id) }
end

# A06: scalars out of a json (not jsonb) column: a number written 1e2 and a duplicate key.
STEPS["A06"] = lambda do
  num = DIALECT == :postgres ? "(meta::jsonb ->> 'n')::float8" : "json_extract(meta, '$.n')"
  dup = DIALECT == :postgres ? "meta::jsonb ->> 'dup'" : "json_extract(meta, '$.dup')"
  { number: Doc.where(id: 9).pick(Arel.sql(num)), dup: Doc.where(id: 10).pick(Arel.sql(dup)) }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
