# dependent:, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [Z01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Person < ActiveRecord::Base
  has_many :posts, dependent: :destroy
  has_many :notes, dependent: :delete_all
  has_many :tags, dependent: :nullify
  has_many :locks, dependent: :restrict_with_exception
  has_many :guards, dependent: :restrict_with_error
  has_one :profile, dependent: :destroy
  has_one :avatar, dependent: :delete
  has_one :badge, dependent: :nullify
  has_one :seal, dependent: :restrict_with_exception
  has_one :stamp, dependent: :restrict_with_error
  has_many :memberships
  has_many :groups, through: :memberships, dependent: :delete_all
end

class Post < ActiveRecord::Base
  has_many :comments, as: :commentable, dependent: :destroy
end

class Photo < ActiveRecord::Base
  has_many :comments, as: :commentable, dependent: :delete_all
end

class Comment < ActiveRecord::Base
  belongs_to :commentable, polymorphic: true
end

%w[Note Tag Lock Guard Profile Avatar Badge Seal Stamp].each do |n|
  Object.const_set(n, Class.new(ActiveRecord::Base) { self.table_name = n.downcase.pluralize })
end

class Group < ActiveRecord::Base; end
class Membership < ActiveRecord::Base
  belongs_to :person
  belongs_to :group
end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  if (m = s.match(/\A(DELETE) FROM "(\w+)"/)) || (m = s.match(/\A(UPDATE) "(\w+)"/))
    $sql << "#{m[1]} #{m[2]}"
  end
end

def take
  out = $sql.dup
  $sql.clear
  out
end

def counts
  {
    "people" => Person.count, "posts" => Post.count, "photos" => Photo.count, "comments" => Comment.count,
    "notes" => Note.count, "tags" => Tag.count, "tags_owned" => Tag.where.not(person_id: nil).count,
    "locks" => Lock.count, "guards" => Guard.count, "profiles" => Profile.count, "avatars" => Avatar.count,
    "badges" => Badge.count, "badges_owned" => Badge.where.not(person_id: nil).count,
    "seals" => Seal.count, "stamps" => Stamp.count, "groups" => Group.count, "memberships" => Membership.count
  }
end

def person(name) = Person.create!(name: name)

# What a failed destroy says: the exception text, or the base error of a `false`.
def refusal(rec)
  ok = rec.destroy
  ok ? nil : rec.errors.full_messages.join(", ")
rescue ActiveRecord::DeleteRestrictionError => e
  e.message
end

STEPS = {}

STEPS["Z01"] = lambda do
  p = person("ann")
  %w[p1 p2].each do |n|
    post = Post.create!(name: n, person_id: p.id)
    Comment.create!(name: "c-#{n}", commentable: post)
  end
  Note.create!(name: "n", person_id: p.id)
  Tag.create!(name: "t", person_id: p.id)
  Profile.create!(name: "pr", person_id: p.id)
  Avatar.create!(name: "av", person_id: p.id)
  Badge.create!(name: "bd", person_id: p.id)
  take
  ok = !!p.destroy
  { "ok" => ok, "sql" => take, "counts" => counts }
end

{ "Z02" => ["bob", Lock, "l"], "Z04" => ["dee", Seal, "s"] }.each do |id, (who, klass, nm)|
  STEPS[id] = lambda do
    p = person(who)
    klass.create!(name: nm, person_id: p.id)
    take
    err = refusal(p)
    { "error" => err, "sql" => take, "counts" => counts }
  end
end

{ "Z03" => ["cy", Guard, "g"], "Z05" => ["eve", Stamp, "st"] }.each do |id, (who, klass, nm)|
  STEPS[id] = lambda do
    p = person(who)
    klass.create!(name: nm, person_id: p.id)
    take
    err = refusal(p)
    { "error" => err, "sql" => take, "counts" => counts }
  end
end

STEPS["Z06"] = lambda do
  p = person("fay")
  %w[g1 g2].each { |n| Membership.create!(person_id: p.id, group_id: Group.create!(name: n).id) }
  take
  ok = !!p.destroy
  { "ok" => ok, "sql" => take, "counts" => counts }
end

STEPS["Z07"] = lambda do
  post = Post.create!(name: "pp")
  photo = Photo.create!(name: "ph")
  [["a", post], ["b", post], ["c", photo], ["d", photo]].each { |n, who| Comment.create!(name: n, commentable: who) }
  other = Post.create!(name: "keep")
  Comment.create!(name: "k", commentable: other)
  take
  post.destroy
  after_post = take
  photo.destroy
  after_photo = take
  { "post" => after_post, "photo" => after_photo, "left" => Comment.order(:id).map(&:name) }
end

STEPS["Z08"] = lambda do
  p = person("gus")
  Post.create!(name: "px", person_id: p.id)
  Note.create!(name: "nx", person_id: p.id)
  Guard.create!(name: "gx", person_id: p.id)
  take
  err = refusal(p)
  { "error" => err, "sql" => take, "counts" => counts }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
