//! `associations/has_many_through_associations_test.rb`.
//!
//! `has_many … through` is `related(..)` on the owner: a one-statement read joined back along
//! the links (D95). Rails' `post_ids` is `.ids(..)`; a loaded association is the accessor on a
//! row read with `.with(..)`, which cannot send a statement.
//!
//! The rows through a relation scope (`-> { order .. }`, `where`, `includes`, `distinct`, a
//! named scope on the association) need a condition on the relation itself: GAPS-PP
//! `association-scope`. Rails' `setup` creates a dummy `Person` and `Reader` to force column
//! loads; loco-orm has no column cache, so a port creates them only where a recorded new id
//! depends on them.
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::t1::hmt::{
    AuthorFavorite, Author, Book, Categorization, Category, Owner, Person, Post,
};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays,
/// :categories_posts, :clubs, :memberships, :organizations, :author_favorites, ..`
/// (`has_many_through_associations_test.rb:50`; the sharded and composite-key sets belong to
/// the gapped rows).
const FIXTURES: &[&str] = &[
    "posts",
    "readers",
    "people",
    "comments",
    "authors",
    "categories",
    "taggings",
    "tags",
    "owners",
    "pets",
    "toys",
    "jobs",
    "references",
    "companies",
    "members",
    "author_addresses",
    "subscribers",
    "books",
    "subscriptions",
    "developers",
    "categorizations",
    "essays",
    "categories_posts",
    "clubs",
    "memberships",
    "organizations",
    "author_favorites",
];

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_with_through_scope_and_nested_where() {
    // `has_many :special_developers, through: :special_contracts` over STI subclasses.
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_with_nested_association() {
    // `author_favorites_with_scope`: a class on the relation and a scope lambda.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record() {
    // `Club.joins(:memberships).preload(:membership)`: `has_one :membership` is a lambda
    // on the `memberships` table (`type`), an STI subclass.
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_ordered_has_many_through() {
    // `has_many :posts, -> { order("posts.id DESC") }, through: :readers`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_singleton_has_many_through() {
    // Classes built at run time (`make_model`, `anonymous_class:`): a model is a type.
    if gap("anonymous-model") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_pk_is_not_required_for_join() {
    // `Post.includes(:categories)` is `has_and_belongs_to_many`.
    if gap("relation-habtm") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_composite_primary_key_join_table() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_belongs_to_with_dependent_destroy() {
    // `has_many :jobs, through: :references, dependent: :destroy`: the through option
    // `dependent` removes the join rows of the jobs.
    if gap("through-dependent") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_belongs_to_with_dependent_delete_all() {
    if gap("through-dependent") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_count_with_include_should_alias_join_table() {
    // `people(:michael).posts.includes(:readers).count`: the count of the through posts.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1, &tx).await.unwrap();
    check("L890", &michael.related(Person::posts).count(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_inner_join_with_quoted_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1, &tx).await.unwrap();
    check("L894", &michael.related(Person::jobs).count(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1, &tx).await.unwrap();
    check_unordered("L898", &michael.related(Person::posts).ids(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_has_many_through_with_conditions_should_not_preload() {
    // `misc_tag_ids` over `has_many :misc_tags, -> { where tags: { name: "Misc" } }`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_loaded_associations() {
    // A loaded association is read from the row: the accessor sends no statement.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1, &tx).await.unwrap();
    let people = Person::query().filter(Person::id.eq(michael.id)).with(Person::posts).all(&tx).await.unwrap();
    let (_, sql) = capture(async {
        let first: Vec<_> = people[0].posts().iter().map(|post| post.id).collect();
        let second: Vec<_> = people[0].posts().iter().map(|post| post.id).collect();
        (first, second)
    })
    .await;
    check("L911", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_unloaded_associations_does_not_load_them() {
    // `ids` reads the keys and loads nothing on the owner.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::find(1, &tx).await.unwrap();
    check_unordered("L920", &person.related(Person::posts).ids(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_belongs_to_association_where_the_association_doesnt_exist() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::new().title("TITLE").body("BODY").create(&tx).await.unwrap();
    check("L944", &relation("AuthorFavorite", &post.related(Post::author_favorites).all(&tx).await));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_belongs_to_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2, &tx).await.unwrap();
    let post = Post::new().author_id(mary.id).title("TITLE").body("BODY").create(&tx).await.unwrap();
    for favorite in 1..=3 {
        AuthorFavorite::new().author_id(mary.id).favorite_author_id(favorite).create(&tx).await.unwrap();
    }
    let favorites = post.related(Post::author_favorites).order_by(AuthorFavorite::id).all(&tx).await;
    check("L953", &relation("AuthorFavorite", &favorites));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_with_nonstandard_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let blackbeard = Owner::find(1, &tx).await.unwrap();
    check("L962", &blackbeard.related(Owner::toys).count(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_find_on_has_many_association_collection_with_include_and_conditions() {
    // `posts_with_no_comments`: `includes(:comments).where("comments.id is null")`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_has_one_reflection() {
    // `has_many :very_special_comments, through: :posts`: `VerySpecialComment` is STI.
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_to_self() {
    // `agents_of_agents` visits `people` three times along one chain.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_with_nonstandard_primary_key_on_belongs_to() {
    // `belongs_to :named_category, primary_key: :name`.
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2, &tx).await.unwrap();
    // `Category.create!(author_ids: [..])` writes the join row.
    let category = Category::new().name("Primary").create(&tx).await.unwrap();
    Categorization::new().author_id(mary.id).category_id(category.id).create(&tx).await.unwrap();
    let exists = category.related(Category::authors).filter(Author::id.eq(mary.id)).exists(&tx).await;
    check("L1012", &exists);
    let reloaded = Category::find(category.id, &tx).await.unwrap();
    let exists = reloaded.related(Category::authors).filter(Author::id.eq(mary.id)).exists(&tx).await;
    check("L1013", &exists);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_getter_with_string_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = Book::find(1, &tx).await.unwrap();
    let nicks = awdr.related(Book::subscribers).ids(&tx).await;
    check("L1026", &nicks.as_ref().ok().map(Vec::len));
    check_unordered("L1027", &nicks);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_can_update_through_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1, &tx).await.unwrap();
    let post = michael.related(Person::posts).first(&tx).await.unwrap().unwrap();
    check("L1108", &post.change().title("Can write").update(&tx).await.is_ok());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_source_scope() {
    // `source: :lazy_reader` with a scope lambda on the source and `becomes(LazyReader)`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_includes() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_through_scope_with_joins() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_duplicated_has_many_through_with_through_scope_with_joins() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_rewhere() {
    // `has_many :tags, -> { rewhere(..) }, through: :taggings` on an STI `TaggedPost`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_polymorphic_with_primary_key_option() {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_primary_key_option() {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_joining_has_many_through_with_distinct() {
    // `has_many :unique_categorized_posts, -> { distinct }, through: :categorizations`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_joining_has_many_through_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sti = Categorization::find(2, &tx).await.unwrap();
    let posts = Post::query()
        .join(Post::author_categorizations)
        .filter(Categorization::id.eq(sti.id))
        .order_by(Post::id)
        .all(&tx)
        .await;
    check("L1198", &relation("Post", &posts));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_has_many_through_belongs_to_ids_with_conditions() {
    // `categories_like_general`: `-> { where(name: "General") }`.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_collection_singular_ids_on_has_many_through_with_conditions_and_include() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_count_has_many_through_with_named_scope() {
    // `Category.general` is a finder on the target: `where(name: "General")`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2, &tx).await.unwrap();
    check("L1216", &mary.related(Author::categories).count(&tx).await);
    let general = mary.related(Author::categories).filter(Category::name.eq("General")).count(&tx).await;
    check("L1217", &general);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_primary_key_option_on_source() {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preloading_empty_through_with_polymorphic_source_association() {
    // `Owner.includes(pets: :persons)`: `persons` goes through `pets` and `treasures`
    // to a polymorphic `looter`, a nested through.
    if gap("nested-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_explicitly_joining_join_table() {
    // `owner.toys.with_pet`: the rows carry `created_at`/`updated_at` stamped by the
    // fixture loader, which are volatile values.
    if gap("timestamp-volatile") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_obeys_order_on_through_association() {
    // `has_many :pets, -> { order "pets.name desc" }` is the scope of the through link.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_associations_sum_on_columns() {
    // The one join chain `readers` / `posts` visits `readers` twice (`joins(:readers).joins(:posts)`).
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_includes_in_through_association_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_has_joined_same_table_with_parent_relation() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_left_joined_same_table_with_through_table() {
    // `authors(:mary).comments.left_joins(:post)`: `posts` is the through table and the
    // joined table.
    if gap("through-alias") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_should_respect_table_alias() {
    // `has_many :family_members, -> { where(token: nil) }, through: :family_trees` over `users`
    // twice.
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_post_has_many_tags_through_association_with_composite_query_constraints() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_tags_has_manu_posts_through_association_with_composite_query_constraints() {
    if gap("persistence-composite-key") {
        return;
    }
}
