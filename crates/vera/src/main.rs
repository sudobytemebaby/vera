mod docker;
mod observer;
mod output;
mod policy;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use docker::Project;
use observer::Observer;
use output::Output;
use policy::Policy;
use std::{
    io,
    path::PathBuf,
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

#[derive(Parser)]
#[command(
    version,
    about = "Observe or restrict TCP connections of a Docker Compose project"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print new IPv4/TCP connection attempts, identified by service name.
    Observe {
        /// Docker Compose project name (the com.docker.compose.project label).
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        project: String,
        /// Local Docker Engine Unix socket.
        #[arg(long, default_value = "/var/run/docker.sock")]
        socket: PathBuf,
    },
    /// Deny configured service pairs for new IPv4/TCP connections.
    Enforce {
        /// TOML policy with a project and deny rules.
        #[arg(short, long, value_name = "FILE")]
        config: PathBuf,
        /// Local Docker Engine Unix socket.
        #[arg(long, default_value = "/var/run/docker.sock")]
        socket: PathBuf,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
            {
                return ExitCode::SUCCESS;
            }
            output::error(&error);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let (name, socket, policy) = match Cli::parse().command {
        Command::Observe { project, socket } => (project, socket, None),
        Command::Enforce { config, socket } => {
            let policy = Policy::load(&config)?;
            (policy.project.clone(), socket, Some(policy))
        }
    };
    let project = Project::discover(&socket, &name)?;
    // An empty deny map makes the same kernel program work in observe mode.
    let denied = policy
        .as_ref()
        .map(|p| p.compile(&project))
        .transpose()?
        .unwrap_or_default();
    let mut observer = Observer::attach(&project.containers, &denied)?;

    let running = Arc::new(AtomicBool::new(true));
    let signal = Arc::clone(&running);
    ctrlc::set_handler(move || signal.store(false, Ordering::Relaxed))
        .context("Install Ctrl+C handler")?;

    let mut output = Output::new(&project);
    output::attached(&project, policy.as_ref())?;

    while running.load(Ordering::Relaxed) {
        if let Some(event) = observer.next_event(Duration::from_millis(100))? {
            output.event(&project, &event)?;
        }
    }
    // Detach the kernel program before announcing that Vera has stopped.
    drop(observer);
    output::stopped()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_an_explicit_project_and_has_no_demo_commands() {
        for args in [
            vec!["vera", "observe"],
            vec!["vera", "observe", "--project", ""],
            vec!["vera", "demo"],
            vec!["vera", "enforce"],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
        let Command::Observe { project, socket } =
            Cli::try_parse_from(["vera", "observe", "--project", "efir"])
                .unwrap()
                .command
        else {
            panic!("expected observe");
        };
        assert_eq!(project, "efir");
        assert_eq!(socket, std::path::Path::new("/var/run/docker.sock"));
    }
}
