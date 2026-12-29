pub mod deploy_paused {
    use loco_rs::{
        notifications::{Channel, Message},
        prelude::*,
    };

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct DeployPaused {
        pub project: String,
        pub project_pid: String,
        pub by: String,
        pub reason: String,
    }

    impl Notifier for DeployPaused {
        fn message(&self) -> Message {
            Message::new(&self.reason)
        }

        fn channels(&self, _ctx: &AppContext) -> Vec<Channel> {
            vec![Channel::slack()]
        }
    }
}
