# Shapes, ActiveRecord side (KPI 16 round 3, data shapes). Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "time"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Word < ActiveRecord::Base; end
class Num < ActiveRecord::Base; end
class Moment < ActiveRecord::Base; end

def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::RangeError then "value_out_of_range"
  when ActiveRecord::ValueTooLong then "value_too_long"
  when ActiveRecord::CheckViolation
    # Loco names the checks it derives from a column's type; its error carries the class.
    if e.message.include?("loco_len_") then "value_too_long"
    elsif e.message.include?("loco_range_") then "value_out_of_range"
    else "check_violation"
    end
  when ActiveRecord::NotNullViolation then "not_null_violation"
  else "#{e.class}:#{e.message}"
  end
end

# The label of the error a block raises, or nil when it does not.
def err_of
  yield
  nil
rescue StandardError => e
  label(e)
end

def bits(f) = [f].pack("G").unpack1("H*")
def f32(f) = [f].pack("e").unpack1("e")
def fmt_ts(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def word(name, alt = nil, body = nil)
  Word.create!(name: name, alt: alt, body: body).id
end

def num(tag, **cols)
  Num.create!({ tag: tag, tiny: 0 }.merge(cols)).id
end

STEPS = {}

STEPS["H01"] = lambda do
  names = ["\u{1F600}", "\u{1F468}‍\u{1F469}‍\u{1F467}", "é", "é", "שלום",
           "日本語", "Ａ", "a​b", "\u{1F1F8}\u{1F1EA}", "\u{1F3FD}"]
  ids = names.map { |n| word(n) }
  rows = Word.where(id: ids).order(:id).map { |w| [w.name, w.name.length, w.name.bytesize] }
  { rows: rows, precomposed: Word.where(name: "é").count, decomposed: Word.where(name: "é").count }
end

STEPS["H02"] = lambda do
  names = ["Apple", "apple", "APPLE", "Äpfel", "äpfel", "ÄPFEL", "İstanbul", "straße", "STRASSE"]
  ids = names.map { |n| word(n) }
  base = Word.where(id: ids)
  il = lambda do |pat|
    cond = DIALECT == :postgres ? "name ILIKE ?" : "name LIKE ?"
    base.where(cond, pat).order(:id).pluck(:name)
  end
  { ilike_apple: il.("apple"), ilike_apfel: il.("äpfel"),
    lower: base.order(:id).pluck(Arel.sql("LOWER(name)")) }
end

STEPS["H03"] = lambda do
  names = ["apple", "Apple", "APPLE", "banana", "Banana", "Äpfel", "apfel", "zebra", "Zebra", "éclair",
           "Eclair", "_x", "10", "9", "a b", "ab", "a-b", ""]
  ids = names.map { |n| word(n) }
  base = Word.where(id: ids)
  { asc: base.order(:name, :id).pluck(:name), desc: base.order(name: :desc, id: :asc).pluck(:name),
    ci: base.order(Arel.sql("LOWER(name)"), :id).pluck(:name),
    min: base.minimum(:name), max: base.maximum(:name) }
end

STEPS["H04"] = lambda do
  rows = [["n1", nil], ["n2", nil], ["e1", ""], ["e2", ""], ["b1", " "], ["x1", "x"]]
  ids = rows.map { |n, a| word(n, a) }
  base = Word.where(id: ids)
  { nulls: base.where(alt: nil).count, empty: base.where(alt: "").count,
    not_empty: base.where.not(alt: "").count, not_null: base.where.not(alt: nil).count,
    groups: base.group(:alt).order(Arel.sql("alt ASC NULLS FIRST")).pluck(:alt, Arel.sql("COUNT(*)")),
    filled: base.order(:id).pluck(Arel.sql("COALESCE(alt, '∅')")) }
end

STEPS["H05"] = lambda do
  long = "ab\u{1F600}" * 300_000
  id = word("long", nil, long)
  body = Word.find(id).body
  sql_len = Word.where(id: id).pluck(Arel.sql("LENGTH(body)"))
  too_long = begin
    Word.create!(name: "x" * 256)
    "created"
  rescue StandardError => e
    label(e)
  end
  exact = begin
    Word.create!(name: "y" * 255).name.bytesize
  rescue StandardError
    nil
  end
  { chars: body.length, bytes: body.bytesize, sql_len: sql_len, head: body[0, 6], tail: body[-6, 6],
    too_long: too_long, exact: exact }
end

# SQLite keeps a value past its column's range, where Loco refuses it as PostgreSQL does: undone, so
# that the rows after the step compare.
def undone_on_sqlite
  return yield unless DIALECT == :sqlite
  out = nil
  ActiveRecord::Base.transaction do
    out = yield
    raise ActiveRecord::Rollback
  end
  out
end

STEPS["H06"] = lambda do
  bigs = [-(2**63), -(2**63) + 1, -1, 0, 1, 2**63 - 2, 2**63 - 1]
  ids = bigs.map { |b| num("big", big: b) }
  a = Num.create!(tag: "mid", mid: -(2**31), tiny: -(2**15)).id
  b = Num.create!(tag: "mid", mid: 2**31 - 1, tiny: 2**15 - 1).id
  ids += [a, b]
  base = Num.where(id: ids)
  bigs_back = base.where(tag: "big").order(big: :desc).pluck(:big)
  around = base.where(big: (2**63 - 2)..(2**63 - 1)).count
  pair = base.where(big: [-(2**63), 2**63 - 1]).pluck(Arel.sql("SUM(big)")).first
  over = err_of { Num.where(id: ids[6]).update_all("big = big + 1") }
  under = err_of { Num.where(id: ids[0]).update_all("big = big - 1") }
  tiny_over = undone_on_sqlite { err_of { Num.where(id: b).update_all("tiny = tiny + 1") } }
  mid_over = undone_on_sqlite { err_of { Num.where(id: b).update_all("mid = mid + 1") } }
  after = base.order(:id).pluck(:big, :tiny, :mid)
  { bigs: bigs_back, max: base.where(tag: "big").maximum(:big), min: base.where(tag: "big").minimum(:big),
    around: around, pair_sum: pair&.to_i&.to_s, over: over, under: under, tiny_over: tiny_over,
    mid_over: mid_over, after: after }
end

STEPS["H07"] = lambda do
  # The largest values of 15 digits on SQLite: it rounds longer ones, and Loco refuses them.
  long = DIALECT == :sqlite ? %w[999999999.999999 -999999999.999999] : %w[999999999999.999999 -999999999999.999999]
  amts = long + %w[0.000001 0.0000005 0.0000004 -0.0000005 0.1 0.2 0.3
            1234567.891234 100 0]
  ids = amts.map { |a| num("amt", amt: BigDecimal(a)) }
  first, last = DIALECT == :sqlite ? %w[12345.1234567891 99999.9999999999] : %w[123456789012345678.1234567891 999999999999999999.9999999999]
  wides = [first, "-0.0000000001", "0.0000000005", last]
  ids += wides.map { |w| num("wide", wide: BigDecimal(w)) }
  base = Num.where(id: ids)
  amt_rows = base.where(tag: "amt").order(:id).map { |n| dec(n.amt, 6) }
  wide_rows = base.where(tag: "wide").order(:id).map { |n| dec(n.wide, 10) }
  in_range = base.where(tag: "amt").where(amt: BigDecimal("0.1")..BigDecimal("0.3")).count
  tenth = base.where(amt: [BigDecimal("0.1"), BigDecimal("0.2")]).sum(:amt)
  eq_third = base.where(amt: BigDecimal("0.3")).count
  avg = base.where(tag: "amt").where(amt: BigDecimal("0")..BigDecimal("1")).average(:amt)
  { amt: amt_rows, wide: wide_rows, in_range: in_range, tenth_sum: dec(tenth, 6), eq_third: eq_third,
    avg: dec(avg, 6), max: dec(base.maximum(:amt), 6), min: dec(base.minimum(:amt), 6) }
end

STEPS["H08"] = lambda do
  ds = [0.1 + 0.2, 1e308, -0.0, 5e-324, 1e-7, 123456789.123456789, 0.0, -1.5, 9007199254740993.0]
  ids = ds.map { |x| num("d", d: x) }
  fs = [0.1, 16777217.0, 3.4e38, 1e-45, -2.5].map { |x| f32(x) }
  ids += fs.map { |x| num("r", r: x) }
  base = Num.where(id: ids)
  dd = base.where(tag: "d").order(:id).map { |n| bits(n.d) }
  rr = base.where(tag: "r").order(:id).map { |n| bits(f32(n.r)) }
  { d: dd, r: rr, eq_sum: base.where(d: 0.1 + 0.2).count, eq_third: base.where(d: 0.3).count,
    eq_zero: base.where(d: 0.0).count }
end

STEPS["H09"] = lambda do
  stamps = %w[2026-03-08T01:59:59.999999-05:00 2026-03-08T03:00:00-04:00 2026-11-01T01:30:00-04:00
              2026-11-01T01:30:00-05:00 0001-01-01T00:00:00Z 9999-12-31T23:59:59.999999Z 1969-12-31T23:59:59Z
              1970-01-01T00:00:00Z 2038-01-19T03:14:08Z 2100-02-28T23:59:59Z 2024-02-29T12:00:00+14:00
              1900-01-01T00:00:00-12:00 2026-01-01T00:00:00.123456789Z 2026-01-01T00:00:00.9999996Z]
  ids = stamps.map { |s| Moment.create!(tag: "at", at: Time.iso8601(s)).id }
  base = Moment.where(id: ids)
  at = Moment.arel_table[:at]
  { back: base.order(:id).map { |m| fmt_ts(m.at) },
    sorted: base.order(:at, :id).map { |m| fmt_ts(m.at) },
    before_epoch: base.where(at.lt(Time.utc(1970, 1, 1))).count,
    dst_window: base.where(at.between(Time.utc(2026, 3, 8, 6)..Time.utc(2026, 11, 1, 6))).count,
    micro_hit: base.where(at.eq(Time.utc(2026, 1, 1, 0, 0, 0, 123_456))).count }
end

STEPS["H10"] = lambda do
  locals = ["2026-03-08 02:30:00", "2026-11-01 01:30:00", "0001-01-01 00:00:00", "9999-12-31 23:59:59",
            "2026-06-15 12:00:00.5"]
  days = %w[0001-01-01 9999-12-31 2024-02-29 2100-03-01 1900-02-28 2000-02-29]
  tods = %w[00:00:00.000000 23:59:59.999999 12:30:45.000000]
  ids = locals.map { |l| Moment.create!(tag: "local", local: l).id }
  ids += days.map { |d| Moment.create!(tag: "day", on_date: d).id }
  # A typed write on both sides: AR writes a time to SQLite as "2000-01-01 hh:mm:ss.ffffff", and Loco now does too
  # (xf_time_column), so the table dump compares the same text.
  ids += tods.map { |t| Moment.create!(tag: "tod", tod: t).id }
  base = Moment.where(id: ids)
  { local: base.where(tag: "local").order(:id).map { |m| m.local.strftime("%Y-%m-%d %H:%M:%S.%6N") },
    days: base.where(tag: "day").order(:on_date).map { |m| m.on_date.to_s },
    tods: base.where(tag: "tod").order(:tod).map { |m| m.tod.strftime("%H:%M:%S.%6N") },
    leap_window: base.where(on_date: Date.new(2024, 2, 28)..Date.new(2024, 3, 1)).count,
    nonleap: base.where(on_date: Date.new(2100, 3, 1)).count }
end

STEPS["H11"] = lambda do
  names = ["O'Brien", "say \"hi\"", "back\\slash", "100%", "a_b", "x; DROP TABLE words; --", "line1\r\nline2",
           " lead", "trail ", "tab\there", "%", "_", "\\", "ab"]
  ids = names.map { |n| word(n) }
  base = Word.where(id: ids)
  like = ->(pat) { base.where("name LIKE ? ESCAPE '\\'", pat).count }
  { back: base.order(:id).pluck(:name), obrien: base.where(name: "O'Brien").count,
    crlf: base.where(name: "line1\r\nline2").count, lead: base.where(name: "lead").count,
    trail: base.where(name: "trail").count,
    contains_pct: like.("%#{Word.sanitize_sql_like('%')}%"),
    contains_under: like.("%#{Word.sanitize_sql_like('_')}%"),
    starts_bs: like.("#{Word.sanitize_sql_like('\\')}%"), like_lit: like.("a\\_b") }
end

STEPS["H12"] = lambda do
  ids = [1, nil, 3, nil, -5].map { |m| m.nil? ? num("nul") : num("nul", mid: m) }
  base = Num.where(id: ids)
  sum = ->(rel) { rel.pluck(Arel.sql("SUM(mid)")).first&.to_i&.to_s }
  { total: base.count, count_star: [base.count], sum: sum.(base), max: base.maximum(:mid),
    only_null_sum: sum.(base.where(mid: nil)), plus: base.order(:id).pluck(Arel.sql("mid + 1")),
    in: base.where(mid: [1, 3]).count, in_empty: base.where(mid: []).count,
    not_in: base.where.not(mid: [1]).count,
    ordered: base.order(Arel.sql("mid DESC NULLS LAST"), :id).pluck(:mid) }
end

STEPS["H13"] = lambda do
  ids = (0..4).map { |i| num("page", mid: i) }
  base = -> { Num.where(id: ids).order(:mid) }
  pick = ->(rel) { rel.map(&:mid) }
  { zero: pick.(base.().limit(0)), past: pick.(base.().offset(10)), tail: pick.(base.().limit(10).offset(3)),
    huge: pick.(base.().limit(2**63 - 1).offset(4)), first: base.().first&.mid }
end

STEPS["H14"] = lambda do
  w = Word.create!(name: "mover", alt: "", body: "b")
  s1 = Word.find(w.id).alt
  w.update!(alt: nil)
  s2 = Word.find(w.id).alt
  w.update!(alt: "x")
  s3 = Word.find(w.id).alt
  n = Word.where(id: w.id).update_all(body: nil)
  { s1: s1, s2: s2, s3: s3, bulk: n, body: Word.find(w.id).body,
    counts: [Word.count, Num.count, Moment.count] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
