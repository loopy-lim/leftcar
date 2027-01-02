#![cfg(target_os = "linux")]

use leftcar_host_unikit::{
    EmptyInput, TrayAction, TraySnapshotInput, leftcar_tray_take_actions, leftcar_tray_update,
};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use zbus::OwnedObjectPath;

type Tooltip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
type IconPixmaps = Vec<(i32, i32, Vec<u8>)>;

type LayoutNode = (
    i32,
    HashMap<String, zbus::OwnedVariant>,
    Vec<zbus::OwnedVariant>,
);
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

struct Watcher {
    registered: mpsc::Sender<String>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&mut self, service: String) {
        let _ = self.registered.send(service);
    }

    fn register_status_notifier_host(&mut self, _service: String) {}

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

struct SessionBus(libc::pid_t);

impl SessionBus {
    fn start() -> (Self, String) {
        let output = Command::new("dbus-daemon")
            .args(["--session", "--fork", "--print-address=1", "--print-pid=1"])
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .expect("dbus-daemon is required for the tray test");
        let text = String::from_utf8(output.stdout).expect("dbus-daemon prints UTF-8");
        let mut lines = text.lines();
        let address = lines.next().expect("bus address").to_string();
        let pid = lines
            .next()
            .expect("bus pid")
            .trim()
            .parse()
            .expect("numeric pid");
        (Self(pid), address)
    }
}

impl Drop for SessionBus {
    fn drop(&mut self) {
        unsafe {
            libc::kill(self.0, libc::SIGTERM);
        }
    }
}

async fn watcher_online() -> bool {
    let Ok(connection) = zbus::Connection::session().await else {
        return false;
    };
    let Ok(proxy) = zbus::fdo::DBusProxy::new(&connection).await else {
        return false;
    };
    proxy
        .list_names()
        .await
        .map(|names| names.iter().any(|name| name.as_str() == WATCHER))
        .unwrap_or(false)
}

