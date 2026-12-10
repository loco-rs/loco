# Conference, ActiveRecord side (KPI 17, D1045). `ruby run.rb <db> [R01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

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

class Conference < ActiveRecord::Base
  has_many :tracks, dependent: :destroy
  has_many :talks, through: :tracks
  has_many :appearances, through: :talks
  has_many :speakers, through: :appearances
  has_many :registrations, dependent: :destroy
  has_many :attendees, through: :registrations
end
class Track < ActiveRecord::Base
  belongs_to :conference
  has_many :talks, dependent: :destroy
  has_many :appearances, through: :talks
  has_many :speakers, through: :appearances
end
class Talk < ActiveRecord::Base
  belongs_to :track
  has_many :appearances, dependent: :destroy
  has_many :speakers, through: :appearances
  has_many :ratings, dependent: :destroy
  scope :kind_is, ->(k) { where(kind: k) }
  scope :at_least, ->(m) { where(minutes: m..) }
  scope :under, ->(m) { where(minutes: ...m) }
  scope :in_track, ->(t) { where(track_id: t) }
end
class Speaker < ActiveRecord::Base
  has_many :appearances, dependent: :destroy
  has_many :talks, through: :appearances
end
class Appearance < ActiveRecord::Base
  belongs_to :talk
  belongs_to :speaker
end
class Attendee < ActiveRecord::Base
  has_many :registrations, dependent: :destroy
  has_many :ratings, dependent: :destroy
end
class Registration < ActiveRecord::Base
  belongs_to :conference
  belongs_to :attendee
end
class Rating < ActiveRecord::Base
  belongs_to :talk
  belongs_to :attendee
end

def table_counts
  { conferences: Conference.count, tracks: Track.count, talks: Talk.count, speakers: Speaker.count,
    appearances: Appearance.count, attendees: Attendee.count, registrations: Registration.count, ratings: Rating.count }
end

STEPS = {}

STEPS["C01"] = lambda do
  rust = Conference.find(1)
  ruby = Conference.find(2)
  { talks: rust.talks.order(:id).pluck(:id), appearances: rust.appearances.count,
    speakers: rust.speakers.order(:id).pluck(:name), distinct: rust.speakers.distinct.order(:name).pluck(:name),
    distinct_count: rust.speakers.distinct.count,
    web: Track.find(2).speakers.order(:id).pluck(:name), bo_talks: Speaker.find(2).talks.order(:id).pluck(:title),
    ruby: ruby.speakers.distinct.order(:name).pluck(:name) }
end

STEPS["C02"] = lambda do
  whole = Conference.preload(:tracks).where(id: Track.where(level: 1).select(:conference_id)).order(:id).map { |c| [c.name, c.tracks.map(&:name).sort] }
  cut = Conference.eager_load(:tracks).where(tracks: { level: 1 }).order(:id).map { |c| [c.name, c.tracks.map(&:name)] }
  nested = Conference.preload(tracks: { talks: :speakers }).order(:id).map do |c|
    [c.name, c.tracks.map { |t| [t.name, t.talks.size, t.talks.sum { |x| x.speakers.size }] }.sort]
  end
  per_talk = Talk.preload(:speakers).order(:id).map { |t| t.speakers.size }
  { whole: whole, cut: cut, nested: nested, per_talk: per_talk }
end

STEPS["C03"] = lambda do
  { and: Talk.kind_is("talk").merge(Talk.at_least(50)).order(:id).pluck(:id),
    replaced: Talk.kind_is("talk").merge(Talk.kind_is("workshop")).order(:id).pluck(:id),
    rewhere: Talk.kind_is("talk").rewhere(kind: "keynote").order(:id).pluck(:id),
    ordered: Talk.order(:minutes).merge(Talk.order(id: :desc)).limit(5).pluck(:id),
    limited: Talk.order(:id).limit(7).merge(Talk.limit(2)).pluck(:id),
    joined: Talk.joins(:track).merge(Track.where(level: 1)).where(minutes: 45..).order(:id).pluck(:id),
    chained: Talk.in_track(1).merge(Talk.under(100)).merge(Talk.in_track(3)).order(:id).pluck(:id) }
end

STEPS["C04"] = lambda do
  { or: Talk.kind_is("keynote").or(Talk.at_least(90)).order(:id).pluck(:id),
    nand: Talk.where.not(kind: "talk", minutes: 40).order(:id).pluck(:id),
    nested: Talk.kind_is("talk").and(Talk.under(40).or(Talk.in_track(2))).order(:id).pluck(:id),
    not_in: Talk.where.not(track_id: [1, 2]).order(:id).pluck(:id),
    any_of: Talk.where(title: ["Zeitwerk", "Drivers", "Nope"]).order(:id).pluck(:id),
    all_of: Talk.at_least(40).under(100).where.not(kind: "workshop").order(:id).pluck(:id),
    speakers: Speaker.where(country: %w[US SE]).where.not(name: "Bo").order(:id).pluck(:name),
    double_not: Talk.where.not(kind: "keynote").invert_where.order(:id).pluck(:id) }
