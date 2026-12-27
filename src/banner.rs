use crate::say::{log_line, say, writes_json_log};
use colored::Colorize;

use crate::boot::{BootResult, ServeParams};

pub const BANNER: &str = r"
                      ▄     ▀                     
                                 ▀  ▄             
                  ▄       ▀     ▄  ▄ ▄▀           
                                    ▄ ▀▄▄         
                        ▄     ▀    ▀  ▀▄▀█▄       
                                          ▀█▄     
▄▄▄▄▄▄▄  ▄▄▄▄▄▄▄▄▄   ▄▄▄▄▄▄▄▄▄▄▄ ▄▄▄▄▄▄▄▄▄ ▀▀█    
 ██████  █████   ███ █████   ███ █████   ███ ▀█   
 ██████  █████   ███ █████   ▀▀▀ █████   ███ ▄█▄  
 ██████  █████   ███ █████       █████   ███ ████▄
 ██████  █████   ███ █████   ▄▄▄ █████   ███ █████
 ██████  █████   ███  ████   ███ █████   ███ ████▀
   ▀▀▀██▄ ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀ ██▀  
       ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀    
                https://loco.rs
";

pub fn print_banner(boot_result: &BootResult, server_config: &ServeParams) {
    let ctx = &boot_result.app_context;
    if writes_json_log() {
        log_serving(boot_result, server_config);
        return;
    }
    say!("{BANNER}");
    let config = &ctx.config;

    say!("environment: {}", ctx.environment.to_string().green());

    #[cfg(loco_db)]
    {
        let mut database = Vec::new();
        if config.database.enable_logging {
            database.push("logging".green());
        }
        if config.database.auto_migrate {
            database.push("automigrate".yellow());
        }
        if config.database.dangerously_recreate {
            database.push("recreate".bright_red());
        }
        if config.database.dangerously_truncate {
            database.push("truncate".bright_red());
        }

        if !database.is_empty() {
            say!(
                "   database: {}",
                database
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    if config.logger.enable {
        say!("     logger: {}", config.logger.level.to_string().green());
    } else {
        say!("     logger: {}", "disabled".bright_red());
    }
    if cfg!(debug_assertions) {
        say!("compilation: {}", "debug".bright_red());
    } else {
        say!("compilation: {}", "release".green());
    }

    let Serving { modes, lines } = serving(boot_result, server_config);
    if !modes.is_empty() {
        say!(
            "      modes: {}",
            modes
                .iter()
                .map(|mode| mode.green().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    say!();
    say!("{}", lines.join("\n"));
}

/// What a log in JSON gets instead of the banner: a line for each thing that
/// runs.
fn log_serving(boot_result: &BootResult, server_config: &ServeParams) {
    let Serving { modes, lines } = serving(boot_result, server_config);
    let environment = boot_result.app_context.environment.to_string();
    let modes = modes.join(", ");
    for line in lines {
        log_line(&line, &[("environment", &environment), ("modes", &modes)]);
    }
}

/// What the process runs, and a line to say so of each.
struct Serving {
    modes: Vec<&'static str>,
    lines: Vec<String>,
}

fn serving(boot_result: &BootResult, server_config: &ServeParams) -> Serving {
    let mut modes = Vec::new();
    let mut lines = Vec::new();
    if boot_result.router.is_some() {
        modes.push("server");
        lines.push(format!(
            "{} http://{}:{}",
            serving_verb(server_config),
            server_config.binding.clone().green(),
            server_config.port.to_string().green()
        ));
    }
    if let Some(tags) = &boot_result.worker {
        modes.push("worker");
        let status = format!("worker is {}", "online".green());
        if tags.is_empty() {
            lines.push(status);
        } else {
            lines.push(format!("{status} with tags: {}", tags.join(",")));
        }
    }
    if boot_result.run_scheduler {
        modes.push("scheduler");
        lines.push(format!("scheduler is {}", "running".green()));
    }
    Serving { modes, lines }
}

/// The listener opens after the banner, so a port that is taken is not called
/// open. An app whose `Hooks::serve` was handed the open socket holds it too.
fn serving_verb(server_config: &ServeParams) -> &'static str {
    let address = format!("{}:{}", server_config.binding, server_config.port);
    match std::net::TcpListener::bind(address) {
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => "starting on",
        _ => "listening on",
    }
}
