# Medrecords, ActiveRecord side (KPI 17 round, D1118). `ruby run.rb <db> [M01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

ActiveRecord::Encryption.configure(
  primary_key: "primary-secret",
  deterministic_key: "deterministic-secret",
  key_derivation_salt: "medrecords-salt"
)

$history = []

class Person < ActiveRecord::Base
  self.table_name = "people"
  self.inheritance_column = "kind"
end

class Patient < Person
  encrypts :ssn, deterministic: true
  validates :name, presence: true, length: { minimum: 3, maximum: 40 }
  validates :ssn, uniqueness: true, allow_nil: true
  before_validation { self.name = name.squish if name }
  has_many :visits, foreign_key: :patient_id
  has_many :notes, as: :noteable
  has_many :diagnoses, foreign_key: :patient_id
  has_many :conditions, through: :diagnoses, source: :condition
  has_many :active_conditions, -> { where(diagnoses: { active: true }) }, through: :diagnoses, source: :condition
  has_many :chronic_conditions, -> { where(chronic: true) }, through: :diagnoses, source: :condition
end

class Physician < Person
  has_many :visits, foreign_key: :physician_id
end

class Visit < ActiveRecord::Base
  enum :status, { scheduled: "scheduled", completed: "completed", cancelled: "cancelled" }
  belongs_to :patient, class_name: "Patient", counter_cache: true
  belongs_to :physician, class_name: "Physician"
  has_many :notes, as: :noteable
  validates :fee_cents, numericality: { greater_than_or_equal_to: 0 }
  before_validation { $history << "before_validation" }
  after_validation { $history << "after_validation" }
  before_save do
    if status == "scheduled" && status_was == "completed"
      $history << "before_save:abort"
      throw :abort
    end
    $history << "before_save"
  end
  before_create { $history << "before_create" }
  after_create { $history << "after_create" }
  before_update { $history << "before_update" }
  after_update { $history << "after_update" }
  after_save { $history << "after_save" }
  after_commit { $history << "after_commit" }
end

class Note < ActiveRecord::Base
  belongs_to :noteable, polymorphic: true, counter_cache: true
end

class Condition < ActiveRecord::Base
  has_many :diagnoses
end

class Diagnosis < ActiveRecord::Base
  belongs_to :patient, class_name: "Patient"
  belongs_to :condition
end

def outcome
  yield
  "ok"
rescue ActiveRecord::RecordInvalid then { error: "validation" }
rescue ActiveRecord::StaleObjectError then { error: "stale" }
rescue ActiveRecord::RecordNotFound then { error: "not_found" }
end

def take_history
  h = $history
  $history = []
  h
end

def patient_counts(ids)
  ids.map { |i| p = Patient.find(i); [i, p.visits_count, p.notes_count] }
end

STEPS = {}

STEPS["M01"] = lambda do
  counts = [Person.count, Patient.count, Physician.count]
  classes = Person.where(id: [11, 12, 13, 14, 15]).order(:id).map { |r| [r.class.name, r.id, r.name] }
  mia = Patient.create!(name: "  Mia   Vale ")
  dune = Physician.create!(name: "Dr Dune", specialty: "ortho")
  base = Person.find(mia.id)
  doc = Person.find(dune.id)
  docs = Physician.order(:id).map { |d| [d.id, d.name] }
  as_patient = outcome { Patient.find(dune.id) }
  { counts: counts, classes: classes,
    created: [mia.name, mia.kind, base.kind, dune.name, dune.kind, doc.kind, doc.specialty],
    physicians: docs, physician_as_patient: as_patient,
    after: [Person.count, Patient.count, Physician.count] }
end

STEPS["M02"] = lambda do
  [[1, "111-22-3333"], [2, "222-33-4444"], [3, "333-44-5555"]].each { |id, s| Patient.find(id).update!(ssn: s) }
  by_ssn = ->(s) { Patient.where(ssn: s).order(:id).pluck(:id) }
  found = by_ssn.("222-33-4444")
  miss = by_ssn.("999-99-9999")
  dup = outcome { Patient.find(4).update!(ssn: "111-22-3333") }
  same = outcome { Patient.find(2).update!(ssn: "222-33-4444") }
  fresh = outcome { Patient.create!(name: "Nia Ford", ssn: "111-22-3333") }
  Patient.find(1).update!(ssn: "444-55-6666")
  { found: found, miss: miss, dup: dup, same: same, fresh: fresh,
    ssn: [Patient.find(1).ssn, Patient.find(2).ssn, Patient.find(4).ssn],
    old_lookup: by_ssn.("111-22-3333"), new_lookup: by_ssn.("444-55-6666") }
end

STEPS["M03"] = lambda do
  before = patient_counts([1, 2])
  v = Visit.create!(patient_id: 1, physician_id: 13, status: "scheduled", fee_cents: 9000)
  created = patient_counts([1, 2])
  v.update!(patient_id: 2)
  moved = patient_counts([1, 2])
  lock = v.lock_version
  v.destroy!
  destroyed = patient_counts([1, 2])
  Patient.update_counters(3, visits_count: 5)
  drifted = patient_counts([3])
  Patient.reset_counters(3, :visits)
  reset = patient_counts([3])
  { before: before, created: created, moved: moved, lock_after_move: lock,
    destroyed: destroyed, drifted: drifted, reset: reset }
end

