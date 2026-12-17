use crate::docker::Container;
use anyhow::{ensure, Context, Result};
use aya::{
    maps::{HashMap, MapData, RingBuf},
    programs::{CgroupAttachMode, CgroupSockAddr},
    Ebpf,
};
use std::{
    fs::File,
    os::fd::AsRawFd,
    time::{Duration, Instant},
};
use vera_common::{ConnectEvent, ConnectionKey, MAX_DENIED_CONNECTIONS};

pub struct Observer {
    events: RingBuf<MapData>,
    // Own the unpinned links: dropping this object detaches Vera and removes its policy.
    _bpf: Ebpf,
}

impl Observer {
    pub fn attach(containers: &[Container], denied: &[ConnectionKey]) -> Result<Self> {
        let mut bpf = Ebpf::load(aya::include_bytes_aligned!(concat!(
            env!("OUT_DIR"),
            "/vera_ebpf"
        )))
        .context("Load embedded eBPF program; run Vera as root on the Docker host")?;
        ensure!(
            denied.len() <= MAX_DENIED_CONNECTIONS,
            "Too many deny rules"
        );
        // Fill the map before any attachment can start enforcing the policy.
        {
            let mut rules = HashMap::<_, ConnectionKey, u8>::try_from(
                bpf.map_mut("DENY").context("Missing DENY map")?,
            )?;
            for key in denied {
                rules.insert(key, 1_u8, 0).context("Load deny rule")?;
            }
        }
        let program: &mut CgroupSockAddr = bpf
            .program_mut("connect4")
            .context("Missing connect4 program")?
            .try_into()?;
        program.load().context("Load cgroup/connect4 program")?;
        // BPF_LINK_CREATE takes zero mode flags; cgroup links already allow multiple programs.
        for container in containers {
            program
                .attach(File::open(&container.cgroup)?, CgroupAttachMode::Single)
                .with_context(|| format!("Attach to cgroup of {}", container.name))?;
        }
        let events = RingBuf::try_from(bpf.take_map("EVENTS").context("Missing EVENTS map")?)?;
        Ok(Self { events, _bpf: bpf })
    }

    pub fn next_event(&mut self, timeout: Duration) -> Result<Option<ConnectEvent>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(item) = self.events.next() {
                return ConnectEvent::from_bytes(&item)
                    .map(Some)
                    .with_context(|| format!("Unexpected event size: {}", item.len()));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            // Wait for ring-buffer readiness instead of continuously checking an empty ring.
            let mut fd = libc::pollfd {
                fd: self.events.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: fd is one initialized pollfd, valid throughout this call.
            let result = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().min(100) as i32) };
            if result < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    return Err(error.into());
                }
            }
            ensure!(
                fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) == 0,
                "Ring buffer polling failed"
            );
        }
    }
}
