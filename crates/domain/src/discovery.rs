use std::net::IpAddr;

pub fn nearby_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_private() || ip.is_link_local() || matches!(ip.octets(), [100, 64..=127, _, _])
        }
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_only_offers_local_and_overlay_networks() {
        for address in [
            "192.168.20.5",
            "100.64.0.1",
            "169.254.0.1",
            "fd00::2",
            "fe80::1",
        ] {
            assert!(nearby_address(address.parse().unwrap()));
        }
        for address in [
            "0.0.0.0",
            "127.0.0.1",
            "100.128.0.1",
            "192.0.2.1",
            "::1",
            "ff02::1",
        ] {
            assert!(!nearby_address(address.parse().unwrap()));
        }
    }
}
