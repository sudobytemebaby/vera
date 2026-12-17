mod docker;
mod observer;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use docker::Project;
use observer::Observer;
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use vera_common::ConnectEvent;

#[derive(Parser)]
#[command(version, about = "Observe TCP connections of a Docker Compose project")]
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
}

fn main() -> Result<()> {
    let Command::Observe { project, socket } = Cli::parse().command;
    let project = Project::discover(&socket, &project)?;
    let mut observer = Observer::attach(&project.containers)?;

    let running = Arc::new(AtomicBool::new(true));
    let signal = Arc::clone(&running);
    ctrlc::set_handler(move || signal.store(false, Ordering::Relaxed))
        .context("Install Ctrl+C handler")?;

    eprintln!(
        "Observing project {}: {} containers (IPv4/TCP, observe only)",
        project.name,
        project.containers.len()
    );
    for container in &project.containers {
        eprintln!("  {} [{}]", container.service, container.name);
    }
    eprintln!("Waiting for new connections. Ctrl+C to stop.");

    while running.load(Ordering::Relaxed) {
        if let Some(event) = observer.next_event(Duration::from_millis(100))? {
            print_event(&project, &event);
        }
    }
    Ok(())
}

fn print_event(project: &Project, event: &ConnectEvent) {
    let source = project
        .source(event.cgroup_id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("cgroup:{}", event.cgroup_id));
    let address = Ipv4Addr::from(event.address);
    let destination = project
        .destination(address)
        .map(str::to_owned)
        .unwrap_or_else(|| address.to_string());
    let end = event.command.iter().position(|&b| b == 0).unwrap_or(16);
    println!(
        "{source} -> {destination}:{} pid={} process={}",
        event.port,
        event.pid,
        String::from_utf8_lossy(&event.command[..end]),
    );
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
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
        let Command::Observe { project, socket } =
            Cli::try_parse_from(["vera", "observe", "--project", "efir"])
                .unwrap()
                .command;
        assert_eq!(project, "efir");
        assert_eq!(socket, std::path::Path::new("/var/run/docker.sock"));
    }
}
