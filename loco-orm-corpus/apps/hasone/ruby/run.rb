# hasone (D1928), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Account < ActiveRecord::Base
  has_one :profile, dependent: :nullify
  has_one :badge, dependent: :destroy
  has_one :note, dependent: :delete
  has_one :guard, dependent: :restrict_with_error
  has_one :avatar, through: :profile
end
class Profile < ActiveRecord::Base
  belongs_to :account, optional: true
  has_one :avatar
end
class Badge < ActiveRecord::Base
  belongs_to :account, optional: false
end
class Note < ActiveRecord::Base
  belongs_to :account, optional: true
end
class Guard < ActiveRecord::Base
  belongs_to :account, optional: true
end
class Avatar < ActiveRecord::Base
  belongs_to :profile
end

def profiles = Profile.order(:id).map { |p| [p.id, p.account_id, p.bio] }

STEPS = {}

STEPS["H01"] = lambda do
  a = Account.find(1)
  new = a.create_profile!(bio: "two")
  { new: new.bio, profiles: profiles }
end

STEPS["H02"] = lambda do
  Account.find(1).create_badge!(label: "y")
  Badge.order(:id).map { |b| [b.id, b.account_id, b.label] }
end

STEPS["H03"] = lambda do
  Account.find(1).create_note!(text: "y")
  Note.order(:id).map { |n| [n.id, n.account_id, n.text] }
end

STEPS["H04"] = lambda do
  a = Account.find(3)
  created = a.create_guard!(text: "g2").text
  { created: created, guards: Guard.order(:id).map { |g| [g.id, g.account_id, g.text] } }
end

STEPS["H05"] = lambda do
  a = Account.find(3)
  r = a.destroy
  { deleted: !!r, messages: a.errors.full_messages, still_there: !Account.find_by(id: 3).nil? }
end

STEPS["H06"] = lambda do
  Account.find(1).destroy
  { profiles: profiles, badges: Badge.count, notes: Note.count }
end

STEPS["H07"] = lambda do
  { avatar: Account.find(2).avatar&.url, none: Account.find(3).avatar&.url,
    preloaded: Account.preload(:avatar).order(:id).map { |a| a.avatar&.url } }
end

STEPS["H08"] = lambda do
  b = Badge.new(label: "z")
  b.valid?
  { messages: b.errors.full_messages }
end

STEPS["H09"] = lambda do
  a = Account.new(name: "auto", profile: Profile.new(bio: "child"))
  a.save!
  kids = Profile.where(account_id: a.id).order(:id).pluck(:bio)
  a.profile.bio = "edited"
  a.save!
  { created_with_parent: kids, after_edit_without_autosave: Profile.where(account_id: a.id).first.bio }
end

STEPS["H10"] = lambda do
  a = Account.find(2)
  before = a.profile&.bio
  Profile.where(account_id: 2).update_all(bio: "ext")
  after = a.reload.profile&.bio
  { before: before, after: after }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
