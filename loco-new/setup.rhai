// =====================
// Base Files
// =====================
// Copy core project structure files and directories that are fundamental
// to the Rust environment, GitHub actions, and formatting settings.

gen.copy_template(".github/workflows/ci.yaml.t");     // Actions ci template
gen.copy_files([".gitignore", ".rustfmt.toml", "clippy.toml", "README.md", "AGENTS.md", "rust-analyzer.toml"]);
gen.copy_template(".env.example.t");                // The env vars production.yaml needs

// The `loco` agent skill: doctrine, the generated API index, and task recipes.
// Kept in sync with the repo's `skills/loco/` by `cargo xtask agent-skill` —
// never edit the copy under `base_template/` directly.
// Shipped twice from the one source tree: Claude Code reads `.claude/skills/`,
// while Zed, Cursor and other Agent Skills clients read `.agents/skills/`.
gen.copy_dir(".claude");
gen.copy_dir_to(".claude/skills", ".agents/skills");
// `cargo loco skills` rewrites `app.md` and `cli.md` from the compiled app; these
// are what it writes for an app nobody has changed yet.
for dir in [".claude/skills/loco", ".agents/skills/loco"] {
  gen.copy_template_to("skills/app.md.t", dir + "/app.md");
  if !db {
    // Without a database there are no console commands, and no `db` commands
    // unless the queue is in one.
    gen.copy_template_to("skills/cli.md.t", dir + "/cli.md");
  }
}

gen.copy_template_dir(".cargo");

// =====================
// Deployment
// =====================
gen.copy_template("Dockerfile.t");                  // Production image
gen.copy_file(".dockerignore");
gen.copy_template("bin/docker-entrypoint.t");       // Prepares the database, starts the app
if settings.kamal {
  gen.copy_template("config/deploy.yml.t");         // Kamal deployment
  gen.copy_template(".kamal/secrets.t");
}

// =====================
// Core Source Files
// =====================
gen.copy_template("src/controllers/mod.rs.t");      // Main controller module template
gen.copy_template("src/views/mod.rs.t");            // Main views module template
gen.copy_template("src/tasks/mod.rs.t");            // Main tasks module template
gen.copy_template("src/initializers/mod.rs.t");     // initializer module
gen.copy_template("src/data/mod.rs.t");             // data loaders module


// Main application and library templates
gen.copy_template("src/app.rs.t");                  // App root file
gen.copy_template("src/lib.rs.t");                  // Library entry file
gen.copy_template("src/routes.rs.t");               // Every route, drawn in one place
gen.copy_file("src/settings.rs");                  // Typed `settings:` block (AppSettings)
gen.copy_template("Cargo.toml.t");                  // Project’s cargo configuration

// bin
gen.copy_template("src/bin/main.rs.t");
if windows {
  gen.copy_template("src/bin/tool.rs.t");
}


// =====================
// Test Files
// =====================
// Generates and organizes tests modules and templates for different areas of the application.

gen.copy_template("tests/mod.rs.t");                // Main tests module template
gen.copy_template("tests/requests/mod.rs.t");       // HTTP requests tests module
gen.copy_template("tests/tasks/mod.rs.t");          // Tasks tests module


// =====================
// App Configuration
// =====================
gen.copy_template("config/development.yaml.t");     // Development config template
gen.copy_template("config/test.yaml.t");            // Test config template
gen.copy_template("config/production.yaml.t");      // Production config template

