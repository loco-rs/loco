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

/// The generated text with its random secrets replaced, to compare it.
pub fn without_secrets(text: &str) -> String {
    regex::Regex::new(r"(development|test)-only-[A-Za-z0-9]{48}\b")
        .unwrap()
        .replace_all(text, "$1-only-RANDOM")
        .into_owned()
}

pub const ROUTES_RS: &str = r#"use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.get("/api", controllers::home::current);
}
"#;

pub const APP_TASK: &str = r"
impl Hooks for App {
    #[allow(unused_variables)]
    fn tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
    }
}
";

/// The part of `frontend/src/api/client.ts` a scaffold's pages use.
pub const CLIENT_TS_FIXTURE: &str = include_str!("../../src/frontend/client_errors.ts");
pub const PAGER_TS_FIXTURE: &str = include_str!("../../src/frontend/pager.ts");

/// A minimal `frontend/src/routes.tsx` fixture mirroring the shape of
/// `examples/reference_spa/frontend/src/routes.tsx`, but carrying the
/// `// scaffold:imports` / `// scaffold:routes` anchor comments the Api
/// scaffold's `frontend_list.t` injects into. The once-per-app base
/// `routes.tsx` must ship these two markers for real apps.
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
