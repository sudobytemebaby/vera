use super::{print_event, Observer};
use anyhow::{ensure, Context, Result};
use std::{
    env, fs,
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{self, Command},
    time::Duration,
};

struct DemoCgroup(PathBuf);

impl Drop for DemoCgroup {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir(&self.0) {
            eprintln!("Cannot remove {}: {error}", self.0.display());
        }
    }
}

pub fn run(object: &Path) -> Result<()> {
    // SAFETY: geteuid takes no arguments and cannot invalidate memory.
    ensure!(
        unsafe { libc::geteuid() } == 0,
        "Run: sudo ./target/release/vera demo"
    );
    ensure!(
        Path::new("/sys/fs/cgroup/cgroup.controllers").exists(),
        "Requires cgroup v2"
    );
    let path = PathBuf::from(format!("/sys/fs/cgroup/vera-demo-{}", process::id()));
    fs::create_dir(&path).context("Create temporary cgroup")?;
    let cgroup = DemoCgroup(path);
    // Created after the guard: the observer detaches before the cgroup is removed.
    let mut observer = Observer::attach(&cgroup.0, object)?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let mut client = Command::new(env::current_exe()?)
        .arg("_connect")
        .arg(&cgroup.0)
        .arg(port.to_string())
        .spawn()?;
    let pid = client.id();
    ensure!(client.wait()?.success(), "Test client failed");
    let event = observer
        .next_event(Duration::from_secs(5))?
        .context("No CONNECT event received")?;
    print_event(&event);
    ensure!(event.pid == pid, "Unexpected source PID");
    ensure!(
        event.cgroup_id == fs::metadata(&cgroup.0)?.ino(),
        "Unexpected source cgroup"
    );
    ensure!(
        event.address == [127, 0, 0, 1] && event.port == port,
        "Unexpected destination"
    );
    println!("PASS: TCP connection succeeded; PID, cgroup and destination match the real client.");
    Ok(())
}

pub fn connect(cgroup: &str, port: &str) -> Result<()> {
    // Only this disposable child enters the cgroup, before creating its socket.
    fs::write(
        Path::new(cgroup).join("cgroup.procs"),
        process::id().to_string(),
    )?;
    let address = SocketAddr::from(([127, 0, 0, 1], port.parse::<u16>()?));
    let _stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
    println!("TCP connection succeeded");
    Ok(())
}
