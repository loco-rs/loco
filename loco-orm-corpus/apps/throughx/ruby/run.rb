# Throughx, ActiveRecord side (D1929). `ruby run.rb <db> [FC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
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

class Doctor < ActiveRecord::Base
  has_many :appointments
  has_many :patients, through: :appointments
  has_many :confirmed_appointments, -> { where(status: "confirmed") }, class_name: "Appointment"
  has_many :confirmed_patients, through: :confirmed_appointments, source: :patient
  has_many :vip_patients, -> { where(vip: true) }, through: :appointments, source: :patient
end
class Patient < ActiveRecord::Base
  has_many :appointments
  has_many :doctors, through: :appointments
end
class Appointment < ActiveRecord::Base
  belongs_to :doctor
  belongs_to :patient
end
class Country < ActiveRecord::Base
  has_many :cities
  has_many :people, through: :cities
  has_many :pets, through: :people
end
class City < ActiveRecord::Base
  belongs_to :country
  has_many :people
  has_many :pets, through: :people
end
class Person < ActiveRecord::Base
  self.table_name = "people"
  belongs_to :city
  has_many :pets
end
class Pet < ActiveRecord::Base
  belongs_to :person
end
class Tag < ActiveRecord::Base
  has_many :taggings
  has_many :posts, through: :taggings, source: :taggable, source_type: "Post"
  has_many :videos, through: :taggings, source: :taggable, source_type: "Video"
end
class Post < ActiveRecord::Base
  has_many :taggings, as: :taggable
  has_many :tags, through: :taggings
end
class Video < ActiveRecord::Base
  has_many :taggings, as: :taggable
  has_many :tags, through: :taggings
end
class Tagging < ActiveRecord::Base
  belongs_to :tag
  belongs_to :taggable, polymorphic: true
end

# The verbs of the statements a block sends, in order: [value, verbs].
VERBS = %w[SELECT INSERT UPDATE DELETE].freeze
def logged
  verbs = []
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    next if payload[:name] == "SCHEMA" || payload[:cached]
    verb = payload[:sql].lstrip.split(/\s+/, 2).first.upcase
    verbs << verb if VERBS.include?(verb)
  end
  value = yield
  [value, verbs]
ensure
  ActiveSupport::Notifications.unsubscribe(sub)
end

def dn(rel) = rel.order(:id).pluck(:id, :name).map(&:last)
def names(rel) = rel.map { |r| r.respond_to?(:name) ? r.name : r.title }
def apps = Appointment.order(:id).pluck(:id, :doctor_id, :patient_id, :status, :fee)
def tagged = Tagging.order(:id).pluck(:id, :tag_id, :taggable_type, :taggable_id)
def raised
  yield
rescue ActiveRecord::RecordNotFound => e
  ["RecordNotFound", e.model]
end

STEPS = {}

STEPS["THX01"] = lambda do
  house = Doctor.find(1)
  { patients: names(house.patients.order("patients.id")), distinct: names(house.patients.distinct.order("patients.id")),
    count: house.patients.count, distinct_count: house.patients.distinct.count, size: house.patients.size,
    ids: house.patient_ids.sort, ann_doctors: names(Patient.find(1).doctors.order("doctors.id")),
    who: names(Doctor.find(3).patients.order("patients.id")) }
end

STEPS["THX02"] = lambda do
  house = Doctor.find(1)
  { fees: house.appointments.sum(:fee), by_status: house.appointments.group(:status).order(:status).count.to_a,
    through_sum: house.patients.sum("appointments.fee"), max_fee: house.appointments.maximum(:fee),
    pricey: names(house.patients.where("appointments.fee > 60").order("patients.id")),
    pricey_distinct: names(house.patients.where("appointments.fee > 60").distinct.order("patients.id")),
    status: names(house.patients.where(appointments: { status: "pending" }).order("patients.id")) }
end

STEPS["THX03"] = lambda do
  rust = Tag.find(1)
  { posts: names(rust.posts.order(:id)), videos: names(rust.videos.order(:id)), counts: [rust.posts.count, rust.videos.count, rust.posts.size],
    post_tags: names(Post.find(1).tags.order("tags.id")), video_tags: names(Video.find(1).tags.order("tags.id")),
    joined: dn(Tag.joins(:posts).distinct), joined_videos: dn(Tag.joins(:videos).distinct),
    missing: Tag.where.missing(:videos).order(:id).pluck(:name), post_ruby: Post.joins(:tags).where(tags: { name: "ruby" }).order(:id).pluck(:title),
    sql: Tag.find(2).posts.to_sql.include?("taggable_type") }
