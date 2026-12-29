pub mod hello {
    use axum::Router;
    use loco_rs::prelude::*;

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct HelloHeader {
        pub enable: bool,
    }

    impl loco_rs::controller::middleware::MiddlewareLayer for HelloHeader {
        fn name(&self) -> &'static str {
            "hello"
        }

        fn config(&self) -> serde_json::Result<serde_json::Value> {
            serde_json::to_value(self)
        }

        fn apply(&self, app: Router<AppContext>) -> Result<Router<AppContext>> {
            Ok(app)
        }
    }
}
