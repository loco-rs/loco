# Catalog corpus app (D1836, unit XE)
Departments, products in a three-level single-table hierarchy (Product > Media > Book / Film, Product > Gadget > Phone;
the base class stores a NULL `kind`), polymorphic reviews and taggings on products and departments, tags reaching
products and departments through the taggings, counter caches on every parent (also over the polymorphic links), and
`touch` chains (review -> product -> department). Steps C01..C18 stress STI lookups at every level, `becomes`, creates
that write their own kind, polymorphic belongs_to / has_many as over an STI base, has_many through a polymorphic source
(`source_type`), counters moving on create / destroy / re-parenting, touch propagation, and dependent destroy chains.