end

STEPS["THX04"] = lambda do
  norway = Country.find(1)
  chile = Country.find(2)
  { people: names(norway.people.order("people.id")), pets: names(norway.pets.order("pets.id")), chile_pets: names(chile.pets.order("pets.id")),
    city_pets: names(City.find(3).pets.order("pets.id")), counts: [norway.pets.count, chile.pets.count, norway.people.size, City.find(1).pets.count],
    birds: names(chile.pets.where(kind: "bird").order("pets.id")), joined: dn(Country.joins(:pets).distinct),
    chain: Pet.joins(person: { city: :country }).where(countries: { name: "Chile" }).count,
    grouped: Country.joins(:pets).group("countries.name").order("countries.name").count.to_a,
    missing: City.where.missing(:pets).order(:id).pluck(:name) }
end

STEPS["THX05"] = lambda do
  house = Doctor.find(1)
  { confirmed: house.confirmed_appointments.order(:id).pluck(:id), patients: names(house.confirmed_patients.order("patients.id")),
    vip: names(house.vip_patients.order("patients.id")), vip_count: [house.vip_patients.count, house.vip_patients.distinct.count],
    joined: dn(Doctor.joins(:confirmed_patients).distinct), grey_confirmed: names(Doctor.find(2).confirmed_patients.order("patients.id")),
    who_vip: names(Doctor.find(3).vip_patients.order("patients.id")) }
end

STEPS["THX06"] = lambda do
  { grouped: Doctor.joins(:patients).group("doctors.name").order("doctors.name").count.to_a,
    left: Doctor.left_joins(:patients).group("doctors.name").order("doctors.name").count("patients.id").to_a,
    distinct_patients: Doctor.joins(:patients).group("doctors.name").order("doctors.name").distinct.count("patients.id").to_a,
    patient_docs: Patient.joins(:doctors).group("patients.name").order("patients.name").count.to_a,
    total: Doctor.joins(:patients).distinct.count, missing: Patient.where.missing(:doctors).order(:id).pluck(:name),
    none: Doctor.where.missing(:patients).pluck(:name), assoc: dn(Doctor.where.associated(:patients).distinct) }
end

STEPS["THX07"] = lambda do
  house = Doctor.find(1)
  fay = Patient.find(6)
  one = logged { house.patients << fay }
  again = logged { house.patients << fay }
  many = logged { house.patients << [Patient.find(5), Patient.find(4)] }
  { one: one[1], again: again[1], many: many[1], patients: names(house.patients.order("patients.id")), count: house.patients.count,
    appointments: apps.last(5), reloaded: names(Doctor.find(1).patients.distinct.order("patients.id")) }
end

STEPS["THX08"] = lambda do
  ruby = Tag.find(2)
  a = logged { ruby.posts << Post.find(2) }
  b = logged { ruby.videos << Video.find(1) }
  c = logged { Tag.find(3).posts << [Post.find(1), Post.find(2)] }
  { a: a[1], b: b[1], c: c[1], taggings: tagged.last(5), ruby_posts: names(ruby.posts.order(:id)), ruby_videos: names(ruby.videos.order(:id)),
    post_two: names(Post.find(2).tags.order("tags.id")) }
end

STEPS["THX09"] = lambda do
  house = Doctor.find(1)
  made = logged { house.patients.create(name: "Gus") }
  vip = logged { Doctor.find(2).vip_patients.create(name: "Hal") }
  bang = logged { house.patients.create!(name: "Ivy", vip: false) }
  t = logged { Tag.find(1).videos.create(title: "Clip") }
  { made: [made[0].name, made[0].vip, made[0].persisted?, made[1]], vip: [vip[0].name, vip[0].vip, vip[0].persisted?, vip[1]],
    bang: [bang[0].name, bang[1]], tag: [t[0].title, t[0].persisted?, t[1]], apps: apps.last(3), tagged: tagged.last(1), patients: Patient.order(:id).pluck(:name, :vip).last(3),
    house: names(house.patients.where(name: %w[Gus Ivy]).order("patients.id")) }
