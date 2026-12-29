//! Devices for the tests of the modules that work from devices.

use crate::declaration::{Access, Device, Gadget, HostTable};

/// A device named `w` at `path`, with one block gadget of `serial` when given.
pub(crate) fn dev(path: &str, serial: Option<&str>) -> Device {
    let gadget = serial.map(|s| Gadget {
        serial: s.into(),
        access: vec![Access::Block],
        net_name: None,
        net_address: None,
        net_label: None,
        usb_id: None,
    });
    Device {
        path: path.into(),
        codename: "w".into(),
        host: HostTable {
            watch: false,
            modules: vec![],
            commands: vec![],
            targets: vec![],
            gadget: gadget.into_iter().collect(),
        },
        lpoco_pin: None,
        fastboot_serial: None,
        usb_address: None,
        shell_port: None,
        boot_gadget: None,
        pieces: Vec::new(),
        user_configs: Vec::new(),
    }
}