end

STEPS["C05"] = lambda do
  scores = Rating.group(:talk_id).order(:talk_id).pluck(:talk_id, Arel.sql("COUNT(*)"), Arel.sql("SUM(score)"))
  { minutes: Conference.joins(:talks).group("conferences.name").order("conferences.name").sum("talks.minutes").to_a,
    per_track: Track.left_joins(:talks).group("tracks.id", "tracks.name").order("tracks.id").count("talks.id").map { |(_, n), c| [n, c] },
    busy: Track.joins(:talks).group("tracks.id", "tracks.name").having("SUM(talks.minutes) > 100").order("tracks.id").sum("talks.minutes").map { |(_, n), v| [n, v] },
    distinct_speakers: Conference.joins(:speakers).group("conferences.name").order("conferences.name").distinct.count("speakers.id").to_a,
    lead: Speaker.joins(talks: :appearances).where(appearances: { role: "lead" }).group("speakers.name").order("speakers.name").count.to_a,
    bo_longest: Speaker.where(name: "Bo").joins(:talks).maximum("talks.minutes"),
    scores: scores.map { |t, n, s| [t, n, s.to_i] },
    paid: Conference.where(name: "RustConf").joins(:registrations).sum("registrations.paid") }
end

STEPS["C06"] = lambda do
  talk = Talk.find(3)
  before = Appearance.count
  talk.speakers << Speaker.find(5)
  added = Appearance.where(talk_id: 3, speaker_id: 5).pluck(:role)
  after_push = talk.speakers.reload.order(:id).pluck(:name)
  talk.speakers.delete(Speaker.find(3))
  after_delete = talk.speakers.reload.order(:id).pluck(:name)
  talk.speakers.replace(Speaker.where(id: [1, 7]).order(:id).to_a)
  after_replace = talk.speakers.reload.order(:id).pluck(:name)
  { before: before, added_role: added, after_push: after_push, after_delete: after_delete,
    after_replace: after_replace, cy_still: Speaker.exists?(3), appearances: Appearance.count }
end

STEPS["C07"] = lambda do
  { no_talks: Speaker.where.missing(:talks).order(:id).pluck(:name),
    some_talks: Speaker.where.associated(:talks).distinct.count,
    empty_tracks: Track.where.missing(:talks).order(:id).pluck(:name),
    unrated: Talk.where.missing(:ratings).order(:id).pluck(:id),
    leads: Speaker.where(id: Appearance.where(role: "lead").select(:speaker_id)).order(:id).pluck(:name),
    left: Track.left_joins(:talks).where(level: 2).order("tracks.id", "talks.id").pluck("tracks.name", "talks.title"),
    conf_no_talks: Conference.where.missing(:talks).distinct.order(:name).pluck(:name),
    track_no_speakers: Track.where.missing(:speakers).distinct.order(:name).pluck(:name),
    conf_no_speakers: Conference.where.missing(:speakers).distinct.order(:name).pluck(:name),
    conf_none: Conference.where.not(id: Track.joins(:talks).select(:conference_id)).pluck(:name) }
end

STEPS["C08"] = lambda do
  { lead_talks: Talk.where(id: Appearance.where(role: "lead").select(:talk_id)).order(:id).pluck(:id),
    speaking: Speaker.where(id: Appearance.select(:speaker_id)).count,
    silent: Speaker.where.not(id: Appearance.select(:speaker_id)).pluck(:name),
    big_spenders: Attendee.where(id: Registration.where(paid: 300..).select(:attendee_id)).order(:id).pluck(:name),
    rated_high: Talk.where(id: Rating.where(score: 5..).select(:talk_id)).exists?,
    both: Attendee.where(id: Registration.where(conference_id: 1).select(:attendee_id))
                  .where(id: Registration.where(conference_id: 2).select(:attendee_id)).order(:id).pluck(:name) }
end

STEPS["C09"] = lambda do
  { by_ticket: Registration.group(:ticket).order(:ticket).count.to_a,
    attendees: Conference.find(1).attendees.order(:name).pluck(:name),
    top: Talk.joins(:track).order("tracks.level DESC", "talks.id").limit(3).pluck(:title),
    page: Talk.joins(:track).order("tracks.level", "talks.minutes DESC", "talks.id").limit(3).offset(2).pluck(:title),
    countries: Conference.joins(:speakers).distinct.order("speakers.country").pluck("speakers.country"),
    us_in_both: Attendee.joins(:registrations).where(country: "US").group("attendees.name").having("COUNT(*) > 1").order("attendees.name").count.to_a,
    eg: Conference.joins(:attendees).where(attendees: { country: "EG" }).pluck(:name) }
end

STEPS["C10"] = lambda do
  before = table_counts
  Conference.find(2).destroy
  after = table_counts
  kept = Speaker.count
  Track.find(1).destroy
  { before: before, after_conference: after, speakers: kept, after_track: table_counts }
end

wanted = STEPS.keys if wanted.empty?
STEPS.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
