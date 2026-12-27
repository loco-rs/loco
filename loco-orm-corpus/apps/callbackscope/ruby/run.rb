# Callbackscope, ActiveRecord side (D1925). `ruby run.rb <db> [C01 ..]` prints one {"step","value"} line per step; the value
# is {"v": result, "log": the callbacks that ran, in order}. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)

LOG = []

class Widget < ActiveRecord::Base
  self.inheritance_column = "kind"
  has_many :parts, dependent: :destroy
  def named? = name.present?
  def quiet? = qty.zero?
  def positive? = qty.positive?

  after_initialize { LOG << "init:#{new_record? ? 'new' : 'loaded'}" }
  after_find { LOG << "find" }

  before_validation { LOG << "bv" }
  before_validation(on: :create) { LOG << "bv:create" }
  before_validation(on: :update) { LOG << "bv:update" }
  before_validation(on: [:create, :update]) { LOG << "bv:both" }
  before_validation :squish_name, if: :named?

  before_save { LOG << "bs" }
  before_save :audit_loud, unless: :quiet?
  before_save(if: [:named?, :positive?]) { LOG << "bs:named+positive" }
  before_save(if: -> { qty_changed? }) { LOG << "bs:qty_changed" }
  before_save(if: :named?, unless: :quiet?) { LOG << "bs:if+unless" }
  before_create { LOG << "bc" }
  before_update { LOG << "bu" }
  after_create { LOG << "ac" }
  after_update { LOG << "au" }
  after_save { LOG << "as" }
  after_save(unless: -> { saved_change_to_qty? }) { LOG << "as:qty_same" }
  after_save(if: -> { saved_change_to_qty? }) { LOG << "as:qty:#{saved_change_to_qty.map(&:inspect).join('->')}" }
  after_save { LOG << "as:keys=#{saved_changes.keys.sort.join(',')}" }
  after_update { LOG << "au:before_qty=#{attribute_before_last_save(:qty).inspect}" }
  before_destroy { LOG << "bd"; throw :abort if status == "locked" }
  before_destroy(if: -> { qty > 100 }) { LOG << "bd:big" }
  after_destroy { LOG << "ad" }
  after_commit(on: :create) { LOG << "commit:create" }
  after_commit(on: [:update, :destroy]) { LOG << "commit:update_or_destroy" }

  def audit_loud = LOG << "bs:loud"

  def squish_name
    LOG << "squish"
    self.name = name.squish
  end
end

class Gadget < Widget
  skip_callback :save, :before, :audit_loud
  before_save { LOG << "gadget:bs" }
  after_find { LOG << "gadget:find" }
  after_save(if: -> { saved_change_to_qty? }) { LOG << "gadget:as:qty" }
end

class Part < ActiveRecord::Base
  belongs_to :widget
  after_initialize { LOG << "part.init:#{new_record? ? 'new' : 'loaded'}" }
  after_find { LOG << "part.find" }
end

def log! = LOG.dup.tap { LOG.clear }

STEPS = {}

# C01 find: after_find, then after_initialize, once.
STEPS["C01"] = lambda do
  w = Widget.find(1)
  { name: w.name }
end

# C02 where: once per row.
STEPS["C02"] = lambda do
  Widget.where("qty >= 5").order(:id).map(&:name)
end

# C03 pluck, ids, count, exists: no callbacks.
STEPS["C03"] = lambda do
  { pluck: Widget.order(:id).pluck(:name), ids: Widget.order(:id).ids, count: Widget.count, exists: Widget.exists?(2),
    sum: Widget.sum(:qty) }
end

# C04 first, last, take, find_by, find_by!, find_sole_by, second: one row each.
STEPS["C04"] = lambda do
  { first: Widget.order(:id).first.name, last: Widget.order(:id).last.name, take: Widget.order(:id).take.name,
    find_by: Widget.find_by(name: "gamma").name, by_missing: Widget.find_by(name: "nope")&.name,
    second: Widget.order(:id).second.name }
end

# C05 includes: the preloaded rows run their own after_find / after_initialize.
STEPS["C05"] = lambda do
  Widget.includes(:parts).where(id: [1, 4]).order(:id).map { |w| [w.name, w.parts.size] }
end

# C06 find_each / find_in_batches / in_batches with includes.
STEPS["C06"] = lambda do
  names = []
  Widget.where("id <= 3").includes(:parts).find_each(batch_size: 2) { |w| names << [w.name, w.parts.size] }
  { each: names, ids_only: Widget.in_batches(of: 2).map { |b| b.ids } }
end

# C07 new: after_initialize with new_record, nothing else.
STEPS["C07"] = lambda do
  w = Widget.new(name: "fresh", qty: 1)
  p = w.parts.build(label: "p")
  { name: w.name, label: p.label }
end

# C08 create: every callback that applies, in order.
STEPS["C08"] = lambda do
  w = Widget.create!(name: "  one   two  ", qty: 4, status: "open")
  { name: w.name, qty: w.qty }
end

# C09 create with qty 0 and a blank name: unless/if filters.
STEPS["C09"] = lambda do
  w = Widget.create!(name: "", qty: 0, status: "open")
  { name: w.name, qty: w.qty }
