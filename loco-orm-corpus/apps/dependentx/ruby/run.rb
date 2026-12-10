# Dependent options, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [D01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

LOG = []
def take = LOG.dup.tap { LOG.clear }

class Profile < ActiveRecord::Base
  before_destroy { LOG << "Profile:before_destroy #{name}#{destroyed_by_association ? ' (by association)' : ''}" }
  after_destroy { LOG << "Profile:after_destroy #{name}" }
end

class Badge < ActiveRecord::Base
  before_destroy { LOG << "Badge:before_destroy #{name}#{destroyed_by_association ? ' (by association)' : ''}" }
  after_destroy { LOG << "Badge:after_destroy #{name}" }
end

class Ring < ActiveRecord::Base; end

class Step < ActiveRecord::Base
  before_destroy { LOG << "Step:before_destroy #{name}#{destroyed_by_association ? ' (by association)' : ''}" }
  after_destroy { LOG << "Step:after_destroy #{name}" }
end

class Task < ActiveRecord::Base
  has_many :steps, dependent: :destroy
  before_destroy do
    LOG << "Task:before_destroy #{name}#{destroyed_by_association ? ' (by association)' : ''}"
    throw(:abort) if name == "halt"
  end
  after_destroy { LOG << "Task:after_destroy #{name}" }
end

class Group < ActiveRecord::Base; end

class Membership < ActiveRecord::Base
  before_destroy { LOG << "Membership:before_destroy #{group_id}#{destroyed_by_association ? ' (by association)' : ''}" }
end

class Owner < ActiveRecord::Base
  before_destroy { LOG << "Owner:before_destroy_first #{name}" }
  has_one :profile, dependent: :destroy
  has_one :badge, dependent: :delete
  has_one :ring, dependent: :nullify
  has_many :tasks, dependent: :destroy
  has_many :memberships, dependent: :destroy
  has_many :groups, through: :memberships
  before_destroy { LOG << "Owner:before_destroy_last #{name}" }
  after_destroy { LOG << "Owner:after_destroy #{name}" }
end

class Post < ActiveRecord::Base
  before_destroy { LOG << "Post:before_destroy #{title}#{destroyed_by_association ? ' (by association)' : ''}" }
  after_destroy { LOG << "Post:after_destroy #{title}" }
end

class Comment < ActiveRecord::Base
  belongs_to :post, dependent: :destroy
  before_destroy { LOG << "Comment:before_destroy #{body}#{destroyed_by_association ? ' (by association)' : ''}" }
  after_destroy { LOG << "Comment:after_destroy #{body}" }
end

def owner(n) = Owner.find_by!(name: n)

def counts
  { "owners" => Owner.count, "profiles" => Profile.count, "badges" => Badge.count, "rings" => Ring.count,
    "tasks" => Task.count, "steps" => Step.count, "groups" => Group.count, "memberships" => Membership.count,
    "posts" => Post.count, "comments" => Comment.count }
end

def outcome
  yield
  nil
rescue ActiveRecord::RecordNotDestroyed
  "aborted"
end

STEPS = {}

STEPS["D01"] = lambda do
  plain = owner("plain")
  LOG.clear
  plain.destroy
  { "log" => take, "profiles" => Profile.count }
end

STEPS["D03"] = lambda do
  rich = owner("rich")
  LOG.clear
  badge_before = Badge.count
  ring_before = Ring.first&.owner_id
  rich.destroy
  { "badge_before" => badge_before, "badge_after" => Badge.count, "ring_before" => ring_before,
    "ring_after" => Ring.first&.owner_id, "log_has_badge_callbacks" => take.any? { |l| l.start_with?("Badge:") } }
end

STEPS["D04"] = lambda do
  rich = Owner.create!(name: "rich2")
  Profile.create!(owner_id: rich.id, name: "p9")
  t = Task.create!(owner_id: rich.id, name: "t9")
  Step.create!(task_id: t.id, name: "s9")
  LOG.clear
  r = outcome { rich.destroy! }
  { "result" => r, "log" => take, "counts" => counts }
end

STEPS["D02"] = lambda do
  task = Task.find_by!(name: "t1")
  task.destroy
  { "log" => take }
end

STEPS["D05"] = -> { { "counts" => counts } }

STEPS["D06"] = lambda do
  c = Comment.find_by!(body: "c1")
  LOG.clear
  c.destroy
  { "log" => take, "posts" => Post.count, "comments" => Comment.count }
end

STEPS["D07"] = lambda do
  guarded = owner("guarded")
  LOG.clear
  r = outcome { guarded.destroy! }
  { "result" => r, "log" => take, "counts" => counts }
end

STEPS["D08"] = lambda do
  LOG.clear
  n = Owner.where(name: "guarded").delete_all
  { "deleted" => n, "log" => take, "counts" => counts }
end

STEPS["D09"] = lambda do
  o = Owner.create!(name: "lonely")
  LOG.clear
  o.destroy
  { "log" => take }
end

STEPS["D10"] = lambda do
  o = Owner.create!(name: "temp")
  Profile.create!(owner_id: o.id, name: "tp")
  LOG.clear
  r = begin
    Owner.transaction do
      o.destroy
      raise "rollback"
    end
  rescue RuntimeError
    "Configuration"
  end
  { "result" => r.nil? ? nil : "configuration", "log" => take,
    "profile_back" => Profile.where(name: "tp").count, "owner_back" => Owner.where(name: "temp").count }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
