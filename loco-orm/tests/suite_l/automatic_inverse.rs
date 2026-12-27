//! The inverse of a relation that names none is looked up as Rails does (`automatic_inverse_of`):
//! by the source model's name, over the same foreign key.

use loco_orm::prelude::*;
use loco_orm::{has_inverse, inverse_of};

#[model(table_name = "ai_cars", primary_key = (make, name))]
#[has_many(car_reviews: AiCarReview, foreign_key = (car_make, car_name))]
#[has_many(silent: AiCarReview, foreign_key = (car_make, car_name), inverse_of = false)]
#[has_many(swapped: AiCarReview, foreign_key = (car_name, car_make))]
pub struct AiCar {
    pub make: String,
    pub name: String,
}

#[model(table_name = "ai_car_reviews")]
#[belongs_to(ai_car: AiCar, foreign_key = (car_make, car_name))]
pub struct AiCarReview {
    pub id: Id<AiCarReview>,
    pub car_make: String,
    pub car_name: String,
}

#[model(table_name = "ai_posts")]
#[has_many(ai_comments: AiComment)]
#[has_many(by_key: AiComment, foreign_key = ai_post_id)]
#[has_many(short: AiComment, scope = |q| q.filter(AiComment::body.eq("x")))]
#[has_one(ai_profile: AiProfile)]
#[has_many(ai_scopeds: AiScoped)]
#[has_many(ai_others: AiOther)]
pub struct AiPost {
    pub id: Id<AiPost>,
}

#[model(table_name = "ai_comments")]
#[belongs_to(ai_post: AiPost)]
pub struct AiComment {
    pub id: Id<AiComment>,
    pub ai_post_id: Id<AiPost>,
    pub body: String,
}

#[model(table_name = "ai_profiles")]
#[belongs_to(ai_post: AiPost)]
pub struct AiProfile {
    pub id: Id<AiProfile>,
    pub ai_post_id: Id<AiPost>,
}

/// Its `belongs_to` has a scope, which could leave the owner out.
#[model(table_name = "ai_scopeds")]
#[belongs_to(ai_post: AiPost, scope = |q| q.filter(AiPost::id.gt(Id::new(1))))]
pub struct AiScoped {
    pub id: Id<AiScoped>,
    pub ai_post_id: Id<AiPost>,
}

/// Its `belongs_to` has another name.
#[model(table_name = "ai_others")]
#[belongs_to(owner: AiPost, foreign_key = ai_post_id)]
pub struct AiOther {
    pub id: Id<AiOther>,
    pub ai_post_id: Id<AiPost>,
}

#[test]
fn a_composite_key_has_its_inverse() {
    let inverse = inverse_of(AiCar::car_reviews).unwrap();
    assert_eq!((inverse.model, inverse.name), ("AiCarReview", "ai_car"));
    assert!(!has_inverse(AiCar::silent));
    assert!(!has_inverse(AiCar::swapped));
    // Rails looks for `ai_car_review`, not the plural, unless
    // `automatically_invert_plural_associations` is on.
    assert!(!has_inverse(AiCarReview::ai_car));
}

#[test]
fn a_single_key_has_its_inverse_unless_the_declaration_hides_it() {
    assert_eq!(inverse_of(AiPost::ai_comments).unwrap().name, "ai_post");
    assert_eq!(inverse_of(AiPost::short).unwrap().name, "ai_post");
    assert_eq!(inverse_of(AiPost::ai_profile).unwrap().name, "ai_post");
    assert_eq!(inverse_of(AiProfile::ai_post).unwrap().name, "ai_profile");
    assert!(!has_inverse(AiPost::by_key));
    assert!(!has_inverse(AiPost::ai_scopeds));
    assert!(!has_inverse(AiPost::ai_others));
    assert!(!has_inverse(AiComment::ai_post));
}
