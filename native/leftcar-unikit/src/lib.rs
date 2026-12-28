//! UniKit control-package boundary for Leftcar.
//!
//! The generated React Native entry point is `native_entry!`. Neither this
//! package nor the generated JSI bridge is used by the video/input hot path:
//! compressed media and high-rate input stay on their dedicated native
//! transports.

use std::sync::OnceLock;

use control_contract::host_package;
use unikit_bridge::prelude::Package;

static PACKAGE: OnceLock<Package> = OnceLock::new();

fn package() -> &'static Package {
    let package = PACKAGE.get_or_init(host_package);
    // Generated JSI calls Unikit's generic Frame FFI surface.
    package.register_ffi();
    package
}

// Unikit's generated React Native package loads the stable native entry point.
unikit_bridge::native_entry!(package);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoke_json_adds_numbers() {
        let out = package()
            .invoke_json("addNumbers", serde_json::json!({"a": 20, "b": 22}))
            .expect("invoke");
        assert_eq!(out, serde_json::json!({"value": 42}));
    }

    #[test]
    fn discovery_command_checks_android_service_endpoints() {
        for (host, port, nearby) in [
            ("192.168.0.42", 7777, true),
            ("fe80::1%wlan0", 7777, true),
            ("192.168.0.42", 65536, false),
            ("192.168.0.42%wlan0", 7777, false),
            ("fe80::1%", 7777, false),
            ("127.0.0.1", 7777, false),
            ("example.org", 7777, false),
        ] {
            let out = package()
                .invoke_json(
                    "checkDiscoveredHost",
                    serde_json::json!({"host":host,"port":port}),
                )
                .unwrap();
            assert_eq!(out, serde_json::json!({"nearby":nearby}));
        }
    }

    #[test]
    fn native_entry_target_is_registered_for_generated_ffi() {
        let _ = package();
        assert_eq!(
            unikit_bridge::ffi::get_package().map(Package::id),
            Some("leftcar.host.control")
        );
    }

    #[test]
    fn generated_frame_call_supports_owned_and_caller_buffer_responses() {
        let _ = package();
        // Generated addNumbers codec: u16 command 1, then postcard i64
        // zigzag values 20 and 22. Both RN response paths must return 42.
        let request = [1u8, 0, 40, 44];
        for capacity in [2, 64] {
            let mut buffer = vec![0u8; capacity];
            let mut length = 0;
            let owned = unsafe {
                unikit_bridge::ffi::unikit_ffi_invoke_frame_owned(
                    request.as_ptr(),
                    request.len(),
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &mut length,
                )
            };
            let response = if owned.is_null() {
                buffer[..length].to_vec()
            } else {
                let frame = unsafe { std::slice::from_raw_parts(owned, length) }.to_vec();
                // Copy before freeing and always pair the exact pointer/length.
                unsafe { unikit_bridge::ffi::unikit_ffi_free_owned_bytes(owned, length) };
                frame
            };
            assert_eq!(owned.is_null(), capacity == 64);
            assert_eq!(
                unikit_bridge::decode_frame_response(&response).unwrap(),
                &[84]
            );
        }
    }
}
