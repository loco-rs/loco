use loco_rs::prelude::*;

pub struct CleanupSessions;

impl Task for CleanupSessions {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "cleanup_sessions".to_string(),
            detail: "Delete old sessions".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        Ok(())
    }
}