end

# C10 update: no change at all, a change of qty, a change of name only.
STEPS["C10"] = lambda do
  w = Widget.find(1)
  LOG.clear
  r1 = w.save
  l1 = log!
  w.qty = 9
  r2 = w.save
  l2 = log!
  w.name = "  alpha   beta "
  r3 = w.save
  l3 = log!
  { no_change: [r1, l1], qty: [r2, l2], name: [r3, l3], final: Widget.find(1).name }
end

# C11 valid? runs the validation callbacks of the record's own context.
STEPS["C11"] = lambda do
  fresh = Widget.new(name: "v", qty: 1)
  a = fresh.valid?
  l1 = log!
  stored = Widget.find(2)
  LOG.clear
  b = stored.valid?
  l2 = log!
  { new: [a, l1], stored: [b, l2] }
end

# C12 destroy: the abort stops everything after it, a big one runs both guards.
STEPS["C12"] = lambda do
  locked = Widget.find(4)
  LOG.clear
  r1 = locked.destroy
  l1 = log!
  big = Widget.find(3)
  LOG.clear
  r2 = big.destroy
  l2 = log!
  { locked: [r1 != false, l1], big: [r2 != false, l2], left: Widget.order(:id).pluck(:name) }
end

# C13 save(validate: false) skips the validation callbacks; update_columns and update_all skip everything.
STEPS["C13"] = lambda do
  w = Widget.find(2)
  LOG.clear
  w.qty = 3
  w.save(validate: false)
  l1 = log!
  w.update_columns(qty: 4)
  l2 = log!
  n = Widget.where(id: 2).update_all(qty: 5)
  l3 = log!
  { skip_validation: l1, update_columns: l2, update_all: [n, l3], qty: Widget.find(2).qty }
end

# C14 first_or_create / find_or_create_by / first_or_initialize.
STEPS["C14"] = lambda do
  a = Widget.where(name: "beta").first_or_create(qty: 1)
  l1 = log!
  b = Widget.where(name: "omega").first_or_create(qty: 2, status: "open")
  l2 = log!
  c = Widget.where(name: "psi").first_or_initialize(qty: 3)
  l3 = log!
  { existing: [a.persisted?, l1], created: [b.persisted?, l2], initialized: [c.persisted?, l3] }
end

# C15 reload, dup, becomes-free reads: reload runs after_find on the fresh row; dup is a new record.
STEPS["C15"] = lambda do
  w = Widget.find(1)
  LOG.clear
  w.reload
  l1 = log!
  { reload: l1 }
end

# C16 select with a partial column list still runs the find callbacks; readonly rows too.
STEPS["C16"] = lambda do
  Widget.select(:id, :name).order(:id).limit(2).map(&:name)
end

# C17 touch and increment! and update_counters.
STEPS["C17"] = lambda do
  w = Widget.find(1)
  LOG.clear
  w.increment!(:qty)
  l1 = log!
  Widget.update_counters(1, qty: 1)
  l2 = log!
  { increment: l1, counters: l2, qty: Widget.find(1).qty }
end

# C18 saved_changes in after callbacks: a create, an update of qty, an update of name only, a no-op save.
STEPS["C18"] = lambda do
  w = Widget.create!(name: "sc", qty: 2, status: "open")
  l1 = log!
  w.update!(qty: 3)
  l2 = log!
  w.update!(name: "sc2")
  l3 = log!
  w.update!(qty: 3)
  l4 = log!
  { create: l1.select { |e| e.start_with?("as:") || e.start_with?("au:") }, qty: l2.select { |e| e.start_with?("as:") || e.start_with?("au:") },
    name: l3.select { |e| e.start_with?("as:") || e.start_with?("au:") }, noop: l4.select { |e| e.start_with?("as:") || e.start_with?("au:") } }
end

# C19 a subclass takes the callbacks of its parent and skips one by name: create, update, no-op.
STEPS["C19"] = lambda do
  g = Gadget.create!(name: " gad  get ", qty: 2, status: "open")
  l1 = log!
  g.update!(qty: 3)
  l2 = log!
  g.update!(name: "gadget")
  l3 = log!
  { kind: g.kind, name: g.name, create: l1, qty: l2, name_only: l3 }
end

# C20 loading a subclass row: the parent's find callbacks, then its own; a plain Widget is unaffected.
STEPS["C20"] = lambda do
  g = Gadget.find_by!(name: "gadget")
  l1 = log!
  gs = Gadget.where(status: "open").order(:id).map(&:name)
  l2 = log!
  w = Widget.create!(name: "plain", qty: 1, status: "open")
  l3 = log!
  { find: l1, where: [gs, l2], widget_save: l3.select { |e| e.start_with?("bs") || e.start_with?("gadget") } }
end

# C21 destroying a subclass row runs the parent's destroy callbacks.
STEPS["C21"] = lambda do
  g = Gadget.find_by!(name: "gadget")
  LOG.clear
  g.destroy
  { destroy: log!, gone: !Widget.exists?(name: "gadget") }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  LOG.clear
  v = f.call
  puts JSON.generate({ step: id, value: { v: v, log: LOG.dup } })
end
