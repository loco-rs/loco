use crate::models::user::User;
use loco_rs::{cli::output::say_args, prelude::*};

pub struct UserDelete;
impl Task for UserDelete {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:delete".to_string(),
            detail: "Delete a user by pid. Asks first unless --yes is given.\nUsage:\ncargo loco task user:delete pid:01H0... --yes".to_string(),
        }
    }
    async fn run(&self, _app_context: &AppContext, vars: &task::Vars) -> Result<()> {
        let Ok(input) = vars.cli_arg("pid") else {
            return Err(Error::string("pid is mandatory"));
        };
        let force_flag = vars
            .cli_arg("force")
            .is_ok_and(|v| v.trim().to_lowercase() == "true");

        let user_to_delete = User::find_by_pid(input).await?;

        say_args(format_args!(
            "User to delete:\nUsername: {}\nEmail: {}\nPID: {}",
            user_to_delete.name, user_to_delete.email, user_to_delete.pid
        ));

        if !force_flag {
            vars.confirm("Delete this user?").await?;
        }

        let user_name = user_to_delete.name.clone();
        let user_email = user_to_delete.email.clone();
        let user_pid = user_to_delete.pid;

        user_to_delete.destroy().await.map_err(|err| {
            tracing::error!(message = err.to_string(), "could not delete user");
            Error::string(&format!("Failed to delete user. err: {err}"))
        })?;
        say_args(format_args!("User deleted successfully!"));
        tracing::info!(
            pid = user_pid.to_string(),
            username = user_name,
            email = user_email,
            "User deleted"
        );

        Ok(())
    }
}
