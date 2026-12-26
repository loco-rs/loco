use loco_rs::prelude::*;

pub struct OAuth;

#[async_trait]
impl OAuthHandler for OAuth {
    async fn on_sign_in(_ctx: &AppContext, identity: &Identity) -> Result<SignIn> {
        Ok(SignIn::new(identity.uid.clone()))
    }
}

pub async fn github_app_setup() -> Result<Response> {
    format::empty()
}