end

STEPS["THX10"] = lambda do
  house = Doctor.find(1)
  ann = Patient.find(1)
  before = Appointment.count
  deleted = logged { house.patients.delete(ann) }
  removed = before - Appointment.count
  after = { patients: names(house.patients.order("patients.id")), ann_exists: Patient.exists?(1), apps_for_ann: Appointment.where(doctor_id: 1, patient_id: 1).count, total: Appointment.count }
  bob = Patient.find(2)
  before = Appointment.count
  destroyed = logged { house.patients.destroy(bob) }
  gone = before - Appointment.count
  { deleted: [removed, deleted[1]], after: after, destroyed: [gone, destroyed[1]],
    patients: names(house.patients.order("patients.id")), bob_exists: Patient.exists?(2), total: Appointment.count,
    tag_delete: logged { Tag.find(1).posts.delete(Post.find(1)) }.then { |r, v| [r.map(&:title), v, tagged.map { |t| t[1..3] }.select { |t| t[0] == 1 }] } }
end

STEPS["THX11"] = lambda do
  who = Doctor.find(3)
  ids = logged { who.patient_ids = [1, 2] }
  after_ids = names(who.patients.order("patients.id"))
  who.association(:patients).reset
  replaced = logged { who.patients = [Patient.find(2), Patient.find(6)] }
  after_replace = names(who.patients.order("patients.id"))
  grey = Doctor.find(2)
  cleared = logged { grey.patients.clear }
  { ids: ids[1], after_ids: after_ids, replaced: replaced[1], after_replace: after_replace, cleared: cleared[1].count("DELETE"), grey: names(grey.patients.reload),
    apps: apps, patients_left: Patient.count }
end

STEPS["THX12"] = lambda do
  house = Doctor.find(1)
  { first: house.patients.order("patients.id").first&.name, last: house.patients.order("patients.id").last&.name,
    find: raised { house.patients.find(2).name }, missing: raised { house.patients.find(99) }, find_other: raised { Doctor.find(3).patients.find(2).name },
    exists: [house.patients.exists?(name: "Cat"), house.patients.exists?(name: "Fay"), house.patients.exists?],
    include: [house.patients.include?(Patient.find(3)), house.patients.include?(Patient.find(6))],
    pluck: house.patients.order("patients.id").pluck(:name), take: logged { house.patients.take }.then { |r, v| [!r.nil?, v] },
    empty: [house.patients.empty?, Doctor.find(3).patients.none?, Doctor.find(3).patients.any?], limit: names(house.patients.order("patients.id").limit(2)) }
end

STEPS["THX13"] = lambda do
  a = logged { Doctor.includes(:patients).order(:id).map { |d| [d.name, d.patients.map(&:name).sort] } }
  b = logged { Doctor.preload(:confirmed_patients).order(:id).map { |d| [d.name, d.confirmed_patients.map(&:name).sort] } }
  c = logged { Country.includes(:pets).order(:id).map { |c| [c.name, c.pets.map(&:name).sort] } }
  d = logged { Tag.includes(:posts, :videos).order(:id).map { |t| [t.name, t.posts.map(&:title).sort, t.videos.map(&:title).sort] } }
  e = logged { Doctor.eager_load(:patients).where(patients: { vip: true }).order(:id).map { |x| [x.name, x.patients.map(&:name).sort] } }
  { includes: a, preload: b, nested: c, polymorphic: d, eager: e }
end

STEPS["THX14"] = lambda do
  { vip_doctors: dn(Doctor.joins(:patients).where(patients: { vip: true }).distinct),
    grey_patients: Patient.joins(:doctors).where(doctors: { name: "Grey" }).order("patients.id").pluck(:name),
    ola: Country.joins(:people).where(people: { name: "Ola" }).pluck(:name), merged: dn(Doctor.joins(:vip_patients).distinct),
    through_count: Doctor.joins(:patients).where(appointments: { status: "done" }).count, left: Country.left_joins(:pets).group("countries.name").order("countries.name").count("pets.id").to_a,
    tags: dn(Tag.joins(:posts, :videos).distinct), exists: [Doctor.joins(:patients).exists?(patients: { name: "Ann" }), Country.joins(:pets).exists?(pets: { kind: "cat" })] }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
