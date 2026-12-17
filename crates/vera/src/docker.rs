use anyhow::{ensure, Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    net::Ipv4Addr,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::Duration,
};

const PROJECT_LABEL: &str = "com.docker.compose.project";
const SERVICE_LABEL: &str = "com.docker.compose.service";

pub struct Container {
    pub name: String,
    pub service: String,
    pub cgroup: PathBuf,
    pub cgroup_id: u64,
    pub addresses: Vec<Ipv4Addr>,
}

/// Startup snapshot; container recreation or address changes require a restart.
pub struct Project {
    pub name: String,
    pub containers: Vec<Container>,
    sources: HashMap<u64, String>,
    destinations: HashMap<Ipv4Addr, String>,
}

impl Project {
    pub fn discover(socket: &Path, name: &str) -> Result<Self> {
        ensure!(
            Path::new("/sys/fs/cgroup/cgroup.controllers").exists(),
            "Vera requires a Linux host with cgroup v2"
        );
        let client = Client::builder()
            .unix_socket(socket)
            .timeout(Duration::from_secs(5))
            .build()?;
        // Compose labels identify services across replicas; generated names are not parsed.
        let filters = serde_json::json!({"label": [format!("{PROJECT_LABEL}={name}")]});
        let summaries: Vec<Summary> = client
            .get("http://docker/containers/json")
            .query(&[("filters", filters.to_string())])
            .send()
            .with_context(|| format!("Connect to Docker at {}", socket.display()))?
            .error_for_status()?
            .json()
            .context("Read running Docker containers")?;
        ensure!(
            !summaries.is_empty(),
            "No running containers for Compose project {name:?}; start the project first"
        );

        let mut containers = Vec::with_capacity(summaries.len());
        for summary in summaries {
            let inspect: Inspect = client
                .get(format!("http://docker/containers/{}/json", summary.id))
                .send()?
                .error_for_status()?
                .json()
                .with_context(|| format!("Inspect Docker container {}", summary.id))?;
            let service = inspect.service(name)?.to_owned();
            let addresses = inspect.addresses()?;
            ensure!(
                inspect.state.running && inspect.state.pid > 0,
                "Container {} stopped during discovery; restart Vera",
                inspect.name
            );
            // The host PID reveals the actual cgroup path for either Docker cgroup driver.
            let contents = fs::read_to_string(format!("/proc/{}/cgroup", inspect.state.pid))
                .with_context(|| {
                    format!(
                        "Read cgroup for {}; run Vera on the Docker host",
                        inspect.name
                    )
                })?;
            let cgroup = cgroup_path(&contents)?;
            // On supported cgroup v2 hosts, the directory inode matches the BPF cgroup ID.
            let cgroup_id = fs::metadata(&cgroup)
                .with_context(|| format!("Read cgroup {}", cgroup.display()))?
                .ino();
            containers.push(Container {
                name: inspect.name.trim_start_matches('/').to_owned(),
                service,
                cgroup,
                cgroup_id,
                addresses,
            });
        }
        Self::from_containers(name, containers)
    }

    pub(crate) fn from_containers(name: &str, mut containers: Vec<Container>) -> Result<Self> {
        containers.sort_by(|a, b| (&a.service, &a.name).cmp(&(&b.service, &b.name)));
        let mut sources = HashMap::new();
        let mut destinations = HashMap::new();
        for container in &containers {
            ensure!(
                sources
                    .insert(container.cgroup_id, container.service.clone())
                    .is_none(),
                "Containers share cgroup {}; distinct container cgroups are required",
                container.cgroup_id
            );
            for address in &container.addresses {
                if let Some(previous) = destinations.insert(*address, container.service.clone()) {
                    ensure!(
                        previous == container.service,
                        "Ambiguous service address {address}"
                    );
                }
            }
        }
        Ok(Self {
            name: name.to_owned(),
            containers,
            sources,
            destinations,
        })
    }

    pub fn source(&self, cgroup_id: u64) -> Option<&str> {
        self.sources.get(&cgroup_id).map(String::as_str)
    }

    pub fn destination(&self, address: Ipv4Addr) -> Option<&str> {
        self.destinations.get(&address).map(String::as_str)
    }
}

