use crate::{docker::Project, policy::Policy};
use anstream::AutoStream;
use anstyle::{AnsiColor, Color, Style};
use std::{
    io::{self, StdoutLock, Write},
    net::Ipv4Addr,
};
use vera_common::ConnectEvent;

const TITLE: Style = Style::new().bold();
const DIM: Style = Style::new().dimmed();
const ALLOW: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Green)));
const DENY: Style = Style::new().fg_color(Some(Color::Ansi(AnsiColor::Red)));

pub struct Output {
    events: AutoStream<StdoutLock<'static>>,
    source_width: usize,
    destination_width: usize,
}

impl Output {
    pub fn new(project: &Project) -> Self {
        let service_width = project
            .containers
            .iter()
            .map(|c| c.service.len())
            .max()
            .unwrap_or(0);
        Self {
            events: anstream::stdout().lock(),
            source_width: service_width.max(9),
            destination_width: (service_width + 6).max(21),
        }
    }

    pub fn event(&mut self, project: &Project, event: &ConnectEvent) -> io::Result<()> {
        let source = project
            .source(event.cgroup_id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("cgroup:{}", event.cgroup_id));
        let address = Ipv4Addr::from(event.address);
        let destination = project
            .destination(address)
            .map(str::to_owned)
            .unwrap_or_else(|| address.to_string());
        let destination = format!("{destination}:{}", event.port);
        let end = event.command.iter().position(|&b| b == 0).unwrap_or(16);
        // Process names may contain terminal controls; keep each event on one safe line.
        let command = String::from_utf8_lossy(&event.command[..end])
            .escape_debug()
            .to_string();
        let (decision, style) = if event.denied == 0 {
            ("ALLOW", ALLOW)
        } else {
            ("DENY", DENY)
        };
        writeln!(
            self.events,
            "{style}{decision:<5}{style:#}  {source:<source_width$} → {destination:<destination_width$}  {command:<16}  {DIM}pid={}{DIM:#}",
            event.pid,
            source_width = self.source_width,
            destination_width = self.destination_width,
        )?;
        // stdout may be redirected to a file; keep connection events visible immediately.
        self.events.flush()
    }
}

pub fn attached(project: &Project, policy: Option<&Policy>) -> io::Result<()> {
    let mut status = anstream::stderr().lock();
    writeln!(
        status,
        "{TITLE}vera {}{TITLE:#} {DIM}· container network controller{DIM:#}\n",
        env!("CARGO_PKG_VERSION")
    )?;
    writeln!(status, "  {DIM}project{DIM:#}     {}", project.name)?;
    writeln!(
        status,
        "  {DIM}mode{DIM:#}        {}",
        if policy.is_some() {
            "enforce"
        } else {
            "observe"
        }
    )?;
    writeln!(
        status,
        "  {DIM}containers{DIM:#}  {}",
        project.containers.len()
    )?;
    writeln!(
        status,
        "  {DIM}scope{DIM:#}       new direct IPv4/TCP connections"
    )?;
    if let Some(policy) = policy {
        for (from, to) in policy.directions() {
            writeln!(
                status,
                "  {DIM}deny{DIM:#}        {from} → {to} {DIM}· all TCP ports{DIM:#}"
            )?;
        }
    }
    writeln!(
        status,
        "\nAttached. Watching new connections. {DIM}Ctrl+C to stop.{DIM:#}\n"
    )
}

pub fn stopped() -> io::Result<()> {
    writeln!(anstream::stderr(), "\n{DIM}Detached. Vera stopped.{DIM:#}")
}

pub fn error(error: &anyhow::Error) {
    // Reporting an error must not itself panic if stderr is closed.
    let _ = writeln!(anstream::stderr(), "{DENY}error:{DENY:#} {error:#}");
}
