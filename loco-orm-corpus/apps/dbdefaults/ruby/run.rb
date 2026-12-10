# dbdefaults, ActiveRecord side (D2103). `ruby run.rb <sqlite-path|postgres-url> [G01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Thing < ActiveRecord::Base
end

def na(why) = { "n_a" => why }

def view(t)
  { "label" => t.label, "rank" => t.rank, "seq" => t.seq, "born" => !t.born.nil?, "code" => t.code, "flag" => t.flag,
    "ratio" => t.ratio, "price" => t.price&.to_s("F") }
end

def external(sql) = Thing.connection.execute(sql)

STEPS = {}

# G01 new: the static defaults are there, the function and sequence defaults are not.
STEPS["G01"] = lambda do
  n = Thing.new
  { "label" => n.label, "rank" => n.rank, "flag" => n.flag, "ratio" => n.ratio, "price" => n.price&.to_s("F"),
    "seq" => n.seq, "born" => !n.born.nil?, "code" => n.code }
end

# G02 create: the function defaults come back.
STEPS["G02"] = lambda { view(Thing.create!) }

# G03 explicit values and explicit nil.
STEPS["G03"] = lambda do
  given = Thing.create!(label: "given", rank: 7, code: "zz", ratio: 2.5)
  nil_code = Thing.create!(code: nil, ratio: nil)
  { "given" => view(given), "nil" => view(nil_code) }
end

# G04 an update to nil is NULL; a reload sees the stored row.
STEPS["G04"] = lambda do
  t = Thing.create!
  t.update!(ratio: nil, code: nil)
  { "after" => view(t), "reloaded" => view(t.reload) }
end

# G05 a reload picks up an outside change.
STEPS["G05"] = lambda do
  t = Thing.create!
  held = view(t)
  external("update things set label = 'outside', rank = 9, price = 1.25 where id = #{t.id}")
  { "held" => held, "reloaded" => view(t.reload) }
end

# G06 a rolled-back transaction still consumes a sequence value (PostgreSQL).
STEPS["G06"] = lambda do
  first = Thing.create!
  Thing.transaction do
    Thing.create!
    raise ActiveRecord::Rollback
  end
  third = Thing.create!
  { "seqs" => [first.seq, third.seq], "gap" => first.seq && third.seq ? third.seq - first.seq : nil }
end

# G07 many rows at once.
STEPS["G07"] = lambda { Thing.create!([{ label: "a" }, { label: "b" }, { label: "c" }]).map { |t| view(t) } }

# G08 NOT NULL.
STEPS["G08"] = lambda do
  r = begin
    external("insert into things (label) values (NULL)")
    "ok"
  rescue ActiveRecord::NotNullViolation
    "not_null_violation"
  end
  { "null_label" => r, "counts" => Thing.where(label: "none").count > 0,
    "n_a" => na("a NOT NULL column is a String in Rust: there is no nil to assign") }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
