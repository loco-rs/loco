# Aliases (D1897), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Article < ActiveRecord::Base
  alias_attribute :heading, :title
  alias_attribute :blurb, :summary
  alias_attribute :reads, :hits
  validates :title, length: { minimum: 1, maximum: 10 }
end

def row(a)
  { id: a.id, title: a.title, summary: a.summary, hits: a.hits }
end

STEPS = {}

STEPS["A01"] = lambda do
  a = Article.create!(heading: "Hello", blurb: "b", reads: 3)
  b = Article.create!(heading: "Only")
  created = row(a)
  defaults = row(b)
  a.update!(heading: "Bye", reads: a.reads + 1)
  { created: created, defaults: defaults, updated: row(a) }
end

STEPS["A02"] = lambda do
  { by_heading: Article.where(heading: "Alpha").order(:id).ids,
    in_list: Article.where(heading: %w[Beta Gamma]).order(:id).ids,
    ordered: Article.order(reads: :desc, id: :asc).limit(3).ids,
    pluck: Article.order(:id).limit(3).pluck(:heading, :reads),
    group: Article.group(:heading).order(:heading).count.map { |k, v| [k, v] },
    null_blurb: Article.where(blurb: nil).ids }
end

STEPS["A03"] = lambda do
  { sum: Article.sum(:reads), max: Article.maximum(:reads), find_by: Article.find_by(heading: "Gamma")&.id,
    exists: Article.exists?(heading: "Delta"), between: Article.where(reads: 2..6).order(:id).ids }
end

STEPS["A04"] = lambda do
  n = Article.where(heading: "Delta").update_all(blurb: "changed")
  { updated: n, row: row(Article.find(4)) }
end

STEPS["A05"] = lambda do
  { heading: Article.has_attribute?("heading"), title: Article.has_attribute?("title"), nope: Article.has_attribute?("nope") }
end

STEPS["A06"] = lambda do
  a = Article.new(heading: "")
  a.valid?
  long = Article.new(heading: "way too long a heading")
  long.valid?
  { on_title: a.errors[:title].size, full_messages: long.errors.full_messages }
end

STEPS["A07"] = lambda do
  a = Article.find(1)
  a.heading = "Bye"
  before = a.heading_changed?
  was = a.heading_was
  change = a.heading_change
  title_changed = a.title_changed?
  same = Article.find(1).tap { |x| x.heading = "Alpha" }.changed?
  a.save!
  { changed: before, was: was, change: change, title_changed: title_changed, same_value: same,
    saved: a.saved_change_to_heading, saved_flag: a.saved_changes.any?, before_last_save: a.heading_before_last_save }
end

STEPS["A08"] = lambda do
  a = Article.find(2)
  { all: a.as_json, only_alias: a.as_json(only: [Article.attribute_alias("heading")]) }  # Rails' own `only: [:heading]` is {} (alias unresolved); a typed alias const is the column, so the alias is resolved first
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
