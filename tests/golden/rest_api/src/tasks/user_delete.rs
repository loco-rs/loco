use loco_rs::prelude::*;

use crate::models::user::User;

pub struct UserDelete;

impl Task for UserDelete {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:delete".to_string(),
            detail: "Delete a user and end their sessions. Asks first unless force:true is given.\nUsage:\ncargo loco task user:delete email:user@example.com force:true".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let email = vars
            .cli_arg("email")
            .map_err(|_| Error::string("email is mandatory"))?;
        let force = vars.cli_arg("force").is_ok_and(|v| v.trim() == "true");
        let user = User::find_by_email(email).await?.or_404()?;

        if !force {
            println!(
                "Delete {} (id {})? Type 'yes' to confirm",
                user.email, user.id
            );
            // Read on a blocking thread: stdin blocks until the user types.
            let answer = tokio::task::spawn_blocking(|| {
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).map(|_| line)
            })
            .await
            .map_err(|err| Error::string(&err.to_string()))??;
            if answer.trim() != "yes" {
                println!("Nothing was deleted");
                return Ok(());
            }
        }
        user.destroy().await?;
        println!("User deleted");
        Ok(())
    }
}
