#[cfg(feature = "with-db")]
use chrono::{Duration, Utc};
#[cfg(feature = "with-db")]
use std::path::{Path, PathBuf};

#[cfg(feature = "with-db")]
pub const MIGRATION_SRC_LIB: &str = r"loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_users,
    // inject-above (do not remove this comment)
);
";

pub const APP_ROUTS: &str = r"
impl Hooks for App {
    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes() // controller routes below
            .add_route(controllers::auth::routes())
        }
    }
";

pub const APP_TASK: &str = r"
impl Hooks for App {
    #[allow(unused_variables)]
    fn register_tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
    }
";

pub const APP_WORKER: &str = r"
async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
    queue.register(DownloadWorker::build(ctx)).await?;
        Ok(())
    }
";

/// A minimal `frontend/src/routes.tsx` fixture mirroring the shape of
/// `examples/reference_spa/frontend/src/routes.tsx`, but carrying the
/// `// scaffold:imports` / `// scaffold:routes` anchor comments the Api
/// scaffold's `frontend_list.t` injects into. The once-per-app base
/// `routes.tsx` (workstream 2c) must ship these two markers for real apps.
#[cfg(feature = "with-db")]
pub const ROUTES_TSX_FIXTURE: &str = r"import { createBrowserRouter } from 'react-router'
import { App } from './App'
import { Login } from './auth/Login'
import { RequireAuth } from './auth/RequireAuth'
import { Home } from './pages/Home'
// scaffold:imports

export const router = createBrowserRouter([
  {
    path: '/',
    element: <App />,
    children: [
      { index: true, element: <Home /> },
      { path: 'login', element: <Login /> },
      {
        element: <RequireAuth />,
        children: [
          // scaffold:routes
        ],
      },
    ],
  },
])
";

#[cfg(feature = "with-db")]
pub fn guess_file_by_time(path: &Path, file_format: &str, max_attempts: u32) -> Option<PathBuf> {
    let now = Utc::now();

    for seconds_to_subtract in 0..=max_attempts {
        let guessed_time = now - Duration::seconds(i64::from(seconds_to_subtract));
        let formatted_time = guessed_time.format("%Y%m%d_%H%M%S").to_string();
        let file_name = file_format.replace("{TIME}", &formatted_time);

        let file_path = path.join(file_name);
        if file_path.exists() {
            return Some(file_path);
        }
    }

    None
}

/// A minimal `frontend/src/pages/Home.tsx` fixture carrying the
/// `scaffold:nav` anchor the Api scaffold's `frontend_list.t` injects into.
#[cfg(feature = "with-db")]
pub const HOME_TSX_FIXTURE: &str = r"import { Link } from 'react-router'

export function Home() {
  return (
    <div>
      <h1>Welcome to Loco</h1>
      <nav>
        <ul>
          {/* scaffold:nav */}
        </ul>
      </nav>
    </div>
  )
}
";
