# polymorphic, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Article < ActiveRecord::Base
  has_many :comments, as: :subject, inverse_of: :subject, dependent: :delete_all
  has_one :badge, as: :holder, foreign_type: "holder_kind", dependent: :delete
end
class Video < ActiveRecord::Base
  has_many :comments, as: :subject, inverse_of: :subject, dependent: :delete_all
  has_one :badge, as: :holder, foreign_type: "holder_kind", dependent: :delete
end
class Photo < ActiveRecord::Base
  has_many :comments, as: :subject, inverse_of: :subject, dependent: :delete_all
  def self.polymorphic_name = "Pic"
end
class Comment < ActiveRecord::Base
  belongs_to :subject, polymorphic: true
  def self.polymorphic_class_for(name)
    name == "Pic" ? Photo : name.constantize
  end
end
class Badge < ActiveRecord::Base
  belongs_to :holder, polymorphic: true, foreign_type: "holder_kind"
end
class Message < ActiveRecord::Base; end
class Notice < ActiveRecord::Base; end
class Entry < ActiveRecord::Base
  delegated_type :entryable, types: %w[Message Notice]
end

SELECTS = [0]
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, p|
  next if p[:name] == "SCHEMA" || p[:name] == "TRANSACTION"

  SELECTS[0] += 1 if p[:sql].to_s.lstrip.upcase.start_with?("SELECT")
end

def label(record)
  case record
  when Article then "article:#{record.title}"
  when Video then "video:#{record.title}"
  when Photo then "photo:#{record.title}"
  end
end

STEPS = {}

STEPS["P01"] = lambda do
  {
    comments: Comment.order(:id).pluck(:subject_type),
    badges: Badge.order(:id).pluck(:holder_kind)
  }
end

STEPS["P02"] = lambda do
  SELECTS[0] = 0
  comments = Comment.includes(:subject).order(:id).to_a
  loaded = comments.map { |c| [c.body, label(c.subject)] }
  { selects: SELECTS[0], comments: loaded }
end

STEPS["P03"] = lambda do
  {
    article1: Comment.where(subject: Article.find(1)).order(:id).pluck(:id),
    photo1: Comment.where(subject: Photo.find(1)).order(:id).pluck(:id),
    article2_or_video1: Comment.where(subject: [Article.find(2), Video.find(1)]).order(:id).pluck(:id)
  }
end

STEPS["P04"] = lambda do
  {
    article1: Article.find(1).comments.order(:id).pluck(:body),
    video1: Video.find(1).comments.order(:id).pluck(:body)
  }
end

STEPS["P05"] = lambda do
  before = [Comment.count, Badge.count]
  Article.find(1).destroy
  after = [Comment.count, Badge.count]
  { before: before, after: after, badges_left: Badge.order(:id).pluck(:label) }
end

STEPS["P06"] = lambda do
  err = begin
    Comment.joins(:subject).to_a
    nil
  rescue ActiveRecord::EagerLoadPolymorphicError => e
    e.class.name.split("::").last
  end
  { joins_subject: err }
end

STEPS["P07"] = lambda do
  rows = Entry.order(:id).map { |e| [e.id, e.entryable_name.to_s.camelize, e.message?, e.notice?] }
  { rows: rows, messages: Entry.messages.order(:id).pluck(:id), types: Entry.entryable_types }
end

STEPS["P08"] = lambda do
  { comments: Comment.count, articles: Article.count, badges: Badge.count, entries: Entry.count }
end

STEPS["P09"] = lambda do
  a2 = Article.find(2)
  SELECTS[0] = 0
  comments = a2.comments.order(:id).to_a
  titles = comments.map { |c| c.subject.title }
  { selects: SELECTS[0], titles: titles }
end

STEPS["P10"] = lambda do
  photo = Photo.order(:id).first
  c = Comment.create!(body: "c10", subject: photo)
  back = Comment.find(c.id)
  key = { "type" => back.subject_type, "id" => back.subject_id }
  { created: [back.body, back.subject_type, back.subject_id],
    json_round_trip: JSON.parse(JSON.generate(key)) == key,
    loaded_title: back.subject.title }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
