mod demo;

use anyhow::{bail, Context, Result};
use aya::{
    maps::{MapData, RingBuf},
    programs::{CgroupAttachMode, CgroupSockAddr},
    Ebpf,
};
use std::{
    env,
    fs::File,
    net::Ipv4Addr,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use vera_common::ConnectEvent;

static STOPPED: AtomicBool = AtomicBool::new(false);

struct Observer {
    events: RingBuf<MapData>,
    _bpf: Ebpf,
}

impl Observer {
    fn attach(cgroup: &Path, object: &Path) -> Result<Self> {
        let mut bpf = Ebpf::load_file(object)
            .with_context(|| format!("Load {} (requires BPF privileges)", object.display()))?;
        let program: &mut CgroupSockAddr = bpf
            .program_mut("observe_connect")
            .context("Missing observe_connect program")?
            .try_into()?;
        program.load()?;
        program.attach(File::open(cgroup)?, CgroupAttachMode::Single)?;
        let events = RingBuf::try_from(bpf.take_map("EVENTS").context("Missing EVENTS map")?)?;
        println!(
            "READY cgroup={} mode=observe hook=cgroup/connect4",
            cgroup.display()
        );
        Ok(Self { events, _bpf: bpf })
    }

    fn next_event(&mut self, timeout: Duration) -> Result<Option<ConnectEvent>> {
        let deadline = Instant::now() + timeout;
        while !STOPPED.load(Ordering::Relaxed) {
            if let Some(item) = self.events.next() {
                let event = ConnectEvent::from_bytes(&item)
                    .with_context(|| format!("Unexpected event size: {}", item.len()))?;
                return Ok(Some(event));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let mut fd = libc::pollfd {
                fd: self.events.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: fd points to one initialized pollfd for the duration of poll.
            let result = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().min(100) as i32) };
            if result < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    return Err(error.into());
                }
            }
        }
        Ok(None)
    }
}

fn print_event(event: &ConnectEvent) {
    let end = event.command.iter().position(|&b| b == 0).unwrap_or(16);
    println!(
        "CONNECT pid={} process={} cgroup={} dst={}:{}",
        event.pid,
        String::from_utf8_lossy(&event.command[..end]),
        event.cgroup_id,
        Ipv4Addr::from(event.address),
        event.port,
    );
}

fn default_object() -> Result<PathBuf> {
    let executable = env::current_exe()?;
    let target = executable
        .parent()
        .and_then(Path::parent)
        .context("Cannot find target directory")?;
    Ok(target.join("bpfel-unknown-none/release/vera-ebpf"))
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    ctrlc::set_handler(|| STOPPED.store(true, Ordering::Relaxed))?;
    match args.as_slice() {
        [command] if command == "--help" || command == "-h" => {
            println!("Usage: vera demo | observe CGROUP_PATH [BPF_OBJECT]");
            Ok(())
        }
        [command] if command == "--version" => {
            println!("vera {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [command] if command == "demo" => demo::run(&default_object()?),
        [command, cgroup, port] if command == "_connect" => demo::connect(cgroup, port),
        [command, cgroup] if command == "observe" => observe(Path::new(cgroup), &default_object()?),
        [command, cgroup, object] if command == "observe" => {
            observe(Path::new(cgroup), Path::new(object))
        }
        _ => bail!("Usage: vera demo | observe CGROUP_PATH [BPF_OBJECT]"),
    }
}

fn observe(cgroup: &Path, object: &Path) -> Result<()> {
    let mut observer = Observer::attach(cgroup, object)?;
    while !STOPPED.load(Ordering::Relaxed) {
        if let Some(event) = observer.next_event(Duration::from_millis(100))? {
            print_event(&event);
        }
    }
    Ok(())
}
