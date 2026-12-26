# scopingx, ActiveRecord side (D2106). `ruby run.rb <sqlite-path|postgres-url> [W01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Account < ActiveRecord::Base
  default_scope(all_queries: true) { where(tenant_id: 1) }
end

class Owner < ActiveRecord::Base
  has_many :tickets
end

class Ticket < ActiveRecord::Base
  belongs_to :owner
  default_scope { where(open: true) }
  scope :everything, -> { unscope(where: :open) }
  scope :closed, -> { unscope(where: :open).where(open: false) }
end

def na(why) = { "n_a" => why }
def titles(rel) = rel.order(:id).pluck(:title)
def outcome
  yield
  "ok"
rescue ActiveRecord::RecordNotFound
  "not_found"
end
def name_of(id) = Account.unscoped.find(id).name

STEPS = {}

# W01 all_queries: a record's own UPDATE carries the default scope.
STEPS["W01"] = lambda do
  b1 = Account.unscoped.find(3)
  outside = b1.update(name: "b1x")
  a1 = Account.find(1)
  inside = a1.update(name: "a1x")
  raise "claim: an update outside the scope succeeds and writes nothing" unless outside == true && name_of(3) == "b1"
  { outside: na("update returns the stored record in Rust: a row the scope hides is NotFound; Rails answers true and writes nothing"),
    outside_name: name_of(3), inside: inside ? "ok" : "failed", inside_name: name_of(1) }
end

# W02 reload.
STEPS["W02"] = lambda do
  b1 = Account.unscoped.find(3)
  a1 = Account.find(1)
  { outside: outcome { b1.reload }, inside: outcome { a1.reload }, find: outcome { Account.find(3) }, unscoped: outcome { Account.unscoped.find(3) } }
end

# W03 destroy and delete outside the scope.
STEPS["W03"] = lambda do
  b1 = Account.unscoped.find(3)
  destroyed = b1.destroy
  deleted = Account.unscoped.find(3).delete
  raise "claim: destroy and delete outside the scope succeed and remove nothing" unless destroyed && deleted.is_a?(Account) && Account.unscoped.where(tenant_id: 2).count == 1
  { outside: na("delete is NotFound for a row the scope hides; Rails answers the record and removes nothing"),
    still_there: Account.unscoped.where(tenant_id: 2).count }
end

# W04 relation writes.
STEPS["W04"] = lambda do
  scoped = Account.update_all("balance = balance + 1")
  all = Account.unscoped.update_all("balance = balance + 1000")
  { scoped: scoped, unscoped: all, balances: Account.unscoped.order(:id).pluck(:balance) }
end

# W05 a default scope's where sets the attribute of a new record.
STEPS["W05"] = lambda do
  new = Ticket.new
  created = Ticket.create!(owner_id: 1, title: "w05")
  closed = Ticket.new(open: false)
  { new: new.open, created: created.open, explicit: closed.open, unscoped: Ticket.unscoped.new.open,
    created_visible: Ticket.where(title: "w05").count, closed_created: Ticket.unscoped.create!(owner_id: 1, title: "w05b", open: false).open,
    closed_visible: Ticket.where(title: "w05b").count }
end

# W06 scoping { create }.
STEPS["W06"] = lambda do
  made = Ticket.where(title: "scoped").scoping { Ticket.create!(owner_id: 2) }
  nested = Ticket.where(title: "outer").scoping { Ticket.where(owner_id: 1).scoping { Ticket.create! } }
  unscoped_new = Ticket.where(title: "outer").scoping { Ticket.unscoped { Ticket.new.title } }
  { made: [made.title, made.open], nested: [nested.title, nested.owner_id, nested.open], unscoped_new: unscoped_new }
end

# W07 an association over a default scope.
STEPS["W07"] = lambda do
  ann = Owner.find(1)
  { default: titles(ann.tickets), unscope: titles(ann.tickets.unscope(where: :open)), everything: titles(ann.tickets.everything),
    closed: titles(ann.tickets.closed), unscoped_is_all: Ticket.unscoped.where(owner_id: 1).count,
    through_scope: titles(Ticket.where(owner_id: 2)), count: ann.tickets.count, unscope_count: ann.tickets.unscope(where: :open).count }
end

# W08 unscope inside a scope, and the order of chaining.
STEPS["W08"] = lambda do
  { everything: titles(Ticket.everything), closed: titles(Ticket.closed), closed_titled: titles(Ticket.closed.where(title: "t2")),
    titled_closed: titles(Ticket.where(title: "t2").closed), titled_everything: titles(Ticket.where(title: "t2").everything),
    rewhere: titles(Ticket.rewhere(open: false)) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
