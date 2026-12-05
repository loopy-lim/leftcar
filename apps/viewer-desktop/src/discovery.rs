use crate::engine_bridge::Computer;
use egui::Context;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    thread,
};
const SERVICE: &str = "_leftcar._tcp.local.";
pub struct Discovery {
    daemon: ServiceDaemon,
    hosts: Arc<Mutex<BTreeMap<String, Computer>>>,
}
impl Discovery {
    pub fn start(ctx: &Context) -> Result<Self, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let rx = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
        let hosts: Arc<Mutex<BTreeMap<String, Computer>>> = Default::default();
        let found = hosts.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            while let Ok(e) = rx.recv() {
                match e {
                    ServiceEvent::ServiceResolved(s) => {
                        let Some(ip) = s
                            .get_addresses()
                            .iter()
                            .min_by_key(|ip| (!ip.is_ipv4(), **ip))
                        else {
                            continue;
                        };
                        let id = s.get_fullname().to_owned();
                        let name = id
                            .strip_suffix(SERVICE)
                            .unwrap_or(&id)
                            .trim_end_matches('.')
                            .to_owned();
                        found.lock().unwrap().insert(
                            id,
                            Computer {
                                name,
                                host: ip.to_string(),
                                port: s.get_port(),
                            },
                        );
                    }
                    ServiceEvent::ServiceRemoved(_, id) => {
                        found.lock().unwrap().remove(&id);
                    }
                    _ => continue,
                }
                ctx.request_repaint()
            }
        });
        Ok(Self { daemon, hosts })
    }
    pub fn list(&self) -> Vec<Computer> {
        self.hosts.lock().unwrap().values().cloned().collect()
    }
}
impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
