# Txcallbacks corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)

LOG = []

class Note < ActiveRecord::Base
  after_save { LOG << "save #{title}" }
  after_create_commit { LOG << "commit create #{title}" }
  after_update_commit { LOG << "commit update #{title}" }
  after_destroy_commit { LOG << "commit destroy #{title}" }
  after_commit do
    if title == "boom"
      LOG << "raise boom"
      raise "boom"
    end
  end
  after_rollback { LOG << "rollback #{title}" }
end

def take_log = LOG.dup.tap { LOG.clear }
def titles = Note.order(:id).pluck(:title)
def make(title) = Note.create!(title: title)

STEPS = {}

STEPS["T01"] = lambda do
  take_log
  n = make("a")
  created = take_log
  n.update!(title: "a2")
  updated = take_log
  n.destroy
  destroyed = take_log
  { create: created, update: updated, destroy: destroyed, titles: titles }
end

STEPS["T02"] = lambda do
  take_log
  during = Note.transaction do
    make("x")
    make("y")
    take_log
  end
  { inside: during, after_commit: take_log }
end

STEPS["T03"] = lambda do
  take_log
  failed = Note.transaction do
    make("outer1")
    inner = false
    Note.transaction(requires_new: true) do
      make("inner")
      raise ActiveRecord::Rollback
    end
    inner = true
    make("outer2")
    inner
  end
  { inner_failed: failed, events: take_log, titles: titles }
end

STEPS["T04"] = lambda do
  take_log
  Note.transaction do
    make("outer")
    Note.transaction do
      make("joined")
      raise ActiveRecord::Rollback
    end
  end
  { events: take_log, titles: titles }
end

STEPS["T05"] = lambda do
  take_log
  Note.transaction do
    n = make("twice")
    n.update!(title: "twice2")
  end
  created_then_updated = take_log
  existing = Note.find(1)
  Note.transaction do
    existing.update!(title: "seed one b")
    existing.update!(title: "seed one c")
  end
  updated_twice = take_log
  Note.transaction do
    n = make("gone")
    n.destroy
  end
  { created_then_updated: created_then_updated, updated_twice: updated_twice,
    created_then_destroyed: take_log }
end

STEPS["T06"] = lambda do
  take_log
  before = Note.count
  error = begin
    Note.transaction { make("boom") }
    false
  rescue RuntimeError
    true
  end
  { error: error, events: take_log, stored: Note.count - before }
end

STEPS["T07"] = lambda do
  take_log
  before = Note.count
  Note.transaction do
    make("doomed")
    raise ActiveRecord::Rollback
  end
  { error: true, events: take_log, stored: Note.count - before }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
