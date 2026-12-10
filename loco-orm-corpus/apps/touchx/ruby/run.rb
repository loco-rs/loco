# Touch with counter caches, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [U01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers
ActiveRecord.default_timezone = :utc
travel_to NOW

LOG = []

class Site < ActiveRecord::Base; end

class Page < ActiveRecord::Base
  belongs_to :site, counter_cache: :pages_count, touch: true
  has_many :notes, dependent: :destroy
  after_touch { LOG << "page:after_touch:#{title}" }
  after_commit { LOG << "page:after_commit:#{previously_new_record? ? 'Create' : (destroyed? ? 'Delete' : 'Update')}:#{title}" }
  after_commit { Site.find(site_id).touch(:touched_at) }
end

class Note < ActiveRecord::Base
  belongs_to :page, counter_cache: :notes_count, touch: true
end

def ts(t) = t&.utc&.strftime("%Y-%m-%d %H:%M:%S")

def state
  {
    "sites" => Site.order(:id).map { |s| [s.id, s.pages_count, ts(s.updated_at), ts(s.touched_at)] },
    "pages" => Page.order(:id).map { |p| [p.id, p.notes_count, ts(p.updated_at), ts(p.edited_at), ts(p.reviewed_at)] },
    "notes" => Note.order(:id).map { |n| [n.id, n.page_id, ts(n.updated_at)] }
  }
end

def done(result)
  log = LOG.dup
  LOG.clear
  { "result" => result, "log" => log, "state" => state }
end

STEPS = {}
STEPS["U01"] = -> { done(!!Note.create(page_id: 2, body: "n2").persisted?) }
STEPS["U02"] = -> { done(!!Note.find(1).destroy) }
STEPS["U03"] = -> { done(Page.find(2).touch(:edited_at, :reviewed_at)) }
STEPS["U04"] = -> { done(Page.create(site_id: 1, title: "p3").persisted?) }
STEPS["U05"] = -> { done(Note.no_touching { Note.create(page_id: 2, body: "quiet").persisted? }) }
STEPS["U06"] = -> { done(!!Page.find(2).destroy) }
STEPS["U07"] = lambda do
  n = Note.create!(page_id: 1, body: "mv")
  LOG.clear
  done(n.update(page_id: 3))
end
STEPS["U08"] = -> { done(Note.order(:id).first.touch) }

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
