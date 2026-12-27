# Archive, ActiveRecord side (D1841). `ruby run.rb <db> [A01 ..]` prints one {"step","value"} line per step.
# Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

class Collection < ActiveRecord::Base
  has_many :documents
  has_many :published_documents, -> { where(published: true).order(:id) }, class_name: "Document"
  has_many :reviews, through: :documents
end
class Author < ActiveRecord::Base
  has_many :documents, strict_loading: true
end
class Document < ActiveRecord::Base
  belongs_to :collection
  belongs_to :author, optional: true
  has_many :reviews
  has_many :labels
  has_many :good_reviews, -> { where(score: 4..).order(:id) }, class_name: "Review"
end
class Review < ActiveRecord::Base
  belongs_to :document
end
class Label < ActiveRecord::Base
  belongs_to :document
end

# The refusal of a lazy read, as a label.
def strict
  yield
rescue ActiveRecord::StrictLoadingViolationError
  "strict_loading"
end

STEPS = {}

# A01 includes without a condition on the association: a preload.
STEPS["A01"] = lambda do
  Collection.includes(:documents).order(:id).map { |c| [c.name, c.documents.map(&:title).sort] }
end

# A02 includes with a condition on the association's table: a join, and the collection holds only the matches.
STEPS["A02"] = lambda do
  Collection.includes(:documents).where(documents: { published: true }).order(:id).map { |c| [c.name, c.documents.map(&:title).sort] }
end

# A03 preload keeps whole collections; a condition on the parent only.
STEPS["A03"] = lambda do
  Collection.preload(:documents).where(tier: 1).order(:id).map { |c| [c.name, c.documents.map(&:title).sort] }
end

# A04 eager_load with a condition on the child, an order and a limit: the limit cuts parents, not joined rows.
STEPS["A04"] = lambda do
  docs = Document.eager_load(:reviews).where(reviews: { flagged: true }).order(:id).limit(2)
  { page: docs.map { |d| [d.title, d.reviews.map(&:score).sort] },
    count: Document.eager_load(:reviews).where(reviews: { flagged: true }).count,
    ids: Document.eager_load(:reviews).where(reviews: { flagged: true }).order(:id).ids }
end

# A05 left_outer_joins: rows with no match, counts that keep the zero.
STEPS["A05"] = lambda do
  { no_reviews: Document.left_joins(:reviews).where(reviews: { id: nil }).order(:id).pluck(:title),
    per_doc: Document.left_joins(:reviews).group("documents.title").order("documents.title").pluck("documents.title", Arel.sql("COUNT(reviews.id)")),
    per_author: Author.left_joins(:documents).group("authors.name").order("authors.name").pluck("authors.name", Arel.sql("COUNT(documents.id)")),
    inner_rows: Document.joins(:reviews).count, left_rows: Document.left_joins(:reviews).count,
    left_distinct: Document.left_joins(:reviews).distinct.count }
end

# A06 joins repeat the parent; distinct, group and having tame it.
STEPS["A06"] = lambda do
  { rows: Document.joins(:reviews).count, distinct: Document.joins(:reviews).distinct.count,
    flagged: Document.joins(:reviews).where(reviews: { flagged: true }).distinct.order(:title).pluck(:title),
    busy: Document.joins(:reviews).group("documents.title").having("COUNT(reviews.id) > 1").order("documents.title").pluck("documents.title", Arel.sql("COUNT(reviews.id)")),
    multi: Document.joins(:reviews, :labels).count, multi_left: Document.left_joins(:reviews, :labels).count }
end

# A07 merge of scopes of the same and of a joined model.
STEPS["A07"] = lambda do
  { joined: Collection.joins(:documents).merge(Document.where(published: true)).distinct.order(:name).pluck(:name),
    review_scopes: Document.joins(:reviews).merge(Review.where(flagged: true)).merge(Review.where(score: 2..)).distinct.order(:title).pluck(:title),
    same_model: Document.merge(Document.where(year: ..1990)).merge(Document.where(published: true)).order(:id).pluck(:title),
    replaced: Document.where(published: false).merge(Document.where(published: true)).order(:id).pluck(:title),
    ordered: Document.order(:year).merge(Document.order(:title)).limit(3).pluck(:title) }
end