STEPS["M04"] = lambda do
  n1 = Note.create!(noteable: Patient.find(1), body: "fresh patient note")
  n2 = Note.create!(noteable: Visit.find(1), body: "fresh visit note")
  v = Visit.find(1)
  after_add = [patient_counts([1]), [v.notes_count, v.lock_version]]
  describe = ->(n) { [n.noteable.class.name, n.noteable_id] }
  on_patients = Note.where(noteable_type: "Person").count
  on_visits = Note.where(noteable_type: "Visit").count
  of_patient_1 = Patient.find(1).notes.order(:id).pluck(:id)
  of_visit_1 = Visit.find(1).notes.count
  listed = Note.order(:id).limit(3).map { |n| [n.id, describe.(n), n.body] }
  ids = [n1.id, n2.id]
  n1.destroy!
  n2.destroy!
  v = Visit.find(1)
  { after_add: after_add, on_patients: on_patients, on_visits: on_visits, of_patient_1: of_patient_1,
    of_visit_1: of_visit_1, listed: listed, ids: ids,
    after_delete: [patient_counts([1]), [v.notes_count, v.lock_version]] }
end

STEPS["M05"] = lambda do
  codes = ->(rel) { rel.map(&:code).sort }
  per_patient = [1, 2, 3, 7].map do |id|
    p = Patient.find(id)
    { patient: id, all: codes.(p.conditions), active: codes.(p.active_conditions), chronic: codes.(p.chronic_conditions) }
  end
  loaded = Patient.where(id: [1, 2]).order(:id).includes(:active_conditions).to_a
  preloaded = loaded.map { |p| [p.id, codes.(p.active_conditions)] }
  Diagnosis.create!(patient_id: 7, condition_id: 6, active: true)
  p7 = Patient.find(7)
  now_active = codes.(p7.active_conditions)
  with_active = Patient.joins(:active_conditions).distinct.count
  { per_patient: per_patient, preloaded: preloaded, p7_active: now_active, with_active: with_active }
end

STEPS["M06"] = lambda do
  completed = Visit.where(status: "completed").count
  v = Visit.find(2)
  was = v.status
  v.update!(status: "completed")
  now = v.status
  by_status = %w[scheduled completed cancelled].map { |s| [s, Visit.where(status: s).count] }
  neg = outcome { Visit.create!(patient_id: 5, physician_id: 13, status: "scheduled", fee_cents: -5) }
  short = outcome { Patient.create!(name: "ab") }
  blank = outcome { Patient.create!(name: "   ") }
  long = outcome { Patient.create!(name: "x" * 41) }
  ok = Patient.create!(name: "Zed   Hart")
  take_history
  { completed_before: completed, was: was, now: now, by_status: by_status,
    negative_fee: neg, short: short, blank: blank, long: long, squished: ok.name }
end

STEPS["M07"] = lambda do
  take_history
  created = Visit.create!(patient_id: 5, physician_id: 14, status: "scheduled", fee_cents: 7000)
  on_create = take_history
  created.update!(fee_cents: 7100)
  on_update = take_history
  created.update!(status: "completed")
  take_history
  halted = !created.update(status: "scheduled")
  on_halt = take_history
  stored = Visit.find(created.id)
  invalid = outcome { Visit.create!(patient_id: 5, physician_id: 14, status: "scheduled", fee_cents: -1) }
  on_invalid = take_history
  { create: on_create, update: on_update, halted: [halted, on_halt],
    stored_status: stored.status, invalid: [invalid, on_invalid] }
end

STEPS["M08"] = lambda do
  a = Visit.find(5)
  b = Visit.find(5)
  r1 = outcome { a.update!(fee_cents: 111) }
  r2 = outcome { b.update!(fee_cents: 222) }
  after = Visit.find(5)
  c = Visit.find(5)
  Note.create!(noteable: Visit.find(5), body: "locks")
  bumped = Visit.find(5)
  r3 = outcome { c.update!(fee_cents: 333) }
  fresh = Visit.find(5)
  r4 = outcome { fresh.update!(fee_cents: 444) }
  take_history
  f = Visit.find(5)
  { first: r1, second: r2, after: [after.fee_cents, after.lock_version],
    after_note: [bumped.notes_count, bumped.lock_version], stale_after_note: r3,
    fresh: r4, final: [f.fee_cents, f.lock_version, f.notes_count] }
end

STEPS["M09"] = lambda do
  sizes = []
  firsts = []
  sums = []
  n_batches = 0
  Visit.find_in_batches(batch_size: 7) do |batch|
    n_batches += 1
    sizes << batch.size
    firsts << batch.first.id
    sums << batch.sum(&:fee_cents)
  end
  visited = []
  n_each = 0
  Visit.where(status: "completed").find_each(batch_size: 4) do |v|
    n_each += 1
    visited << v.id
    v.update!(fee_cents: v.fee_cents + 10)
  end
  take_history
  { batches: n_batches, sizes: sizes, firsts: firsts, sums: sums,
    each: n_each, visited: visited, total_fee: Visit.sum(:fee_cents) }
end

STEPS["M10"] = lambda do
  bad = []
  Patient.order(:id).each do |p|
    visits = Visit.where(patient_id: p.id).count
    notes = Note.where(noteable_type: "Person", noteable_id: p.id).count
    bad << ["patient", p.id, p.visits_count, visits, p.notes_count, notes] if p.visits_count != visits || p.notes_count != notes
  end
  Visit.order(:id).each do |v|
    notes = Note.where(noteable_type: "Visit", noteable_id: v.id).count
    bad << ["visit", v.id, v.notes_count, notes] if v.notes_count != notes
  end
  { mismatched: bad, totals: [Person.count, Visit.count, Note.count, Diagnosis.count] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
