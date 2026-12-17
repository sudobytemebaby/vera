use crate::docker::Project;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::Path};
use vera_common::{connection_key, ConnectionKey, MAX_DENIED_CONNECTIONS};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub project: String,
    deny: Vec<Deny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deny {
    from: String,
    to: String,
}

impl Policy {
    pub fn load(path: &Path) -> Result<Self> {
        let contents =
            fs::read_to_string(path).with_context(|| format!("Read policy {}", path.display()))?;
        Self::parse(&contents).with_context(|| format!("Invalid policy {}", path.display()))
    }

    fn parse(contents: &str) -> Result<Self> {
        let policy: Self = toml::from_str(contents)?;
        ensure!(
            !policy.project.trim().is_empty(),
            "Project name must not be empty"
        );
        ensure!(
            !policy.deny.is_empty(),
            "Policy must contain at least one deny rule"
        );
        for rule in &policy.deny {
            ensure!(
                !rule.from.trim().is_empty() && !rule.to.trim().is_empty(),
                "Deny rules require nonempty from/to service names"
            );
        }
        Ok(policy)
    }

    pub fn directions(&self) -> impl Iterator<Item = (&str, &str)> {
        self.deny
            .iter()
            .map(|rule| (rule.from.as_str(), rule.to.as_str()))
    }

    /// Expand service directions across all discovered replicas and destination IPv4 addresses.
    pub fn compile(&self, project: &Project) -> Result<Vec<ConnectionKey>> {
        ensure!(
            self.project == project.name,
            "Policy belongs to another Compose project"
        );
        // Overlapping rules may produce the same key; count only distinct map entries.
        let mut keys = BTreeSet::new();
        for rule in &self.deny {
            let sources: Vec<_> = project
                .containers
                .iter()
                .filter(|c| c.service == rule.from)
                .collect();
            let destinations: Vec<_> = project
                .containers
                .iter()
                .filter(|c| c.service == rule.to)
                .collect();
            ensure!(
                !sources.is_empty(),
                "Unknown source service {:?}",
                rule.from
            );
            ensure!(
                !destinations.is_empty(),
                "Unknown destination service {:?}",
                rule.to
            );
            for source in sources {
                for destination in &destinations {
                    for address in &destination.addresses {
                        keys.insert(connection_key(source.cgroup_id, address.octets()));
                        ensure!(
                            keys.len() <= MAX_DENIED_CONNECTIONS,
                            "Policy exceeds {MAX_DENIED_CONNECTIONS} cgroup/address pairs"
                        );
                    }
                }
            }
        }
        Ok(keys.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::Container;
    use std::{net::Ipv4Addr, path::PathBuf};

    fn project() -> Project {
        let container =
            |name: &str, service: &str, cgroup_id, addresses: Vec<Ipv4Addr>| Container {
                name: name.into(),
                service: service.into(),
                cgroup_id,
                cgroup: PathBuf::from("/sys/fs/cgroup/example"),
                addresses,
            };
        Project::from_containers(
            "efir",
            vec![
                container(
                    "websocket-1",
                    "websocket",
                    10,
                    vec![Ipv4Addr::new(172, 18, 0, 2)],
                ),
                container(
                    "websocket-2",
                    "websocket",
                    11,
                    vec![Ipv4Addr::new(172, 18, 0, 3)],
                ),
                container(
                    "room-1",
                    "room",
                    20,
                    vec![Ipv4Addr::new(172, 18, 0, 4), Ipv4Addr::new(172, 19, 0, 4)],
                ),
                container("room-2", "room", 21, vec![Ipv4Addr::new(172, 18, 0, 5)]),
            ],
        )
        .unwrap()
    }

    #[test]
    fn expands_all_replicas_and_addresses_in_one_direction() {
        let policy =
            Policy::parse("project = 'efir'\n[[deny]]\nfrom = 'websocket'\nto = 'room'\n").unwrap();
        let keys = policy.compile(&project()).unwrap();
        assert_eq!(keys.len(), 6);
        for source in [10, 11] {
            for address in [[172, 18, 0, 4], [172, 19, 0, 4], [172, 18, 0, 5]] {
                assert!(keys.contains(&connection_key(source, address)));
            }
        }
        assert!(!keys.contains(&connection_key(20, [172, 18, 0, 2])));
    }

    #[test]
    fn deduplicates_rules_and_rejects_unknown_services() {
        let policy = Policy::parse("project = 'efir'\n[[deny]]\nfrom = 'websocket'\nto = 'room'\n[[deny]]\nfrom = 'websocket'\nto = 'room'\n").unwrap();
        assert_eq!(policy.compile(&project()).unwrap().len(), 6);
        for (from, to) in [("typo", "room"), ("websocket", "typo")] {
            let text = format!("project = 'efir'\n[[deny]]\nfrom = '{from}'\nto = '{to}'\n");
            assert!(Policy::parse(&text).unwrap().compile(&project()).is_err());
        }
    }

    #[test]
    fn rejects_an_expansion_larger_than_the_kernel_map() {
        let mut project = project();
        let template = &project.containers[0];
        let mut sources = Vec::new();
        for id in 100..100 + MAX_DENIED_CONNECTIONS as u64 + 1 {
            sources.push(Container {
                name: format!("source-{id}"),
                service: "source".into(),
                cgroup: template.cgroup.clone(),
                cgroup_id: id,
                addresses: vec![Ipv4Addr::new(172, 20, 0, 2)],
            });
        }
        project.containers.extend(sources);
        let policy =
            Policy::parse("project = 'efir'\n[[deny]]\nfrom = 'source'\nto = 'room'\n").unwrap();
        assert!(policy
            .compile(&project)
            .unwrap_err()
            .to_string()
            .contains("exceeds"));
    }

    #[test]
    fn rejects_empty_or_misspelled_configurations() {
        for contents in [
            "project = 'efir'\ndeny = []",
            "project = ''\n[[deny]]\nfrom = 'a'\nto = 'b'",
            "project = 'efir'\n[[deny]]\nform = 'a'\nto = 'b'",
            "project = 'efir'\n[[deny]]\nfrom = ''\nto = 'b'",
            "project = 'efir'\nmode = 'enforce'\n[[deny]]\nfrom = 'a'\nto = 'b'",
        ] {
            assert!(Policy::parse(contents).is_err());
        }
    }
}
