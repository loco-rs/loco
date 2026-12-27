# Estate, ActiveRecord side (D1841). `ruby run.rb <db> [E01 ..]` prints one {"step","value"} line per step.
# Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

LOG = []

class Estate < ActiveRecord::Base
  validates :name, presence: true
  has_many :heirs, dependent: :restrict_with_exception
  has_many :parcels, dependent: :destroy, autosave: true
  has_one :deed, dependent: :destroy
  validates_associated :deed
  has_many :notes, dependent: :nullify
  has_many :liens, dependent: :delete_all
end
class Heir < ActiveRecord::Base
  belongs_to :estate
end
class Parcel < ActiveRecord::Base
  belongs_to :estate
  validates :label, presence: true
  validates :acres, numericality: { greater_than_or_equal_to: 1 }
  before_destroy { LOG << "parcel:#{id}:by_assoc=#{!destroyed_by_association.nil?}" }
  has_many :leases, dependent: :destroy
end
class Tenant < ActiveRecord::Base
  has_many :leases, dependent: :restrict_with_error
end
class Lease < ActiveRecord::Base
  belongs_to :parcel
  belongs_to :tenant
  before_destroy do
    LOG << "lease:#{id}:by_assoc=#{!destroyed_by_association.nil?}"
    throw :abort if locked
  end
end
class Deed < ActiveRecord::Base
  belongs_to :estate
  validates :title, presence: true
  before_destroy { LOG << "deed:#{id}:by_assoc=#{!destroyed_by_association.nil?}" }
end
class Note < ActiveRecord::Base
  belongs_to :estate, optional: true
end
class Lien < ActiveRecord::Base
  belongs_to :estate
  before_destroy { LOG << "lien:#{id}:by_assoc=#{!destroyed_by_association.nil?}" }
end

def counts
  { estates: Estate.count, parcels: Parcel.count, leases: Lease.count, tenants: Tenant.count, deeds: Deed.count,
    notes: Note.count, orphan_notes: Note.where(estate_id: nil).count, liens: Lien.count, heirs: Heir.count }
end

def take_log = LOG.dup.tap { LOG.clear }

# The outcome label of a destroy: the class of the refusal.
def attempt
  r = yield
  r == false ? "aborted" : "destroyed"
rescue ActiveRecord::DeleteRestrictionError
  "restrict_with_exception"
rescue ActiveRecord::RecordNotDestroyed
  "not_destroyed"
end

STEPS = {}

# E01 destroy a small estate: parcel, its lease, the deed (destroy), a note (nullify).
STEPS["E01"] = lambda do
  r = attempt { Estate.find(4).destroy }
  { result: r, log: take_log, counts: counts, note4: Note.find(4).estate_id }
end

# E02 restrict_with_exception: heirs refuse the destroy.
STEPS["E02"] = lambda do
  before = counts
  r = attempt { Estate.find(2).destroy }
  { result: r, unchanged: counts == before, log: take_log }
end

# E03 restrict_with_error: a tenant with leases is refused with an error on base, one without goes.
STEPS["E03"] = lambda do
  cy = Tenant.find(3)
  refused = cy.destroy
  dot = Tenant.find(4)
  gone = dot.destroy
  { refused: refused != false, messages: cy.errors.full_messages, still: Tenant.exists?(3), dot: gone != false, dot_gone: !Tenant.exists?(4) }
end

# E04 a nested before_destroy abort rolls the whole destroy back.
STEPS["E04"] = lambda do
  before = counts
  r = attempt { Estate.find(5).destroy }
  { result: r, unchanged: counts == before, log: take_log }
end

# E05 direct destroy of a locked lease aborts; delete_all skips callbacks.
STEPS["E05"] = lambda do
  l = Lease.find(6)
  r = attempt { l.destroy }
  log = take_log
  removed = Lease.where(id: 6).delete_all
  { result: r, log: log, delete_all: removed, gone: !Lease.exists?(6), log_after: take_log }
end

# E06 the big chain: two parcels, three leases, deed, two notes nullified, two liens delete_all (no callbacks).
STEPS["E06"] = lambda do
  r = attempt { Estate.find(1).destroy }
  { result: r, log: take_log, counts: counts, orphans: Note.where(estate_id: nil).order(:id).pluck(:body) }
end

