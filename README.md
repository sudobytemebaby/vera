# Vera

[![CI](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml/badge.svg)](https://github.com/sudobytemebaby/vera/actions/workflows/ci.yml)
[![Rust toolchain](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fsudobytemebaby%2Fvera%2Fmain%2Frust-toolchain.toml&query=%24.toolchain.channel&label=Rust&logo=rust&color=orange)](rust-toolchain.toml)
[![Linux](https://img.shields.io/badge/platform-Linux-blue?logo=linux)](#quick-start)
[![Experimental](https://img.shields.io/badge/status-experimental-yellow)](#current-limits)

Vera is a small Linux eBPF connection observer written in Rust with Aya.
It records attempts to open new IPv4/TCP connections from a selected cgroup,
including the source process, cgroup ID, and destination address.

This is the first technical experiment for a container connection controller.
It currently observes connections and allows every attempt. Container discovery,
service-name mapping, policies, and blocking are future work.

## Quick start

On Linux with Rustup, make, curl, tar, and zstd support:

```bash
git clone git@github.com:sudobytemebaby/vera.git
cd vera
make setup
make check
make build
sudo ./target/release/vera demo
```

The demo creates a temporary cgroup and a local TCP listener, then launches a
child process in that cgroup. It checks that the received event matches the
child's PID, cgroup, address, and port, then releases the BPF objects and cgroup.

Example output (IDs and ports vary; this is not a recorded runtime result):

```text
READY cgroup=/sys/fs/cgroup/vera-demo-... mode=observe hook=cgroup/connect4
TCP connection succeeded
CONNECT pid=... process=vera cgroup=... dst=127.0.0.1:...
PASS: TCP connection succeeded; PID, cgroup and destination match the real client.
```

Runtime needs cgroup v2, Linux with BPF and ring buffer support (5.8+),
and privileges to load BPF and create a cgroup. CI checks compilation and
unprivileged tests; it does not run this privileged demo.

To observe an existing cgroup:

```bash
sudo ./target/release/vera observe /sys/fs/cgroup/PATH
# An explicit BPF object path is also accepted:
sudo ./target/release/vera observe /sys/fs/cgroup/PATH ./target/bpfel-unknown-none/release/vera-ebpf
```

Stop with Ctrl+C. BPF objects are not pinned, so closing Vera releases its link.

## Layout

| Path | Purpose |
| --- | --- |
| `crates/ebpf/src/main.rs` | Kernel program attached to `cgroup/connect4` |
| `crates/common/src/lib.rs` | Shared event layout and byte decoding |
| `crates/vera/src/main.rs` | Aya loader and event output |
| `crates/vera/src/demo.rs` | Local TCP demonstration |
| `.github/workflows/ci.yml` | Commit validation and Rust/build checks |

The kernel program sends fixed-size events through a ring buffer. The userspace
program consumes and prints them. Both programs are written in Rust.

## Development

Toolchains are pinned in `rust-toolchain.toml` and `tools/versions.env`.
`make setup` installs the official prebuilt BPF linker into ignored `.tools/`
and enables the commit hook. `Cargo.lock` is committed.

| Command | Action |
| --- | --- |
| `make fmt` | Format all Rust sources |
| `make check` | Check formatting, Clippy, and unit tests |
| `make build` | Build `vera` and `vera-ebpf` in release mode |
| `task --list` | List optional Taskfile wrappers, as in Efir |

See [CONTRIBUTING.md](CONTRIBUTING.md) for branch, commit, and PR conventions.

## Current limits

- One Linux host, selected cgroups, new IPv4/TCP connection attempts.
- An event is not proof of a successful connection or an individual RPC.
- Ring buffer overflow may drop events; loss counters are not implemented yet.
- Runtime/container compatibility and performance require separate experiments.

References: [Aya](https://aya-rs.dev/book/),
[Aya development environment](https://aya-rs.dev/book/start/development/),
[BPF linker](https://github.com/aya-rs/bpf-linker).
