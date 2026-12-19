# Validationsx2, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [V01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base
  validates :title, length: { minimum: 3, maximum: 8 }
  validates :pages, numericality: { odd: true, greater_than: 0, less_than_or_equal_to: 500 }, allow_nil: true
  validates :copies, numericality: { even: true, other_than: 13 }, allow_nil: true
  validates :rating, numericality: { in: 1..5 }, allow_nil: true
  validates :code, format: { with: /\A[A-Z]{3}\z/ }, allow_nil: true
  validates :tag, format: { without: /\d/ }, allow_nil: true
  validates :slug, length: { is: 5 }, allow_nil: true
  validates :reason, presence: true, if: -> { status == "refund" }
  validates :note, presence: true, on: [:create, :special]
end

def errs(r)
  { ok: false, details: r.errors.map { |e| [e.attribute.to_s, e.type.is_a?(Symbol) ? e.type.to_s : "custom"] },
    full: r.errors.full_messages }
end

def outcome(r, ok) = ok ? { ok: true } : errs(r)

BASE = { title: "fine", status: "ok", note: "n" }

def try(attrs, ctx = nil)
  r = Item.new(BASE.merge(attrs))
  outcome(r, ctx ? r.valid?(ctx) : r.valid?)
end

def each_value(key, values) = values.map { |v| [v, try(key => v)] }

STEPS = {}

STEPS["V01"] = -> { each_value(:title, ["ab", "abc", "abcdefgh", "abcdefghi", ""]) }
STEPS["V02"] = -> { each_value(:slug, [nil, "abcd", "abcde", "abcdef"]) }
STEPS["V03"] = -> { each_value(:pages, [nil, 4, 5, -1, 0, 500, 501, 502]) }
STEPS["V04"] = -> { each_value(:copies, [nil, 3, 13, 14, 0, -2]) }
STEPS["V05"] = -> { each_value(:rating, [nil, 0, 1, 5, 6]) }
STEPS["V06"] = -> { each_value(:code, ["ABC", "abc", "ABCD", "AB", "A1C"]) }
STEPS["V07"] = -> { each_value(:tag, ["plain", "has1digit", "9", ""]) }

STEPS["V08"] = lambda do
  { refund_no_reason: try(status: "refund"), refund_reason: try(status: "refund", reason: "late"),
    ok_no_reason: try({}), ok_blank_reason: try(reason: "  ") }
end

STEPS["V09"] = lambda do
  stored = Item.find(1)
  stored.title = "updated"
  update = outcome(stored, stored.save)
  stored2 = Item.find(1)
  stored2.note = nil
  clear = outcome(stored2, stored2.save)
  { create_no_note: try({ note: nil }), special_no_note: try({ note: nil }, :special), special_note: try({}, :special),
    update: update, update_clear_note: clear }
end

STEPS["V10"] = lambda do
  try(title: "a", pages: 2, copies: 13, rating: 9, code: "x", tag: "1", slug: "toolong", status: "refund", note: nil)
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
