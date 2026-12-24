use loco_rs::{cli::output::say_args, prelude::*};

use crate::models::user::User;

pub struct UserCreate;

impl Task for UserCreate {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:create".to_string(),
            detail: "Create a user who can sign in.\nUsage:\ncargo loco task user:create email:user@example.com password:securepassword".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let email = vars
            .cli_arg("email")
            .map_err(|_| Error::string("email is mandatory"))?;
        let password = vars
            .cli_arg("password")
            .map_err(|_| Error::string("password is mandatory"))?;
        let user = User::register(email, password)
            .await
            .map_err(|err| Error::string(&format!("could not create the user: {err}")))?;
        say_args(format_args!("User {} created (id {})", user.email, user.id));
        Ok(())
    }
}
