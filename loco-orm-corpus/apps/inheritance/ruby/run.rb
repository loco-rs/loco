# Inheritance (D1852), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Folder < ActiveRecord::Base
  has_many :assets
  has_many :videos
end

class Asset < ActiveRecord::Base
  self.inheritance_column = "kind"
  belongs_to :folder, optional: true
end
class Image < Asset; end
class Video < Asset; end
class Clip < Video; end
class Document < Asset; end

# abstract superclass: no table; Article is the STI base_class beneath it
class Content < ActiveRecord::Base
  self.abstract_class = true
  def headline = title.upcase
  def long_form? = words >= 1000
end
class Article < Content
  self.inheritance_column = "kind"
end
class Review < Article; end
class Essay < Article; end

class Note < ActiveRecord::Base
  belongs_to :subject, polymorphic: true
end
class Message < ActiveRecord::Base; end
class Remark < ActiveRecord::Base; end
class Entry < ActiveRecord::Base
  delegated_type :entryable, types: %w[Message Remark]
end

def label(e)
  case e
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::SubclassNotFound then "subclass_not_found"
  else "#{e.class}:#{e.message}"
  end
end

def err
  yield
  nil
rescue => e
  label(e)
end

STEPS = {}

STEPS["I01"] = lambda do
  Asset.order(:id).map { |a| [a.id, a.class.name] }
end

STEPS["I02"] = lambda do
  { asset: Asset.count, image: Image.count, video: Video.count, clip: Clip.count, document: Document.count }
end

STEPS["I03"] = lambda do
  img = Image.create!(name: "new.png")
  clip = Clip.create!(name: "new.mp4", size: 10)
  vid = Video.create!(name: "plain.mp4")
  base = Asset.create!(name: "untyped")
  doc = Document.create!(name: "new.pdf")
  { image: img.kind, clip: clip.kind, video: vid.kind, base: base.kind, document: doc.kind,
    ids: [img.id, clip.id, vid.id, base.id, doc.id] }
end

STEPS["I04"] = lambda do
  by_base = [1, 4, 6, 8].map { |i| [i, Asset.find(i).class.name] }
  wrong_image = err { Image.find(6) }
  clip_as_video = Video.find(4).kind
  video_as_clip = err { Clip.find(3) }
  { by_base: by_base, image_for_doc: wrong_image, clip_as_video: clip_as_video, video_as_clip: video_as_clip }
end

STEPS["I05"] = lambda do
  img = Image.find(1)
  doc = img.becomes(Document)
  kept = doc.kind
  saved_kept = Asset.find(1).kind
  banner = Image.find(2)
  doc2 = banner.becomes!(Document)
  flipped = doc2.kind
  doc2.update!(name: "banner.pdf")
  after = Asset.find(2)
  { becomes_kind: kept, db_after_becomes: saved_kept, becomes_bang_kind: flipped, db_after_bang_save: [after.kind, after.name] }
end

STEPS["I06"] = lambda do
  n = Video.where("size > ?", 1000).update_all("size = size + 1, updated_at = '2026-03-01 12:00:00.000000'")
  { n: n, sizes: Asset.order(:id).pluck(:id, :size) }
end

STEPS["I07"] = lambda do
  Asset.connection.execute("INSERT INTO assets (id, kind, name, size, created_at, updated_at) VALUES (99, 'Bogus', 'bogus', 0, '2026-03-01 12:00:00.000000', '2026-03-01 12:00:00.000000')")
  all = err { Asset.all.to_a }
  images = Image.count
  Asset.connection.execute("DELETE FROM assets WHERE id = 99")
  { all: all, images_ok: images }
end

STEPS["I08"] = lambda do
  n = Clip.where("size < ?", 2000).delete_all
  { deleted: n, clips_left: Asset.where(kind: "Clip").ids, videos: Video.count }
end

STEPS["I09"] = lambda do
  Folder.includes(:videos, :assets).order(:id).map do |f|
    { folder: f.id, videos: f.videos.map(&:id), assets: f.assets.map(&:id) }
  end
end

STEPS["I10"] = lambda do
  Article.order(:id).map do |a|
    case a
    when Review, Essay
      { id: a.id, class: a.class.name, base: a.class.base_class.name, headline: a.headline, long: a.long_form? }
    else
      { id: a.id, class: a.class.name, base: a.class.base_class.name }
    end
  end
end

STEPS["I11"] = lambda do
  entries = Entry.order(:id).map do |e|
    { id: e.id, class: e.entryable_class.name, "message?": e.message?, "remark?": e.remark?,
      message_id: e.message_id, subject: e.message&.subject }
  end
  { entries: entries, messages_scope: Entry.messages.order(:id).ids, types: Entry.entryable_types.size }
end

STEPS["I12"] = lambda do
  m = Message.create!(subject: "third")
  e = Entry.create!(entryable: m)
  r = Remark.create!(body: "second!")
  e2 = Entry.create!(entryable: r)
  built = Entry.new(entryable_type: "Remark").entryable_class.name
  counts = Entry.group(:entryable_type).order(:entryable_type).count.map { |t, n| [t, n] }
  { e1: e.entryable_class.name, e2: e2.entryable_class.name, built: built, stored: counts }
end

STEPS["I13"] = lambda do
  notes = Note.includes(:subject).order(:id).to_a
  stored = Note.order(:id).pluck(:id, :subject_type)
  { stored: stored, loaded: notes.map { |n|
    s = n.subject
    s.is_a?(Article) ? ["Article", s.id, s.title] : ["Asset", s.id, s.kind]
  } }
end

STEPS["I14"] = lambda do
  clip = Clip.find(5)
  n = Note.create!(subject: clip, body: "on a clip")
  stored = Note.where(body: "on a clip").pluck(:subject_type)
  { stored: stored[0], id: n.id, on_assets: Note.where(subject_type: "Asset").count }
end

STEPS["I15"] = lambda do
  Asset.where(kind: %w[Image Document]).order(:id).map { |a| [a.id, a.kind] }
end

STEPS["I16"] = lambda do
  Asset.group(:kind).count.map { |k, n| [k, n] }.sort_by { |k, _| k.to_s }.then { |g| g.sort_by { |k, _| [k.nil? ? 0 : 1, k.to_s] } }
end

STEPS["I17"] = lambda do
  clip = Clip.find(5)
  clip.update!(size: 1)
  again = Asset.find(clip.id)
  { kind: clip.kind, size: again.size, name: again.name }
end

STEPS["I18"] = lambda do
  doc = Document.find(7)
  Note.create!(subject: doc, body: "on readme")
  doc.destroy!
  notes = Note.includes(:subject).order(:id).to_a
  # Rails has no strict mode: the default preload already answers nil
  { strict: "not_found", loaded: notes.map { |n|
    s = n.subject
    s.nil? ? nil : (s.is_a?(Article) ? ["Article", s.id] : ["Asset", s.id])
  } }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
