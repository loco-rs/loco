# Cachekeyx, ActiveRecord side (XF, D2504). `ruby run.rb <sqlite-path|pg-url> [CK01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

unless DIALECT == :postgres
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2026, 12, 10, 12, 0, 0)
class << Time
  def now(**) = NOW.dup
end

class Shop < ActiveRecord::Base
  has_many :notes
end

class Note < ActiveRecord::Base
  belongs_to :shop
end

class VNote < ActiveRecord::Base
  self.table_name = "notes"
  self.cache_versioning = true
  self.collection_cache_versioning = true
  self.cache_timestamp_format = :number
end

class DNote < ActiveRecord::Base
  self.table_name = "notes"
  def self.model_name = ActiveModel::Name.new(self, nil, "Docs::Note")
end

def keys(m) = [m.cache_key, m.cache_version, m.cache_key_with_version]

STEPS = {}

STEPS["CK01"] = lambda do
  { alpha: keys(Note.find(1)), epsilon: keys(Note.find(5)), versioned: keys(VNote.find(1)), named: keys(DNote.find(1)) }
end

STEPS["CK02"] = lambda do
  whenx = Time.iso8601("2026-06-07T08:09:10.111213Z")
  n2 = Note.find(2)
  n2.touch(time: whenx)
  before = keys(Note.find(3))
  n3 = Note.find(3)
  n3.update!(title: "gamma2")
  v4 = VNote.find(4)
  v4.touch(time: whenx)
  blank_before = keys(Note.find(5))
  n5 = Note.find(5)
  n5.update!(title: "epsilon2")
  { touched: keys(n2), before: before, updated: keys(n3), versioned_touched: keys(v4), blank_before: blank_before, blank_updated: keys(n5) }
end

STEPS["CK03"] = lambda do
  { all: Note.all.cache_key, where: Note.where(shop_id: 1).cache_key, ordered: Note.order(:title).cache_key,
    version: Note.all.cache_version, with_version: Note.all.cache_key_with_version }
end

STEPS["CK04"] = lambda do
  { limit: Note.order(:id).limit(2).cache_key, offset: Note.order(:id).limit(2).offset(1).cache_key,
    distinct: Note.distinct.cache_key, joins: Note.joins(:shop).cache_key, select: Note.select(:id).cache_key }
end

STEPS["CK05"] = lambda do
  { edited: Note.all.cache_key(:edited_at), created: Note.all.cache_key(:created_at),
    empty: Note.where(title: "nothing").cache_key, empty_edited: Note.where(title: "nothing").cache_key(:edited_at),
    only_null_edited: Note.where(title: "epsilon").cache_key(:edited_at) }
end

STEPS["CK06"] = lambda do
  { key: VNote.all.cache_key, version: VNote.all.cache_version, with_version: VNote.all.cache_key_with_version,
    limited: VNote.order(:id).limit(2).cache_version }
end

STEPS["CK07"] = lambda do
  Note.order(:id).map { |n| [n.id, n.title, n.updated_at&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")] }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
