//! `activemodel/test/cases/naming_test.rb`: 58 manifest rows.

use crate::support::sym;
use loco_orm::naming::ModelName;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(primary_key = none, model_name = "Post::TrackBack")]
struct TrackBack {
    title: Option<String>,
}

#[model(primary_key = none, model_name = "Post::NamedTrackBack")]
struct NamedTrackBack {
    title: Option<String>,
}

impl TrackBack {
    /// `Post::TrackBack#to_model` answers another model.
    fn to_model(&self) -> NamedTrackBack {
        NamedTrackBack { title: None }
    }
}

/// `Blog.use_relative_model_naming?` is true.
#[model(primary_key = none, model_name = blog_post)]
struct BlogPost {
    title: Option<String>,
}

fn blog_post() -> ModelName {
    ModelName::in_namespace("Blog::Post", "Blog")
}

#[model(primary_key = none)]
struct Contact {
    name: Option<String>,
}

#[model(primary_key = none)]
struct Sheep {
    name: Option<String>,
}

fn contact() -> Contact {
    Contact { name: None }
}

/// The name of a record's model: `ActiveModel::Naming` takes a record or a class.
fn name_of<M: Model>(_record: &M) -> ModelName {
    M::model_name()
}

fn track_back() -> ModelName {
    ModelName::new("Post::TrackBack")
}

fn article() -> ModelName {
    ModelName::new("Article")
}

/// The `cs` rules of the Ruby test: `inflect.plural(/(e)l$/i, '\1lé')`.
fn uzivatel() -> ModelName {
    let plural = |word: &str| {
        word.strip_suffix("el")
            .map_or(word.to_owned(), |stem| format!("{stem}elé"))
    };
    ModelName::with_inflections("Uzivatel", None, plural, str::to_owned)
}

fn whole(name: &ModelName) -> Value {
    json!({ "__model_name": {
        "name": name.name,
        "singular": name.singular,
        "plural": name.plural,
        "element": name.element,
        "collection": name.collection,
        "singular_route_key": name.singular_route_key,
        "route_key": name.route_key,
        "param_key": name.param_key,
        "i18n_key": name.i18n_key,
    }})
}

#[tokio::test]
async fn am__naming__test_singular() {
    let _cx = Cx::active_model().await;
    check("L15", &track_back().singular);
}

#[tokio::test]
async fn am__naming__test_plural() {
    let _cx = Cx::active_model().await;
    check("L19", &track_back().plural);
}

#[tokio::test]
async fn am__naming__test_element() {
    let _cx = Cx::active_model().await;
    check("L23", &track_back().element);
}

#[tokio::test]
async fn am__naming__test_collection() {
    let _cx = Cx::active_model().await;
    check("L27", &track_back().collection);
}

#[tokio::test]
async fn am__naming__test_human() {
    let _cx = Cx::active_model().await;
    check("L31", &track_back().human);
}

#[tokio::test]
async fn am__naming__test_route_key() {
    let _cx = Cx::active_model().await;
    check("L35", &track_back().route_key);
}

#[tokio::test]
async fn am__naming__test_param_key() {
    let _cx = Cx::active_model().await;
    check("L39", &track_back().param_key);
}

#[tokio::test]
async fn am__naming__test_i18n_key() {
    let _cx = Cx::active_model().await;
    check("L43", &sym(&track_back().i18n_key));
}

#[tokio::test]
async fn am__naming__test_uncountable() {
    let _cx = Cx::active_model().await;
    check("L47", &track_back().uncountable);
}

#[tokio::test]
async fn am__naming__test_singular_2() {
    let _cx = Cx::active_model().await;
    check("L57", &blog_post().singular);
}

#[tokio::test]
async fn am__naming__test_plural_2() {
    let _cx = Cx::active_model().await;
    check("L61", &blog_post().plural);
}

#[tokio::test]
async fn am__naming__test_element_2() {
    let _cx = Cx::active_model().await;
    check("L65", &blog_post().element);
}

#[tokio::test]
async fn am__naming__test_collection_2() {
    let _cx = Cx::active_model().await;
    check("L69", &blog_post().collection);
}

