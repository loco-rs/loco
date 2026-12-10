# Stiassoc corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Keeper < ActiveRecord::Base
  has_many :animals
  has_many :dogs
  has_many :cats
  has_many :bones, through: :dogs
end

class Animal < ActiveRecord::Base
  self.inheritance_column = "kind"
  belongs_to :keeper, optional: true
  has_many :toys, as: :owner
end

class Dog < Animal
  has_many :bones
end

class Puppy < Dog; end
class Cat < Animal; end

class Bone < ActiveRecord::Base
  belongs_to :dog
end

class Toy < ActiveRecord::Base
  belongs_to :owner, polymorphic: true
end

def animal_rows = Animal.connection.select_rows("SELECT id, kind, name, keeper_id FROM animals ORDER BY id")
def toy_rows = Animal.connection.select_rows("SELECT id, name, owner_type, owner_id FROM toys ORDER BY id")

STEPS = {}

STEPS["S01"] = lambda do
  k = Keeper.find(1)
  { animals: k.animals.order(:id).map(&:id), dogs: k.dogs.order(:id).map(&:id),
    cats: k.cats.order(:id).map(&:id), toys: Toy.count }
end

STEPS["S02"] = lambda do
  Keeper.includes(:animals, :dogs, :cats).order(:id).map do |k|
    { keeper: k.id, animals: k.animals.sort_by(&:id).map { |a| [a.id, a.kind] },
      dogs: k.dogs.sort_by(&:id).map(&:id), cats: k.cats.sort_by(&:id).map(&:id) }
  end
end

STEPS["S03"] = lambda do
  before = toy_rows
  toys = Toy.order(:id).to_a
  made = Toy.create!(name: "new", owner: Dog.find(2))
  rex = Animal.find(1)
  { before: before, toys: toys.size, made: made.id, after: toy_rows,
    rex_toys: rex.toys.order(:id).map(&:id) }
end

STEPS["S04"] = lambda do
  loaded = Keeper.includes(:bones).order(:id).to_a
  { k1: Keeper.find(1).bones.order(:id).map(&:id), k2: Keeper.find(2).bones.order(:id).map(&:id),
    k3: Keeper.find(3).bones.order(:id).map(&:id),
    preloaded: loaded.map { |k| [k.id, k.bones.sort_by(&:id).map(&:id)] } }
end

STEPS["S05"] = lambda do
  k3 = Keeper.find(3)
  k3.dogs.create!(name: "new dog")
  k3.cats.create!(name: "new cat")
  k3.animals.create!(name: "new base")
  { rows: animal_rows, dogs: k3.dogs.count, cats: k3.cats.count, animals: k3.animals.count }
end

STEPS["S06"] = lambda do
  { join_dogs: Keeper.joins(:dogs).count, join_cats: Keeper.joins(:cats).count,
    join_animals: Keeper.joins(:animals).count, dogs: Dog.count, cats: Cat.count, animals: Animal.count }
end

STEPS["S07"] = lambda do
  owners = Toy.includes(:owner).order(:id).map { |t| [t.id, t.owner.id, t.owner.kind] }
  { owners: owners, rex: Dog.find(1).toys.order(:id).map(&:id), pip: Dog.find(2).toys.order(:id).map(&:id) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