# E07 destroying a parcel directly: its leases are destroyed by the association, the parcel is not.
STEPS["E07"] = lambda do
  r = attempt { Parcel.find(3).destroy }
  { result: r, log: take_log, leases: Lease.count, parcels: Parcel.where(estate_id: 2).order(:id).pluck(:label) }
end

# E08 autosave creates new children and a new has_one with the new owner.
STEPS["E08"] = lambda do
  e = Estate.new(name: "Newhall", status: "idle")
  e.parcels.build(label: "N1", acres: 4)
  e.parcels.build(label: "N2", acres: 6)
  e.build_deed(title: "New deed")
  saved = e.save
  { saved: saved, parcels: Estate.find_by(name: "Newhall").parcels.order(:label).pluck(:label, :acres),
    deed: Deed.where(estate_id: e.id).pluck(:title) }
end

# E09 autosave saves the changes of a stored child; a relation without autosave leaves them.
STEPS["E09"] = lambda do
  e = Estate.find(2)
  p1 = e.parcels.to_a.min_by(&:id)
  p1.acres = 99
  l = e.liens.to_a.min_by(&:id)
  l.amount = 1
  saved = e.save
  { saved: saved, acres: Parcel.find(p1.id).acres, amount: Lien.find(l.id).amount }
end

# E10 a child marked for destruction goes with the owner's save.
STEPS["E10"] = lambda do
  e = Estate.find(2)
  p1 = e.parcels.to_a.max_by(&:id)
  p1.mark_for_destruction
  saved = e.save
  { saved: saved, left: Parcel.where(estate_id: 2).order(:id).pluck(:label), log: take_log }
end

# E11 an invalid child blocks the save and files its errors under the relation.
STEPS["E11"] = lambda do
  e = Estate.find(2)
  e.parcels.build(label: "", acres: 0)
  before = Parcel.count
  saved = e.save
  { saved: saved, messages: e.errors.full_messages.sort, parcels: Parcel.count - before }
end

# E12 validates_associated on a has_one.
STEPS["E12"] = lambda do
  e = Estate.new(name: "Bare", status: "idle")
  e.build_deed(title: "")
  saved = e.save
  { saved: saved, messages: e.errors.full_messages.sort, created: Estate.where(name: "Bare").exists? }
end

# E13 a new belongs_to parent is saved first.
STEPS["E13"] = lambda do
  p1 = Parcel.new(label: "Z1", acres: 2, estate: Estate.new(name: "Zeta", status: "idle"))
  saved = p1.save
  { saved: saved, estate: Parcel.find_by(label: "Z1").estate.name }
end

# E14 the second child is invalid: nothing is written, not even the owner or the first child.
STEPS["E14"] = lambda do
  e = Estate.new(name: "Atomic", status: "idle")
  e.parcels.build(label: "G", acres: 1)
  e.parcels.build(label: "", acres: 1)
  saved = e.save
  { saved: saved, estate: Estate.where(name: "Atomic").exists?, parcel: Parcel.where(label: "G").exists?, messages: e.errors.full_messages.sort }
end

# E15 replacing a has_one destroys the old one first (dependent destroy, callbacks run).
STEPS["E15"] = lambda do
  e = Estate.find(2)
  e.deed = Deed.new(title: "Second deed")
  { log: take_log, deeds: Deed.where(estate_id: 2).pluck(:title) }
end

# E16 clearing a nullify has_many keeps the rows.
STEPS["E16"] = lambda do
  e = Estate.find(2)
  before = e.notes.count
  e.notes.clear
  { before: before, after: e.notes.count, orphans: Note.where(estate_id: nil).count }
end

# E17 destroy_all runs the callbacks, delete_all does not.
STEPS["E17"] = lambda do
  e = Estate.find(2)
  Lien.create!(estate_id: 2, amount: 7)
  Lien.create!(estate_id: 2, amount: 8)
  destroyed = e.liens.destroy_all.size
  log = take_log
  Lien.create!(estate_id: 2, amount: 9)
  Lien.create!(estate_id: 2, amount: 10)
  deleted = e.liens.delete_all
  { destroyed: destroyed, log: log.map { |s| s.sub(/lien:\d+/, "lien:N") }, deleted: deleted, log_after: take_log, liens: Lien.where(estate_id: 2).count }
end

# E18 closing state.
STEPS["E18"] = lambda do
  { counts: counts, estates: Estate.order(:id).pluck(:name), deeds: Deed.order(:id).pluck(:title) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  LOG.clear
  puts JSON.generate({ step: id, value: f.call })
end
