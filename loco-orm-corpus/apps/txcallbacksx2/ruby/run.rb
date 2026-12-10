# txcallbacksx2, ActiveRecord side (D2105). Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
# The ActiveRecord default (false: reverse order); a Rails app gets true from load_defaults 7.1 (see SPEC.md).
ActiveRecord.run_after_transaction_callbacks_in_order_defined = false

LOG = []

class Note < ActiveRecord::Base
  after_commit(on: [:create, :update]) { LOG << "cu #{title}" }
  after_save_commit { LOG << "save_commit #{title}" }
  after_create_commit { LOG << "create_commit #{title}" }
  after_update_commit { LOG << "update_commit #{title}" }
  after_destroy_commit { LOG << "destroy_commit #{title}" }
  after_rollback(on: :create) { LOG << "rb_create #{title}" }
  after_rollback(on: :update) { LOG << "rb_update #{title}" }
  after_rollback(on: :destroy) { LOG << "rb_destroy #{title}" }
  after_rollback { LOG << "rb #{title}" }
end

def take_log = LOG.dup.tap { LOG.clear }
def titles = Note.order(:id).pluck(:title)
def make(title) = Note.create!(title: title)

STEPS = {}

STEPS["Z01"] = lambda do
  take_log
  n = make("a")
  created = take_log
  n.update!(title: "a2")
  updated = take_log
  n.destroy
  { create: created, update: updated, destroy: take_log }
end

STEPS["Z02"] = lambda do
  take_log
  Note.transaction do
    n = make("b")
    n.update!(title: "b2")
  end
  created_updated = take_log
  existing = Note.find(1)
  Note.transaction do
    existing.update!(title: "seed one b")
    existing.destroy
  end
  { created_then_updated: created_updated, updated_then_destroyed: take_log }
end

STEPS["Z03"] = lambda do
  take_log
  created = Note.transaction do
    make("c")
    raise ActiveRecord::Rollback
  end
  create = take_log
  existing = Note.find(2)
  updated = Note.transaction do
    existing.update!(title: "seed two b")
    raise ActiveRecord::Rollback
  end
  update = take_log
  existing = Note.find(2)
  destroyed = Note.transaction do
    existing.destroy
    raise ActiveRecord::Rollback
  end
  { create: create, update: update, destroy: take_log, returned: [created, updated, destroyed], titles: titles }
end

STEPS["Z04"] = lambda do
  take_log
  out = Note.transaction do
    make("outer")
    Note.transaction(requires_new: true) { make("inner") }
    raise ActiveRecord::Rollback
  end
  { returned: out, events: take_log, titles: titles }
end

STEPS["Z05"] = lambda do
  take_log
  out = Note.transaction do
    make("l1")
    Note.transaction(requires_new: true) do
      make("l2")
      inner = Note.transaction(requires_new: true) do
        make("l3")
        raise ActiveRecord::Rollback
      end
      make("l4")
      inner
    end
    "done"
  end
  { returned: out, events: take_log, titles: titles }
end

STEPS["Z06"] = lambda do
  take_log
  plain = Note.transaction { make("r1"); 42 }
  nested = Note.transaction do
    inner = Note.transaction(requires_new: true) { "inner #{make('r2').title}" }
    "outer #{inner}"
  end
  rolled = Note.transaction do
    make("r3")
    raise ActiveRecord::Rollback
  end
  failing = begin
    Note.transaction do
      make("r4")
      raise "failure"
    end
    false
  rescue RuntimeError
    true
  end
  { plain: plain, nested: nested, rolled: rolled, failing: failing, titles: titles, events: take_log.size }
end

STEPS["Z07"] = lambda do
  take_log
  Note.transaction do
    a = make("d1")
    b = make("d2")
    b.update!(title: "d2b")
    a.destroy
    raise ActiveRecord::Rollback
  end
  { events: take_log, titles: titles }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
