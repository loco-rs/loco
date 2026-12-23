//! The steps of the how-to "Rotate encryption keys", on an app with real
//! credentials files.
//!
//! An app reads its keys once, when it boots, so every step is a process of
//! its own: the test runs itself again with `STEP` set.

use std::{path::Path, process::Command};

use loco_rs::{
    boot::run_task,
    credentials::CredentialFiles,
    task::{Task, TaskInfo, Tasks, Vars},
};

use super::*;

const STEP: &str = "LOCO_TEST_ROTATION_STEP";
const FOLDER: &str = "LOCO_TEST_ROTATION_FOLDER";

#[model(table_name = "patients")]
pub struct Patient {
    pub id: Id<Patient>,
    #[encrypts]
    pub ssn: String,
    #[encrypts(deterministic, downcase)]
    pub email: Option<String>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct CreatePatients;
impl Change for CreatePatients {
    fn change(&self, s: &mut Schema) {
        s.create_table("patients", |t| {
            t.id();
            t.text("ssn");
            t.text("email").null();
            t.soft_delete();
            t.timestamps();
        });
    }
}

/// The task as the how-to gives it.
struct ReencryptPatients;
impl Task for ReencryptPatients {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "reencrypt_patients".to_string(),
            detail: "Encrypt every patient again with the current key".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &Vars) -> Result<()> {
        let ids = Patient::unscoped().with_deleted().ids().await?;
        for id in &ids {
            ctx.db
                .transaction(async |_tx| {
                    // Read under a lock, so a change the app makes meanwhile is not lost.
                    let patient = Patient::unscoped()
                        .with_deleted()
                        .filter(Patient::id.eq(*id))
                        .lock()
                        .first()
                        .await?;
                    if let Some(patient) = patient {
                        patient.encrypt().await?;
                    }
                    Ok::<_, Error>(())
                })
                .await?;
        }
        println!("encrypted {} patients again", ids.len());
        Ok(())
    }
}

struct RotationApp;

impl Hooks for RotationApp {
    fn app_name() -> &'static str {
        "rotation"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(_routes: &mut RouteSet) {}

    fn tasks(tasks: &mut Tasks) {
        tasks.register(ReencryptPatients);
    }

    fn jobs(_jobs: &mut loco_rs::jobs::Jobs) {}

    fn migrations() -> loco_orm::migrate::Migrations {
        Migrations::new().add(20_240_101_000_001, "create_patients", CreatePatients)
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        Ok(())
    }
}

fn save_keys(folder: &Path, primary: &str) {
    let files = CredentialFiles::new(folder, "test");
    files.ensure_key().unwrap();
    files
        .write(&format!(
            "active_record_encryption:\n  primary_key: {primary}\n  deterministic_key: same\n  \
             key_derivation_salt: salt\n"
        ))
        .unwrap();
}

/// Runs one step in an app that has just started. Whether it passed, and its output.
fn run(folder: &Path, step: &str) -> (bool, String) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "key_rotation::a_primary_key_is_rotated_on_a_running_app",
            "--exact",
            "--nocapture",
        ])
        .env(STEP, step)
        .env(FOLDER, folder)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // Not a filter that matched nothing.
    assert!(text.contains("running 1 test"), "{step}: {text}");
    (out.status.success(), text)
}

fn pass(folder: &Path, step: &str) {
    let (passed, text) = run(folder, step);
    assert!(passed, "{step}: {text}");
}

#[tokio::test]
async fn a_primary_key_is_rotated_on_a_running_app() {
    if let Ok(name) = std::env::var(STEP) {
        return step(&name).await;
    }
    on_each_dialect(|test_db| async move {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let folder = tree.root.as_path();
        let mut config = serde_yaml::to_value(test_db.config()).unwrap();
        config.as_mapping_mut().unwrap().remove("credentials");
        std::fs::write(
            folder.join("test.yaml"),
            serde_yaml::to_string(&config).unwrap(),
        )
        .unwrap();

        // The app as it was, with one key.
        save_keys(folder, "old");
        pass(folder, "create ada");
        pass(folder, "create bob");

        // 1. Add the new key where it only decrypts. New rows still use the
        // old one, so a server that does not have the new key reads them.
        save_keys(folder, "[new, old]");
        pass(folder, "create cat");
        save_keys(folder, "old");
        pass(folder, "read ada bob cat");

        // 2. Move it to the end: it encrypts from now on, and old rows still open.
        save_keys(folder, "[old, new]");
        pass(folder, "read ada bob cat");
        pass(folder, "create dan");
        pass(folder, "delete bob");
        save_keys(folder, "new");
        pass(folder, "read dan");

        // Without the task, the old key cannot go yet.
        let (passed, text) = run(folder, "read ada");
        assert!(!passed, "{text}");
        assert!(text.contains("could not decrypt"), "{text}");
        let (passed, text) = run(folder, "reencrypt");
        assert!(!passed, "{text}");
        assert!(text.contains("could not decrypt"), "{text}");

        // 3. Encrypt the old rows again. Running it twice does no harm.
        save_keys(folder, "[old, new]");
        pass(folder, "reencrypt");
        pass(folder, "reencrypt");

        // 4. Remove the old key: everything reads, and the old key opens nothing.
        save_keys(folder, "new");
        pass(folder, "read ada bob cat dan");
        pass(folder, "reencrypt");
        save_keys(folder, "old");
        for name in ["ada", "bob", "cat", "dan"] {
            let (passed, text) = run(folder, &format!("read {name}"));
            assert!(!passed, "{name}: {text}");
        }

        test_db.drop_db().await;
    })
    .await;
}

/// One step, in the app booted from the config folder and its credentials.
async fn step(step: &str) {
    let folder = std::env::var(FOLDER).unwrap();
    let config = Config::from_folder(&Environment::Test, Path::new(&folder)).unwrap();
    let boot = RotationApp::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .unwrap();
    let ctx = boot.app_context;
    let mut words = step.split(' ');
    match words.next().unwrap() {
        "create" => {
            for name in words {
                Patient::new()
                    .set(Patient::ssn, format!("ssn of {name}"))
                    .set(Patient::email, format!("{name}@example.com"))
                    .create()
                    .on(&ctx.db)
                    .await
                    .unwrap();
            }
        }
        "delete" => {
            for name in words {
                let patient = Patient::find_by(Patient::email.eq(format!("{name}@example.com")))
                    .on(&ctx.db)
                    .await
                    .unwrap()
                    .unwrap();
                patient.delete().on(&ctx.db).await.unwrap();
            }
        }
        "read" => {
            for name in words {
                // The deterministic key stays, so the lookup works at every step.
                let patient = Patient::unscoped()
                    .with_deleted()
                    .filter(Patient::email.eq(format!("{name}@example.com")))
                    .first()
                    .on(&ctx.db)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(&*patient.ssn, format!("ssn of {name}"));
                // Rewriting a row is not a change to the patient; deleting one is.
                if patient.deleted_at.is_none() {
                    assert_eq!(patient.created_at, patient.updated_at);
                }
            }
        }
        "reencrypt" => run_task::<RotationApp>(
            &ctx,
            Some(&"reencrypt_patients".to_string()),
            &Vars::default(),
        )
        .await
        .unwrap(),
        other => panic!("no step {other}"),
    }
    ctx.db.close().await;
}
