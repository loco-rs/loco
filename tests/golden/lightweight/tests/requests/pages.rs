use lightweight::app::App;
use loco_rs::testing::prelude::*;
use serial_test::serial;

#[tokio::test]
#[serial]
async fn can_get_pages() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/api/pages").await;
        assert_eq!(res.status_code(), 200);

        // you can assert content like this:
        // assert_eq!(res.text(), "content");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn can_call_home() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/api/pages/home").await;
        assert_eq!(res.status_code(), 200);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn can_call_about() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/api/pages/about").await;
        assert_eq!(res.status_code(), 200);
    })
    .await;
}

