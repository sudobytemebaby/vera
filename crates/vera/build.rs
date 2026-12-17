use aya_build::{Package, Toolchain};
use std::{env, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = env::var_os("PATH").unwrap_or_default();
    let paths = std::iter::once(root.join(".tools")).chain(env::split_paths(&path));
    env::set_var("PATH", env::join_paths(paths)?);

    let versions = include_str!("../../tools/versions.env");
    let toolchain = versions
        .lines()
        .find_map(|line| line.strip_prefix("BPF_TOOLCHAIN="))
        .ok_or("Missing BPF_TOOLCHAIN in tools/versions.env")?;
    println!("cargo:rerun-if-changed=../../tools/versions.env");
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    println!("cargo:rerun-if-changed=../common");
    // Build the kernel object into OUT_DIR; observer.rs embeds it in the host binary.
    aya_build::build_ebpf(
        [Package {
            name: "vera-ebpf",
            root_dir: "../ebpf",
            ..Default::default()
        }],
        Toolchain::Custom(toolchain),
    )?;
    Ok(())
}
