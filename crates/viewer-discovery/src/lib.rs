use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

const SERVICE: &str = "_leftcar._tcp.local.";

pub struct Computer {
    pub name: String,
    pub host: String,
    pub port: u16,
}

fn update(found: &mut BTreeMap<String, Computer>, event: ServiceEvent) {
    match event {
        ServiceEvent::ServiceResolved(service) => {
            let id = service.get_fullname();
            found.remove(id);
            let Some(ip) = service
                .get_addresses()
                .iter()
                .filter_map(|ip| match ip {
                    IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
                    IpAddr::V4(ip) if matches!(ip.octets(), [100, 64..=127, _, _]) => Some(ip),
                    _ => None,
                })
                .min()
            else {
                return;
            };
            let name = id.trim_end_matches(SERVICE).trim_end_matches('.');
            if !name.is_empty() && service.get_port() != 0 {
                found.insert(
                    id.to_owned(),
                    Computer {
                        name: name.to_owned(),
                        host: ip.to_string(),
                        port: service.get_port(),
                    },
                );
            }
        }
        ServiceEvent::ServiceRemoved(_, id) => {
            found.remove(&id);
        }
        _ => {}
    }
}

pub fn nearby() -> Result<Vec<Computer>, String> {
    let daemon = ServiceDaemon::new().map_err(|error| error.to_string())?;
    let result = daemon.browse(SERVICE).map(|rx| {
        let mut found = BTreeMap::new();
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            let Ok(event) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else {
                break;
            };
            update(&mut found, event);
        }
        found.into_values().collect()
    });
    let _ = daemon.shutdown();
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdns_sd::ServiceInfo;

    fn resolved(ip: &str) -> ServiceEvent {
        ServiceEvent::ServiceResolved(
            ServiceInfo::new(SERVICE, "Studio", "studio.local.", ip, 7777, None).unwrap(),
        )
    }

    #[test]
    fn local_service_updates_and_removals_replace_stale_addresses() {
        let mut found = BTreeMap::new();
        update(&mut found, resolved("192.168.1.5"));
        update(&mut found, resolved("192.168.1.6"));
        assert_eq!(found.len(), 1);
        let computer = found.values().next().unwrap();
        assert_eq!(computer.name, "Studio");
        assert_eq!(computer.host, "192.168.1.6");
        update(
            &mut found,
            ServiceEvent::ServiceRemoved(SERVICE.into(), format!("Studio.{SERVICE}")),
        );
        assert!(found.is_empty());
    }

    #[test]
    fn unsolicited_public_and_loopback_addresses_are_not_offered() {
        let mut found = BTreeMap::new();
        for ip in ["192.0.2.1", "127.0.0.1"] {
            update(&mut found, resolved(ip));
            assert!(found.is_empty());
        }
    }
}
