use loco_rs::jobs::Jobs;

// Does not implement `Job`.
struct NotAJob;

fn register(jobs: &mut Jobs) {
    jobs.register::<NotAJob>();
}

fn main() {}
