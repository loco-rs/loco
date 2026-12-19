# Jsonx2 corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Line < ActiveRecord::Base; end
class Sample < ActiveRecord::Base; end

class Writer < ActiveRecord::Base
  has_many :entries
  has_one :bio
end

class Bio < ActiveRecord::Base
  belongs_to :writer
end

class Entry < ActiveRecord::Base
  belongs_to :writer
  has_many :remarks
  def title_len = title.length
end

class Remark < ActiveRecord::Base
  belongs_to :entry
  belongs_to :writer
end

# `{keys, value}`: the key order of the JSON text and the value it parses to.
def shown(rec, **opts)
  text = rec.to_json(**opts)
  { keys: JSON.parse(text).keys, value: JSON.parse(text) }
end

STEPS = {}

STEPS["X01"] = lambda do
  { all: shown(Line.find(1)), null_note: shown(Line.find(2)),
    only: shown(Line.find(1), only: %i[note id]), except: shown(Line.find(1), except: [:qty]),
    attribute_names: Line.column_names }
end

STEPS["X02"] = lambda do
  Sample.order(:id).map { |r| shown(r) }
end

STEPS["X03"] = lambda do
  s = Sample.find(1)
  { reordered: shown(s, only: %i[flag id label]), except_key: shown(s, except: %i[id big ratio]),
    only_twice: shown(s, only: %i[label label]),
    except_all_but_one: shown(s, except: %i[id big ratio amount born_on seen_at flag]) }
end

STEPS["X04"] = lambda do
  shown(Writer.includes(entries: { remarks: :writer }).find(1),
        only: %i[id name],
        include: { entries: { except: %i[writer_id body],
                              include: { remarks: { only: %i[id rating], include: { writer: { only: [:name] } } } } } })
end

STEPS["X05"] = lambda do
  one = Writer.includes(:bio).find(1)
  two = Writer.includes(:bio).find(2)
  go = ->(w) { JSON.parse(w.to_json(only: [:id], include: { bio: { except: [:writer_id] } })) }
  { with: go.(one), without: go.(two) }
end

STEPS["X06"] = lambda do
  writer = Writer.includes(:entries).find(1)
  plain = Writer.find(2)
  { record: JSON.parse(plain.to_json(only: [:name], root: true)),
    with_include: JSON.parse(writer.to_json(only: [:name], include: { entries: { only: [:title] } }, root: true)),
    list: JSON.parse([plain].to_json(only: [:name], root: true)),
    empty_list: JSON.parse([].to_json(root: true)) }
end

STEPS["X07"] = lambda do
  shown(Writer.includes(:entries).find(1),
        only: [:name], include: { entries: { only: [:id], methods: [:title_len] } })
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
