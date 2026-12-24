use loco_rs::{cli::output::say_args, prelude::*};

use crate::models::user::User;

pub struct UserDelete;

impl Task for UserDelete {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:delete".to_string(),
            detail: "Delete a user and end their sessions. Asks first unless --yes is given.\nUsage:\ncargo loco task user:delete email:user@example.com --yes".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let email = vars
            .cli_arg("email")
            .map_err(|_| Error::string("email is mandatory"))?;
        let user = User::find_by_email(email).await?.or_404()?;

        if vars.cli_arg("force").ok() != Some("true") {
            vars.confirm(&format!("Delete {} (id {})?", user.email, user.id))
                .await?;
        }
        user.destroy().await?;
        say_args(format_args!("User deleted"));
        Ok(())
    }
}
