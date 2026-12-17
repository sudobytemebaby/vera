# Vera

[![CI](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml/badge.svg)](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml)
[![Rust toolchain](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fsudobytemebaby%2Fvera%2Fmain%2Frust-toolchain.toml&query=%24.toolchain.channel&label=Rust&logo=rust&color=orange)](rust-toolchain.toml)
[![Linux](https://img.shields.io/badge/platform-Linux-blue?logo=linux)](#quick-start)
[![Experimental](https://img.shields.io/badge/status-experimental-yellow)](#current-limits)

Vera observes new IPv4/TCP connection attempts from the containers of a local
Docker Compose project. It identifies sources by cgroup and resolves destination
addresses to service names within that project.

## Run

Start the Compose project, then run Vera on the Docker host:

```bash
sudo ./target/release/vera observe --project efir
```

Vera discovers the project's running containers, attaches its eBPF program to
their cgroups, and prints connection attempts:

```text
nginx -> gateway:8080 pid=1234 process=nginx
message -> room:8080 pid=1235 process=wget
```

These lines illustrate the format; process IDs vary. Addresses outside the
selected project remain numeric. Startup information goes to stderr and
connection events to stdout. Ctrl+C detaches the observer.

The executable contains its eBPF program: copy `target/release/vera` to another
location and run it without a separate object file, Docker CLI, or Rust toolchain.
The target host still needs local Docker Engine, cgroup v2, BPF/ring buffer support
(Linux 5.8+), and privileges to load and attach BPF programs.

For a different local Docker socket:

```bash
sudo ./vera observe --project efir --socket /path/to/docker.sock
```

Container discovery is a snapshot taken at startup. Start Vera after the
containers are running and restart it after containers are added or recreated.
Existing connections do not produce new events for every request or message.

## Build

On x86_64 or aarch64 Linux with Rustup, make, curl, tar, and zstd support:

```bash
make setup
make check
make build
./target/release/vera --help
```

`make build` builds the kernel program with the pinned nightly toolchain and
embeds it into the userspace executable. Compilation and unit tests need no root.
Toolchain versions are kept in `rust-toolchain.toml` and `tools/versions.env`;
`Cargo.lock` is committed. Downloaded tools and build output are ignored by Git.

Task users can run `task setup`, `task check`, and `task build`, as in Efir.
See [CONTRIBUTING.md](CONTRIBUTING.md) for commit and PR conventions.

## Layout

| Path | Purpose |
| --- | --- |
| `crates/ebpf/src/main.rs` | Kernel hook for new IPv4/TCP connection attempts |
| `crates/common/src/lib.rs` | Shared event layout and byte decoding |
| `crates/vera/src/main.rs` | CLI, signals, and event output |
| `crates/vera/src/docker.rs` | Docker API discovery and service/cgroup/IP mappings |
| `crates/vera/src/observer.rs` | Aya loader, attachments, and ring buffer reader |
| `crates/vera/build.rs` | Build and embed the eBPF program |

## Current limits

- Observation only; every connection attempt is allowed. No policies or blocking.
- One local rootful Docker Engine, cgroup v2, and bridge IPv4 addresses.
- No automatic refresh after container changes, IPv6/UDP, or RPC/payload inspection.
- Nested container cgroups without a known ID are printed using their cgroup ID.
- Ring buffer overflow may drop events; loss counters are not implemented yet.
- Performance and other runtimes have not been evaluated.

CI checks formatting, Clippy, unit tests, and the standalone build.
Kernel attachment and traffic observation require a separate privileged runtime check.

References: [Aya](https://aya-rs.dev/book/),
[Docker Engine API](https://docs.docker.com/reference/api/engine/),
[BPF linker](https://github.com/aya-rs/bpf-linker).