// =====================
// Database-Related Files
// =====================
if db {
    // loco-orm migrations live in the app crate: `src/migrations/mod.rs` lists them in order.
    gen.copy_template("src/migrations/mod.rs.t");                 // Migration list (`generate migration` appends here)

    // The JSON API's error shape (ApiError), next to the per-model views, in every
    // db app. `common.rs` is a template because `#[ts(export)]` must only
    // appear when there is a `frontend/` to export into.
    gen.copy_template("src/views/common.rs.t");

    gen.copy_template("src/models/mod.rs.t");            // Root module for the models

    // Test modules related to database models
    gen.copy_template("tests/models/mod.rs.t");                   // Models tests root module

    if (settings.auth) {
        // Tasks that manage the users `gen.authentication()` adds
        gen.copy_file("src/tasks/user_create.rs");
        gen.copy_file("src/tasks/user_delete.rs");

        // Fixtures and test setup for authentication
        gen.copy_dir("db/seeds");                                  // Rows `cargo loco db seed` loads

        // Test modules related to user models
        gen.copy_template("tests/tasks/user_create.rs.t");
        gen.copy_template("tests/tasks/user_delete.rs.t");

    }
   
   gen.copy_template("examples/playground.rs.t");                 // Example playground template with DB setup
}

// =====================
// Initializers Support
// =====================
if settings.initializers?.view_engine ?? false {
   gen.copy_file("src/initializers/view_engine.rs"); // Template for view engine initializer
}

let run_authentication = false;

// =====================
// Authentication Setup
// =====================
if settings.auth {
   // What `cargo loco generate authentication` writes: models, migration,
   // controllers, mailer, tests, and their wiring in `app.rs`. It reads the
   // files above to find out what kind of app this is, so it runs last.
   run_authentication = true;
} 

// The JSON home: `/api` without sign-in, and `/` without pages.
if !settings.auth || settings.asset == () {
   gen.copy_file("src/controllers/home.rs");        // Home controller
   gen.copy_file("src/views/home.rs");              // Home views
   gen.copy_template("tests/requests/home.rs.t");   // Home tests template
}

// =====================
// Mailer Setup
// =====================
if settings.mailer {
    gen.copy_dir("src/mailers");                    // Mailers directory, copied if enabled
}

// =====================
// Background Processing
// =====================
// Only with a background option: `lib.rs`, `app.rs` and `tests/mod.rs` declare
// and register the job under the same condition, so copying it without one
// leaves a job file nothing declares or registers.
if settings.background != () {
    gen.copy_template("src/jobs/mod.rs.t");      // Jobs directory
    gen.copy_file("tests/jobs/mod.rs");          // Jobs test directory
    gen.copy_template("tests/jobs/download_job.rs.t");
    gen.copy_file("src/jobs/download_job.rs");
}

// =====================
// Server side
// =====================
if settings.asset?.is_server_side ?? false {
    gen.copy_dir("assets");                        // Static assets directory
    gen.copy_dir("tests/views");                   // Server-side view rendering tests

    // Something has to actually serve the shipped template. Without these the
    // app has `assets/views/home/hello.html` and a test that renders it, but
    // no route pointing at it, so `/` is a 404 in a server-side app.
    gen.copy_file("src/controllers/page.rs");      // Root page controller
    gen.copy_template("tests/requests/page.rs.t"); // Request test for the root page
}

// =====================
// Client side
// =====================
if settings.asset?.is_client_side ?? false {
   gen.copy_dir("frontend");
   gen.create_file("frontend/dist/index.html", "this is a placeholder. please run your frontend build (npm build)");
}

// =====================
// Inertia
// =====================
if settings.asset?.is_inertia ?? false {
   gen.copy_dir_to("frontend_inertia", "frontend");    // React pages, one per `inertia.render(..)`
   gen.copy_template_to("inertia/types.ts.t", "frontend/src/types.ts"); // Types of the flash and the shared props
   gen.copy_template("src/controllers/greetings.rs.t"); // Root page: an Inertia page with a form
   if settings.auth {
       gen.copy_template("src/inertia.rs.t");          // Props every page gets: the signed-in user
   }
   gen.copy_template("tests/requests/greetings.rs.t"); // Request tests for the root page
}

// =====================
// Licences
// =====================
// The error pages (`assets/`) and the sign-in pages (`frontend/`) have text from
// Rails. `gen.authentication()` writes the same file for the rest of the sign-in.
if (settings.asset?.is_server_side ?? false) || (settings.asset?.is_client_side ?? false) {
   gen.copy_file("licenses/ruby-on-rails.txt");
}

if run_authentication {
   gen.authentication(settings.module_name);
}
