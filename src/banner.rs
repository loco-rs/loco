use crate::say::say;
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

    let mut modes = Vec::new();
    let mut servingline = Vec::new();
    if boot_result.router.is_some() {
        modes.push("server".green());
        servingline.push(format!(
            "{} http://{}:{}",
            serving_verb(server_config),
            server_config.binding.clone().green(),
            server_config.port.to_string().green()
        ));
    }
    if let Some(tags) = &boot_result.worker {
        modes.push("worker".green());
        let status = format!("worker is {}", "online".green());
        if tags.is_empty() {
            servingline.push(status);
        } else {
            servingline.push(format!("{status} with tags: {}", tags.join(",")));
        }
    }
    if boot_result.run_scheduler {
        modes.push("scheduler".green());
        servingline.push(format!("scheduler is {}", "running".green()));
    }
    if !modes.is_empty() {
        say!(
            "      modes: {}",
            modes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    say!();
    say!("{}", servingline.join("\n"));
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