# A08 merge into an association relation, and the scoped association itself.
STEPS["A08"] = lambda do
  c = Collection.find(1)
  { merged: c.documents.merge(Document.where(published: true)).order(:id).pluck(:title),
    scoped: c.published_documents.pluck(:title),
    preload: Collection.includes(:published_documents).order(:id).map { |x| [x.name, x.published_documents.map(&:title)] },
    narrowed: c.published_documents.where(year: ..1960).pluck(:title) }
end

# A09 includes and joins over a scoped association.
STEPS["A09"] = lambda do
  { good: Document.includes(:good_reviews).order(:id).map { |d| [d.title, d.good_reviews.map(&:score)] },
    joined: Document.joins(:good_reviews).distinct.order(:title).pluck(:title),
    missing: Document.where.missing(:good_reviews).order(:id).pluck(:title) }
end

# A10 nested includes over several associations.
STEPS["A10"] = lambda do
  Collection.includes(documents: [:reviews, :author, :labels]).order(:id).map do |c|
    [c.name, c.documents.sort_by(&:id).map { |d| [d.title, d.reviews.size, d.author&.name, d.labels.map(&:name).sort] }]
  end
end

# A11 strict_loading on a query: a lazy association read is refused, a preloaded one is not, and the mark reaches the preloaded rows.
STEPS["A11"] = lambda do
  docs = Document.strict_loading.order(:id).to_a
  loaded = Document.strict_loading.includes(:reviews).order(:id).to_a
  { marked: docs.all?(&:strict_loading?),
    lazy: strict { docs.first.reviews.to_a },
    lazy_belongs: strict { docs.first.collection },
    preloaded: loaded.first.reviews.size,
    nested: strict { Collection.strict_loading.includes(:documents).order(:id).first.documents.first.reviews.to_a },
    nested_mark: Collection.strict_loading.includes(:documents).order(:id).first.documents.all?(&:strict_loading?),
    plain: Document.order(:id).first.reviews.size }
end

# A12 strict_loading on one record, and on one association (the option of the relation).
STEPS["A12"] = lambda do
  d = Document.order(:id).first
  d.strict_loading!
  authors = Author.includes(:documents).order(:id).to_a
  lazy = strict { Author.find(1).documents.to_a }
  { record: strict { d.reviews.to_a }, flag: d.strict_loading?,
    option_preload: authors.first.documents.map(&:title),
    option_marked: authors.first.documents.all?(&:strict_loading?),
    option_lazy: lazy,
    option_child: strict { authors.first.documents.first.reviews.map(&:score).sort },
    owner_marked: authors.first.strict_loading? }
end

# A13 find_each with includes.
STEPS["A13"] = lambda do
  out = []
  Document.includes(:reviews, :author).find_each(batch_size: 2) { |d| out << [d.title, d.reviews.size, d.author&.name] }
  out
end

# A14 find_in_batches with includes and a condition.
STEPS["A14"] = lambda do
  out = []
  Document.where(published: true).includes(:labels).find_in_batches(batch_size: 3) { |b| out << b.map { |d| [d.title, d.labels.map(&:name).sort] } }
  out
end

# A15 where.missing and where.associated on a belongs_to and a has_many.
STEPS["A15"] = lambda do
  { no_author: Document.where.missing(:author).order(:id).pluck(:title),
    with_author: Document.where.associated(:author).order(:id).pluck(:title),
    reviewed: Document.where.associated(:reviews).distinct.order(:title).pluck(:title),
    unreviewed: Document.where.missing(:reviews).order(:id).pluck(:title),
    no_docs: Collection.where.missing(:documents).pluck(:name) }
end

# A16 counts: eager_load counts parents once, a left join counts rows.
STEPS["A16"] = lambda do
  { eager: Collection.eager_load(:documents).count, left: Collection.left_joins(:documents).count,
    eager_filtered: Collection.eager_load(:documents).where(documents: { published: true }).count,
    includes_ids: Collection.includes(:documents).where(documents: { published: false }).order(:id).ids,
    distinct_names: Collection.left_joins(:documents).distinct.order(:name).pluck(:name) }
end

# A17 a has_many through, read in every way.
STEPS["A17"] = lambda do
  c = Collection.find(1)
  { count: c.reviews.count, scores: c.reviews.order(:id).pluck(:score),
    preload: Collection.includes(:reviews).order(:id).map { |x| [x.name, x.reviews.size] },
    joined: Collection.joins(:reviews).distinct.order(:name).pluck(:name),
    left: Collection.left_joins(:reviews).group("collections.name").order("collections.name").pluck("collections.name", Arel.sql("COUNT(reviews.id)")) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
