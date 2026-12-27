use loco_rs::task::Tasks;

struct NotATask;

fn main() {
    let mut tasks = Tasks::default();
    tasks.register(NotATask);
}
