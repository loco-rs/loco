use super::prepare_data;
use saas::app::App;
use loco_rs::testing::prelude::*;

const FORM: &[(&str, &str)] = &[
    ("title", "sample"),
    ("content", "sample"),
];

#[tokio::test]
async fn the_pages_render() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    for (path, text) in [
        ("/posts", "Posts"),
        ("/posts/new", "New post"),
    ] {
        let res = app.request.get(path).await;
        res.assert_status_ok();
        assert!(res.text().contains(text), "{path}");
    }
    Ok(())
}

#[tokio::test]
async fn requires_a_sign_in() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app
        .request
        .get("/posts")
        .add_header("accept", "text/html")
        .await;

    res.assert_status_see_other();
    let to = res.header("location").to_str().unwrap().to_string();
    assert!(to.starts_with("/session/new"), "{to}");
    Ok(())
}

#[tokio::test]
async fn missing_row_is_not_found() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let res = app.request.get("/posts/999999").await;

    res.assert_status_not_found();
    Ok(())
}

#[tokio::test]
async fn create_show_update_and_remove() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let created = app.request.post("/posts").form(FORM).await;
    created.assert_status(StatusCode::SEE_OTHER);
    let path = created.header("location").to_str().unwrap().to_string();

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    let edit = app.request.get(&format!("{path}/edit")).await;
    let edit = edit.text();
    assert!(edit.contains("Edit post"));
    for (name, _) in FORM {
        assert!(edit.contains(&format!("name=\"{name}\"")), "no `{name}` in the form");
    }

    let updated = app.request.patch(&path).form(FORM).await;
    updated.assert_status_see_other();
    assert_eq!(updated.header("location"), path.as_str());
    let removed = app.request.delete(&path).await;
    removed.assert_status_see_other();
    assert_eq!(removed.header("location"), "/posts");
    let gone = app.request.get(&path).await;
    gone.assert_status_not_found();
    Ok(())
}

