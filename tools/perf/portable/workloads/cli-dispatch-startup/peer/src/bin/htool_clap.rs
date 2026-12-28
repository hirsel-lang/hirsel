use std::io::Write;
use std::process::ExitCode;

use clap::error::ErrorKind;
use cli_dispatch_startup_peer::{build_command, format_dispatch};

fn main() -> ExitCode {
    let cmd = build_command();
    match cmd.try_get_matches_from(std::env::args_os()) {
        Ok(m) => {
            let line = format_dispatch(&m);
            let _ = std::io::stdout().write_all(line.as_bytes());
            ExitCode::SUCCESS
        }
        Err(e) => match e.kind() {
            ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                let _ = std::io::stdout().write_all(e.render().to_string().as_bytes());
                ExitCode::SUCCESS
            }
            _ => {
                let _ = std::io::stderr().write_all(e.render().to_string().as_bytes());
                ExitCode::from(2)
            }
        },
    }
}
