# Museum, ActiveRecord side (KPI 17, D1042). `ruby run.rb <db> [R01 ..]` prints one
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

class Gallery < ActiveRecord::Base
  has_many :artworks, dependent: :destroy
  has_many :notes, as: :noteable, dependent: :destroy
end
class Artwork < ActiveRecord::Base
  self.inheritance_column = "kind"
  belongs_to :gallery, counter_cache: true, touch: true
  has_many :loans, dependent: :destroy
  has_many :notes, as: :noteable, dependent: :destroy
  enum :status, { "draft" => "draft", "on_view" => "on_view", "loaned" => "loaned", "retired" => "retired" }
  scope :older_than, ->(y) { where(year: ...y) }
  scope :worth_at_least, ->(v) { where(value: v..) }
  scope :in_gallery, ->(g) { where(gallery_id: g) }
  scope :between_years, ->(a, b) { where(year: a..b) }
end
class Painting < Artwork; end
class Sculpture < Artwork; end
class Loan < ActiveRecord::Base
  belongs_to :artwork
end
class Note < ActiveRecord::Base
  belongs_to :noteable, polymorphic: true
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def table_counts
  { galleries: Gallery.count, artworks: Artwork.count, loans: Loan.count, notes: Note.count }
end

STEPS = {}

STEPS["M01"] = lambda do
  Note.create!(noteable: Gallery.find(3), body: "Empty for now")
  Note.create!(noteable: Artwork.find(7), body: "Deaccession")
  loaded = Note.includes(:noteable).order(:id).to_a
  { of_artworks: Note.where(noteable_type: "Artwork").count,
    g2: Note.where(noteable_type: "Gallery", noteable_id: 2).pluck(:body),
    loaded: loaded.map { |n| [n.body, n.noteable.is_a?(Gallery) ? "gallery:#{n.noteable.name}" : "artwork:#{n.noteable.title}"] },
    art1: Artwork.find(1).notes.order(:id).pluck(:body) }
end

STEPS["M02"] = lambda do
  per_kind = Artwork.group(:kind).order(:kind).pluck(:kind, Arel.sql("COUNT(*)"), Arel.sql("SUM(value)"))
  paintings = Painting.count
  made = Sculpture.create!(gallery_id: 3, title: "Kinetic", status: "draft", year: 1970, value: 200)
  sculptures = Sculpture.order(:id).pluck(:title)
  family = Artwork.order(:id).map { |a| a.class.name }
  first = Artwork.find(1)
  as_sculpture = first.becomes(Sculpture)
  bang = Artwork.find(1).becomes!(Sculpture)
  wrong = begin; Sculpture.find(1); false; rescue ActiveRecord::RecordNotFound; true; end
  { per_kind: per_kind.map { |k, n, s| [k, n, s&.to_i] }, paintings: paintings, new_id: made.id,
    new_kind: made.kind, sculptures: sculptures, family: family,
    becomes: as_sculpture.class.name, becomes_kind: as_sculpture.kind, becomes_bang: bang.kind, sculpture_find_painting_fails: wrong }
end

STEPS["M03"] = lambda do
  by = Artwork.group(:status).order(:status).pluck(:status, Arel.sql("COUNT(*)"), Arel.sql("SUM(value)"))
  a6 = Artwork.find(6)
  a6.update!(status: :on_view)
  { by: by.map { |s, n, v| [s, n, v&.to_i] }, a6: a6.status, lock: a6.lock_version,
    not_retired: Artwork.where.not(status: :retired).count,
    live: Artwork.where(status: %w[on_view loaned]).order(:id).pluck(:id) }
end

STEPS["M04"] = lambda do
  mine = Artwork.find(4)
  theirs = Artwork.find(4)
  mine.update!(title: "Composition 8")
  update = begin; theirs.update!(title: "Composition IX"); "ok"; rescue ActiveRecord::StaleObjectError; "stale"; end
  delete = begin; theirs.destroy!; "ok"; rescue ActiveRecord::StaleObjectError; "stale"; end
  now = Artwork.find(4)
  { first_lock: mine.lock_version, update: update, delete: delete, title: now.title, lock: now.lock_version }
end

STEPS["M05"] = lambda do
  { old_paintings: Painting.older_than(1920).worth_at_least(100).order(:id).pluck(:id),
    g2_1900_1930: Artwork.between_years(1900, 1930).in_gallery(2).order(:id).pluck(:title),
    view_or_rich: Artwork.where(status: "on_view").or(Artwork.worth_at_least(500)).count,
    sculpt_not_view: Sculpture.where.not(status: "on_view").count }
end

STEPS["M06"] = lambda do
  sizes = []
  Artwork.find_in_batches(batch_size: 3) { |rows| sizes << rows.size }
  seen = []
  total = 0
  Artwork.where(status: "on_view").find_each(batch_size: 2) { |a| seen << a.id; total += a.value }
  { batches: sizes.size, sizes: sizes, on_view: seen, total: total }
end

STEPS["M07"] = lambda do
  written = 0
  Artwork.where(gallery_id: 2).in_batches(of: 2) { |b| written += b.update_all(value: 1) }
  deleted = 0
  Artwork.where(status: "retired").in_batches(of: 1) { |b| deleted += b.delete_all }
  rows = Artwork.where(gallery_id: 2).order(:id).pluck(:id, :value, :lock_version)
  g2 = Gallery.find(2)
  { written: written, deleted: deleted, g2: rows, g2_count: g2.artworks_count, g2_updated: ts(g2.updated_at) }
end

STEPS["M08"] = lambda do
  made = Artwork.create!(gallery_id: 3, title: "Fresco", kind: "Painting", status: "draft", year: 1500, value: 10)
  g3 = Gallery.find(3)
  a2 = Artwork.find(2)
  a2.update!(title: "Haystacks II")
  g1 = Gallery.find(1)
  a4 = Artwork.find(4)
  a4.touch
  g2 = Gallery.find(2)
  { made: [made.id, ts(made.created_at), ts(made.updated_at)], g3: [g3.artworks_count, ts(g3.updated_at)],
    a2: [ts(a2.updated_at), a2.lock_version], g1: ts(g1.updated_at),
    a4: [ts(a4.updated_at), a4.lock_version], g2: ts(g2.updated_at) }
end

STEPS["M09"] = lambda do
  before = table_counts
  Artwork.find(5).destroy
  after_artwork = table_counts
  Gallery.find(2).destroy
  after_gallery = table_counts
  { before: before, after_artwork: after_artwork, after_gallery: after_gallery,
    notes_left: Note.order(:id).pluck(:body), g1_count: Gallery.find(1).artworks_count }
end

STEPS["M10"] = lambda do
  sums = Gallery.left_joins(:artworks).group("galleries.name").order("galleries.name")
                .pluck("galleries.name", Arel.sql("COUNT(artworks.id)"), Arel.sql("SUM(artworks.value)"))
  notes = Gallery.left_joins(:notes).group("galleries.name").order("galleries.name")
                 .pluck("galleries.name", Arel.sql("COUNT(notes.id)"))
  { sums: sums.map { |n, c, s| [n, c.to_i, s&.to_i] }, notes: notes.map { |n, c| [n, c.to_i] },
    with_notes: Gallery.where(id: Note.where(noteable_type: "Gallery").select(:noteable_id)).order(:id).pluck(:name),
    on_loan: Artwork.where(id: Loan.select(:artwork_id)).order(:id).pluck(:id) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