#[tokio::test]
async fn am__naming__test_human_2() {
    let _cx = Cx::active_model().await;
    check("L73", &blog_post().human);
}

#[tokio::test]
async fn am__naming__test_route_key_2() {
    let _cx = Cx::active_model().await;
    check("L77", &blog_post().route_key);
}

#[tokio::test]
async fn am__naming__test_param_key_2() {
    let _cx = Cx::active_model().await;
    check("L81", &blog_post().param_key);
}

#[tokio::test]
async fn am__naming__test_i18n_key_2() {
    let _cx = Cx::active_model().await;
    check("L85", &sym(&blog_post().i18n_key));
}

#[tokio::test]
async fn am__naming__test_singular_3() {
    let _cx = Cx::active_model().await;
    check("L95", &ModelName::new("Blog::Post").singular);
}

#[tokio::test]
async fn am__naming__test_plural_3() {
    let _cx = Cx::active_model().await;
    check("L99", &ModelName::new("Blog::Post").plural);
}

#[tokio::test]
async fn am__naming__test_element_3() {
    let _cx = Cx::active_model().await;
    check("L103", &ModelName::new("Blog::Post").element);
}

#[tokio::test]
async fn am__naming__test_collection_3() {
    let _cx = Cx::active_model().await;
    check("L107", &ModelName::new("Blog::Post").collection);
}

#[tokio::test]
async fn am__naming__test_human_3() {
    let _cx = Cx::active_model().await;
    check("L111", &ModelName::new("Blog::Post").human);
}

#[tokio::test]
async fn am__naming__test_route_key_3() {
    let _cx = Cx::active_model().await;
    check("L115", &ModelName::new("Blog::Post").route_key);
}

#[tokio::test]
async fn am__naming__test_param_key_3() {
    let _cx = Cx::active_model().await;
    check("L119", &ModelName::new("Blog::Post").param_key);
}

#[tokio::test]
async fn am__naming__test_i18n_key_3() {
    let _cx = Cx::active_model().await;
    check("L123", &sym(&ModelName::new("Blog::Post").i18n_key));
}

#[tokio::test]
async fn am__naming__test_singular_4() {
    let _cx = Cx::active_model().await;
    check("L133", &article().singular);
}

#[tokio::test]
async fn am__naming__test_plural_4() {
    let _cx = Cx::active_model().await;
    check("L137", &article().plural);
}

#[tokio::test]
async fn am__naming__test_element_4() {
    let _cx = Cx::active_model().await;
    check("L141", &article().element);
}

#[tokio::test]
async fn am__naming__test_collection_4() {
    let _cx = Cx::active_model().await;
    check("L145", &article().collection);
}

#[tokio::test]
async fn am__naming__test_human_4() {
    let _cx = Cx::active_model().await;
    check("L149", &article().human);
}

#[tokio::test]
async fn am__naming__test_route_key_4() {
    let _cx = Cx::active_model().await;
    check("L153", &article().route_key);
}

#[tokio::test]
async fn am__naming__test_param_key_4() {
    let _cx = Cx::active_model().await;
    check("L157", &article().param_key);
}

#[tokio::test]
async fn am__naming__test_i18n_key_4() {
    let _cx = Cx::active_model().await;
    check("L161", &sym(&article().i18n_key));
}

#[tokio::test]
async fn am__naming__test_singular_5() {
    let _cx = Cx::active_model().await;
    check("L175", &uzivatel().singular);
}

#[tokio::test]
async fn am__naming__test_plural_5() {
    let _cx = Cx::active_model().await;
    check("L179", &uzivatel().plural);
}

#[tokio::test]
async fn am__naming__test_singular_6() {
    let _cx = Cx::active_model().await;
    check("L189", &BlogPost::model_name().singular);
}

#[tokio::test]
async fn am__naming__test_plural_6() {
    let _cx = Cx::active_model().await;
    check("L193", &BlogPost::model_name().plural);
}

#[tokio::test]
async fn am__naming__test_element_5() {
    let _cx = Cx::active_model().await;
    check("L197", &BlogPost::model_name().element);
}

#[tokio::test]
async fn am__naming__test_collection_5() {
    let _cx = Cx::active_model().await;
    check("L201", &BlogPost::model_name().collection);
}