fn drain_actions(count: usize) -> Vec<TrayAction> {
    let mut actions = Vec::new();
    for _ in 0..50 {
        actions.extend(
            leftcar_tray_take_actions(EmptyInput {})
                .expect("actions")
                .actions,
        );
        if actions.len() >= count {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    actions
}

async fn menu_entries(connection: &zbus::Connection, service: &str) -> Vec<(i64, String)> {
    let layout = connection
        .call_method(
            Some(service),
            "/MenuBar",
            Some("com.canonical.dbusmenu"),
            "GetLayout",
            &(0i32, -1i32, Vec::<String>::new()),
        )
        .await
        .expect("GetLayout reply")
        .body()
        .deserialize::<(u32, LayoutNode)>()
        .expect("layout value");
    layout
        .1
        .2
        .iter()
        .filter_map(|child| {
            let raw = serde_json::to_value(&**child).ok()?;
            let id = raw["value"][0].as_i64()?;
            let label = raw["value"][1]["label"]["value"].as_str()?.to_string();
            Some((id, label))
        })
        .collect()
}

async fn raw_properties(connection: &zbus::Connection, service: &str) -> serde_json::Value {
    let all = connection
        .call_method(
            Some(service),
            "/StatusNotifierItem",
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &("org.kde.StatusNotifierItem"),
        )
        .await
        .expect("GetAll reply")
        .body()
        .deserialize::<HashMap<String, zbus::OwnedVariant>>()
        .expect("item properties");
    all.iter()
        .map(|(name, value)| (name.clone(), serde_json::to_value(&**value).expect("json")))
        .collect()
}

fn dot_pixel(properties: &serde_json::Value) -> serde_json::Value {
    let bytes = properties["IconPixmap"]["value"][0][2]
        .as_array()
        .expect("ARGB32 bytes");
    let start = (48 * 64 + 48) * 4;
    serde_json::Value::Array(bytes[start..start + 4].to_vec())
}

async fn click_menu_item(connection: &zbus::Connection, service: &str, id: i32) {
    connection
        .call_method(
            Some(service),
            "/MenuBar",
            Some("com.canonical.dbusmenu"),
            "Event",
            &(id, "clicked", zbus::Variant::from(0i32), 0u32),
        )
        .await
        .expect("menu item accepts the click");
}

#[test]
fn tray_registers_with_the_watcher_and_reports_menu_and_activation_actions() {
    let bus = SessionBus::start();
    unsafe {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &bus.1);
    }
    let (registered, registrations) = mpsc::channel();
    std::thread::spawn(move || {
        zbus::block_on(async {
            let _connection = zbus::connection::Builder::session()
                .name(WATCHER)
                .serve_at("/StatusNotifierWatcher", Watcher { registered })
                .build()
                .await
                .expect("watcher online");
            std::future::pending::<()>().await;
        });
    });
    for _ in 0..100 {
        if zbus::block_on(watcher_online()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        zbus::block_on(watcher_online()),
        "the mock watcher owns its name"
    );

    let sharing = TraySnapshotInput {
        title: "Leftcar Host".into(),
        detail: "sharing 1 screen".into(),
        sharing: true,
        show_label: "Manage screen sharing".into(),
        pairing_label: "Generate Pairing Code…".into(),
        stop_label: "Stop sharing".into(),
        quit_label: "Quit Leftcar Host".into(),
    };
    let outcome = leftcar_tray_update(sharing.clone()).expect("update result");
    assert!(
        outcome.ok,
        "tray must start on a session bus with a watcher: {}",
        outcome.detail
    );
    let service = registrations
        .recv_timeout(Duration::from_secs(10))
        .expect("the watcher receives the item registration");
    assert!(
        service.starts_with("org.kde.StatusNotifierItem-"),
        "{service}"
    );

    let connection = zbus::block_on(zbus::Connection::session()).expect("test bus");
    let item = zbus::block_on(zbus::Proxy::new(
        &connection,
        service.as_str(),
        "/StatusNotifierItem",
        "org.kde.StatusNotifierItem",
    ))
    .expect("item proxy");
    let title = zbus::block_on(item.get_property::<String>("Title")).expect("Title");
    let category = zbus::block_on(item.get_property::<String>("Category")).expect("Category");
    let status = zbus::block_on(item.get_property::<String>("Status")).expect("Status");
    let tooltip = zbus::block_on(item.get_property::<Tooltip>("ToolTip")).expect("ToolTip");
    let icons = zbus::block_on(item.get_property::<IconPixmaps>("IconPixmap")).expect("IconPixmap");
    let menu_path = zbus::block_on(item.get_property::<OwnedObjectPath>("Menu")).expect("Menu");
    assert_eq!(
        (title.as_str(), category.as_str(), status.as_str()),
        ("Leftcar Host", "ApplicationStatus", "Active")
    );
    assert_eq!(tooltip.2, "Leftcar Host");
    assert_eq!(tooltip.3, "sharing 1 screen");
    assert_eq!((icons[0].0, icons[0].1), (64, 64));
    assert_eq!(
        icons[0].2[(48 * 64 + 48) * 4..][..4],
        [0xFF, 0x50, 0x55, 0xBE]
    );
    assert_eq!(menu_path.as_str(), "/MenuBar");

    let menu = zbus::block_on(menu_entries(&connection, &service));
    assert_eq!(
        menu.iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>(),
        [
            "Manage screen sharing",
            "Generate Pairing Code…",
            "Stop sharing",
            "Quit Leftcar Host",
        ]
    );
    zbus::block_on(async {
        for (id, _) in &menu {
            click_menu_item(&connection, &service, i32::try_from(*id).expect("menu id")).await;
        }
        connection
            .call_method(
                Some(service.as_str()),
                "/StatusNotifierItem",
                Some("org.kde.StatusNotifierItem"),
                "Activate",
                &(0i32, 0i32),
            )
            .await
            .expect("Activate reply");
    });
    assert_eq!(
        drain_actions(5),
        [
            TrayAction::Show,
            TrayAction::Pairing,
            TrayAction::StopSharing,
            TrayAction::Quit,
            TrayAction::Activate,
        ]
    );

    let idle = TraySnapshotInput {
        sharing: false,
        detail: "running in background".into(),
        ..sharing
    };
    assert!(leftcar_tray_update(idle).expect("update result").ok);
    let live_dot = serde_json::json!([255, 80, 85, 190]);
    let mut settled = false;
    for _ in 0..40 {
        let properties = zbus::block_on(raw_properties(&connection, &service));
        if dot_pixel(&properties) != live_dot
            && properties["ToolTip"]["value"][3] == "running in background"
        {
            settled = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(settled, "icon and tooltip follow the idle update");
    let menu = zbus::block_on(menu_entries(&connection, &service));
    assert_eq!(
        menu.iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>(),
        [
            "Manage screen sharing",
            "Generate Pairing Code…",
            "Quit Leftcar Host",
        ]
    );
    zbus::block_on(async {
        for (id, _) in &menu {
            click_menu_item(&connection, &service, i32::try_from(*id).expect("menu id")).await;
        }
    });
    assert_eq!(
        drain_actions(3),
        [TrayAction::Show, TrayAction::Pairing, TrayAction::Quit]
    );
    drop(bus);
}
