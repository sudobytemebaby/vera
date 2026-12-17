# Vera

[![CI](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml/badge.svg)](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml)
[![Rust toolchain](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fsudobytemebaby%2Fvera%2Fmain%2Frust-toolchain.toml&query=%24.toolchain.channel&label=Rust&logo=rust&color=orange)](rust-toolchain.toml)
[![Linux](https://img.shields.io/badge/platform-Linux-blue?logo=linux)](#run)
[![Experimental](https://img.shields.io/badge/status-experimental-yellow)](#current-limits)

Vera observes and optionally restricts new IPv4/TCP connection attempts from
the containers of a local Docker Compose project. It identifies sources by cgroup
and resolves destination addresses to service names within that project.

## Run

Start the Compose project, then build and run Vera on the Docker host:

```bash
just observe
```

`just observe` defaults to project `efir`; use `just observe my-project` for another
Compose project. The command builds as your user, then uses `sudo` to run Vera.

Vera discovers the project's running containers, attaches its eBPF program to
their cgroups, and prints connection attempts:

```text
vera 0.1.0 · container network controller

  project     efir
  mode        observe
  containers  10
  scope       new direct IPv4/TCP connections

Attached. Watching new connections. Ctrl+C to stop.

ALLOW  nginx     → gateway:8080           nginx             pid=1234
ALLOW  message   → room:8080              wget              pid=1235
```

These lines illustrate the format; process IDs vary. Addresses outside the
selected project remain numeric. Startup information goes to stderr and
connection events to stdout. `ALLOW`/`DENY` is this instance's policy decision,
not proof that a connection succeeded. Ctrl+C detaches Vera before reporting
that it stopped. In enforce mode, the startup summary also lists denied service
pairs.

Terminal output uses a bold title, green `ALLOW`, red `DENY`, and dimmed details.
Colors are disabled automatically when a stream is redirected. Set `NO_COLOR=1`
to disable colors in a terminal too; the just commands preserve it through sudo:

```bash
NO_COLOR=1 just observe
just observe > connections.log
```

Connection events are flushed immediately, including when written to a file.

The executable contains its eBPF program: copy `target/release/vera` to another
location and run it without a separate object file, Docker CLI, or Rust toolchain.
The target host still needs local Docker Engine, cgroup v2, BPF/ring buffer support
(Linux 5.8+), and privileges to load and attach BPF programs.

For a different local Docker socket:

```bash
just observe efir /path/to/docker.sock
```

Container discovery is a snapshot taken at startup. Start Vera after the
containers are running and restart it after containers are added or recreated.
Existing connections do not produce new events for every request or message.

## Block service pairs

Describe denied directions by Compose service name in a TOML file:

```toml
project = "efir"

[[deny]]
from = "websocket"
to = "room"
```

Run the included [example policy](vera.example.toml):

```bash
just enforce
```

The default config is `vera.example.toml`; choose another file with
`just enforce path/to/policy.toml`. An optional second argument selects the Docker
socket, as with `observe`.

This denies **new direct IPv4/TCP connections** from every currently discovered
`websocket` container to every current IPv4 address of `room`, on all TCP ports.
Other directions remain allowed by Vera, including `room` to `websocket`.
The log shows attempts such as `DENY   websocket → room:8080 ...`.

Rules are validated and loaded into the kernel before attachments are enabled.
Unknown service names, unknown configuration fields, empty rules, and policies
that expand beyond 1024 cgroup/address pairs are rejected. Blocking is independent
of the event reader and remains active if the event buffer fills.

**Existing connections are not closed.** IPv6 (including IPv4-mapped IPv6), UDP,
proxy paths, and host-published/NAT addresses are outside this policy's scope.
Rules match the direct container addresses seen by the connect hook.

Policy and container mappings are startup snapshots. Stop the current instance
and restart Vera after editing the file or recreating containers. Rules exist
only while this Vera process is alive; exiting or crashing unloads them.

## Build

On x86_64 or aarch64 Linux with Rustup, [just](https://just.systems/man/en/installation.html),
curl, tar, and zstd support (CI uses just 1.59.0):

```bash
just setup
just check
just build
./target/release/vera --help
```

`just build` builds the kernel program with the pinned nightly toolchain and
embeds it into the userspace executable. Compilation and unit tests need no root.
Toolchain versions are kept in `rust-toolchain.toml` and `tools/versions.env`;
`Cargo.lock` is committed. Downloaded tools and build output are ignored by Git.

Run `just` to list all commands. `just fmt`, `just lint`, and `just test` are also
available individually. To run a copied binary without just:

```bash
sudo ./vera observe --project efir
sudo ./vera enforce --config policy.toml
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for commit and PR conventions.

## Layout

| Path | Purpose |
| --- | --- |
| `justfile` | Setup, checks, build, and privileged run commands |
| `crates/ebpf/src/main.rs` | Kernel hook for new IPv4/TCP connection attempts |
| `crates/common/src/lib.rs` | Shared event layout and byte decoding |
| `crates/vera/src/main.rs` | CLI, signals, and application lifecycle |
| `crates/vera/src/output.rs` | Startup summary, styled events, and diagnostics |
| `crates/vera/src/docker.rs` | Docker API discovery and service/cgroup/IP mappings |
| `crates/vera/src/observer.rs` | Aya loader, deny map, attachments, and event reader |
| `crates/vera/src/policy.rs` | TOML parsing and service-pair expansion |
| `crates/vera/build.rs` | Build and embed the eBPF program |

## Current limits

- Optional deny-list enforcement for new direct IPv4/TCP connections only.
- One local rootful Docker Engine, cgroup v2, and bridge IPv4 addresses.
- No automatic refresh after container changes, IPv6/UDP, or RPC/payload inspection.
- Deny rules match exact discovered cgroup IDs; nested/delegated cgroups are outside enforcement scope.
- Ring buffer overflow may drop log events, but not disable a deny rule. Loss counters are not implemented yet.
- Performance and other runtimes have not been evaluated.

CI checks formatting, Clippy, unit tests, and the standalone build.
Kernel attachment and traffic observation require a separate privileged runtime check.

References: [Aya](https://aya-rs.dev/book/),
[Docker Engine API](https://docs.docker.com/reference/api/engine/),
[BPF linker](https://github.com/aya-rs/bpf-linker).