#[tokio::test]
async fn am__naming__test_human_5() {
    let _cx = Cx::active_model().await;
    check("L205", &BlogPost::model_name().human);
}

#[tokio::test]
async fn am__naming__test_route_key_5() {
    let _cx = Cx::active_model().await;
    check("L209", &BlogPost::model_name().route_key);
}

#[tokio::test]
async fn am__naming__test_param_key_5() {
    let _cx = Cx::active_model().await;
    check("L213", &BlogPost::model_name().param_key);
}

#[tokio::test]
async fn am__naming__test_i18n_key_5() {
    let _cx = Cx::active_model().await;
    check("L217", &sym(&BlogPost::model_name().i18n_key));
}

#[tokio::test]
async fn am__naming__test_to_model_called_on_record() {
    let _cx = Cx::active_model().await;
    let record = TrackBack { title: None };
    check("L234", &name_of(&record.to_model()).plural);
}

#[tokio::test]
async fn am__naming__test_singular_7() {
    let _cx = Cx::active_model().await;
    check("L238", &name_of(&contact()).singular);
}

#[tokio::test]
async fn am__naming__test_singular_for_class() {
    let _cx = Cx::active_model().await;
    check("L242", &Contact::model_name().singular);
}

#[tokio::test]
async fn am__naming__test_plural_7() {
    let _cx = Cx::active_model().await;
    check("L246", &name_of(&contact()).plural);
}

#[tokio::test]
async fn am__naming__test_plural_for_class() {
    let _cx = Cx::active_model().await;
    check("L250", &Contact::model_name().plural);
}

#[tokio::test]
async fn am__naming__test_route_key_6() {
    let _cx = Cx::active_model().await;
    let name = name_of(&contact());
    check("L254", &name.route_key);
    check("L255", &name.singular_route_key);
}

#[tokio::test]
async fn am__naming__test_route_key_for_class() {
    let _cx = Cx::active_model().await;
    let name = Contact::model_name();
    check("L259", &name.route_key);
    check("L260", &name.singular_route_key);
}

#[tokio::test]
async fn am__naming__test_param_key_6() {
    let _cx = Cx::active_model().await;
    check("L264", &name_of(&contact()).param_key);
}

#[tokio::test]
async fn am__naming__test_param_key_for_class() {
    let _cx = Cx::active_model().await;
    check("L268", &Contact::model_name().param_key);
}

#[tokio::test]
async fn am__naming__test_uncountable_2() {
    let _cx = Cx::active_model().await;
    check("L272", &Sheep::model_name().uncountable);
    check("L273", &Contact::model_name().uncountable);
}

#[tokio::test]
async fn am__naming__test_uncountable_route_key() {
    let _cx = Cx::active_model().await;
    check("L277", &Sheep::model_name().singular_route_key);
    check("L278", &Sheep::model_name().route_key);
}

#[tokio::test]
async fn am__naming__test_anonymous_class_with_name_argument() {
    let _cx = Cx::active_model().await;
    check("L296", &whole(&ModelName::new("Anonymous")));
}

#[tokio::test]
async fn am__naming__test_model_name() {
    let _cx = Cx::active_model().await;
    check("L302", &whole(&name_of(&BlogPost { title: None })));
}

#[tokio::test]
async fn am__naming__test_overriding_accessors_keys() {
    let _cx = Cx::active_model().await;
    let name = ModelName {
        singular: "singular".into(),
        plural: "plural".into(),
        element: "element".into(),
        collection: "collection".into(),
        singular_route_key: "singular_route_key".into(),
        route_key: "route_key".into(),
        param_key: "param_key".into(),
        i18n_key: "i18n_key".into(),
        name: "name".into(),
        ..track_back()
    };
    check("L320", &sym(&name.singular));
    check("L321", &sym(&name.plural));
    check("L322", &sym(&name.element));
    check("L323", &sym(&name.collection));
    check("L324", &sym(&name.singular_route_key));
    check("L325", &sym(&name.route_key));
    check("L326", &sym(&name.param_key));
    check("L327", &sym(&name.i18n_key));
    check("L328", &sym(&name.name));
}