fn cgroup_path(contents: &str) -> Result<PathBuf> {
    // The unified cgroup v2 entry uses the format "0::/path".
    let relative = contents
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .context("Container has no unified cgroup v2 entry")?;
    let path = Path::new(relative);
    ensure!(
        path.is_absolute()
            && path
                .components()
                .any(|part| matches!(part, Component::Normal(_)))
            && !path
                .components()
                .any(|part| matches!(part, Component::ParentDir)),
        "Invalid container cgroup {relative:?}; refusing to observe the host root cgroup"
    );
    Ok(Path::new("/sys/fs/cgroup").join(path.strip_prefix("/")?))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Summary {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Inspect {
    name: String,
    state: State,
    config: Config,
    network_settings: NetworkSettings,
}

impl Inspect {
    fn service(&self, project: &str) -> Result<&str> {
        ensure!(
            self.config.labels.get(PROJECT_LABEL).map(String::as_str) == Some(project),
            "Container {} belongs to another project",
            self.name
        );
        self.config
            .labels
            .get(SERVICE_LABEL)
            .filter(|name| !name.is_empty())
            .map(String::as_str)
            .context("Container has no Compose service label")
    }

    fn addresses(&self) -> Result<Vec<Ipv4Addr>> {
        let addresses = self
            .network_settings
            .networks
            .values()
            .filter(|network| !network.ip_address.is_empty())
            .map(|network| {
                network
                    .ip_address
                    .parse::<Ipv4Addr>()
                    .context("Invalid Docker IPv4 address")
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            !addresses.is_empty(),
            "Container {} has no bridge IPv4 address; host networking is unsupported",
            self.name
        );
        Ok(addresses)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    pid: u32,
    running: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Config {
    labels: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkSettings {
    networks: BTreeMap<String, Network>,
}

#[derive(Deserialize)]
struct Network {
    #[serde(rename = "IPAddress")]
    ip_address: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_systemd_and_cgroupfs_paths() {
        assert_eq!(
            cgroup_path("0::/system.slice/docker-abc.scope\n").unwrap(),
            Path::new("/sys/fs/cgroup/system.slice/docker-abc.scope")
        );
        assert_eq!(
            cgroup_path("0::/docker/abc\n").unwrap(),
            Path::new("/sys/fs/cgroup/docker/abc")
        );
    }

    #[test]
    fn rejects_root_traversal_and_legacy_cgroups() {
        for contents in ["0::/\n", "0::/../other\n", "1:cpu:/docker/abc\n"] {
            assert!(cgroup_path(contents).is_err());
        }
    }

    #[test]
    fn reads_compose_identity_and_multiple_networks() {
        let inspect: Inspect = serde_json::from_str(r#"{
            "Name":"/efir-gateway-1", "State":{"Pid":123,"Running":true},
            "Config":{"Labels":{"com.docker.compose.project":"efir","com.docker.compose.service":"gateway"}},
            "NetworkSettings":{"Networks":{"backend":{"IPAddress":"172.18.0.6"},"other":{"IPAddress":"172.19.0.2"}}}
        }"#).unwrap();
        assert_eq!(inspect.service("efir").unwrap(), "gateway");
        assert!(inspect.service("another-project").is_err());
        assert_eq!(
            inspect.addresses().unwrap(),
            vec![Ipv4Addr::new(172, 18, 0, 6), Ipv4Addr::new(172, 19, 0, 2)]
        );
    }

    #[test]
    fn maps_sources_and_destinations_without_inventing_unknown_names() {
        let container = Container {
            name: "efir-auth-1".into(),
            service: "auth".into(),
            cgroup: "/sys/fs/cgroup/docker/abc".into(),
            cgroup_id: 42,
            addresses: vec![Ipv4Addr::new(172, 18, 0, 2)],
        };
        let project = Project::from_containers("efir", vec![container]).unwrap();
        assert_eq!(project.source(42), Some("auth"));
        assert_eq!(
            project.destination(Ipv4Addr::new(172, 18, 0, 2)),
            Some("auth")
        );
        assert_eq!(project.source(999), None);
        assert_eq!(project.destination(Ipv4Addr::LOCALHOST), None);
    }
}
