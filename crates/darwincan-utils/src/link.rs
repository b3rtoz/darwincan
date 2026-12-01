// SPDX-License-Identifier: MIT OR Apache-2.0

//! What `canctl` says of interfaces and of the names kept for adapters.

use darwincan::{Control, IfaceInfo, KeptName, Result};

pub fn port_warning(kept: &KeptName) -> String {
    format!(
        "{} is kept for {}: the adapter has no serial number, so the name \
         belongs to that USB port. In another port the adapter gets another name.",
        kept.name, kept.adapter
    )
}

/// What `show` says after an interface whose name is kept.
pub fn kept_note(kept: &KeptName) -> &'static str {
    if kept.by_port {
        "  (name kept for this USB port)"
    } else {
        "  (name kept)"
    }
}

/// The line `show` prints for a name kept for an adapter that is away.
pub fn away_line(kept: &KeptName) -> String {
    format!(
        "{:<8} {:<10} not plugged in  [{}]",
        kept.name, "kept", kept.adapter
    )
}

pub fn describe(iface: &IfaceInfo) -> String {
    let settings = iface.config.map(|c| {
        let mut s = format!("{} bit/s", c.bitrate);
        if let Some(d) = c.data_bitrate {
            s.push_str(&format!(", data {d} bit/s"));
        }
        if c.listen_only {
            s.push_str(", listen-only");
        }
        s
    });
    match (iface.up, settings) {
        (true, Some(s)) => format!("up, {s}"),
        (true, None) => "up".to_string(),
        (false, Some(s)) => format!("down ({s})"),
        (false, None) => "down".to_string(),
    }
}

/// The lines `canctl link show` prints: the interfaces, each marked if
/// its name is kept, and then the names kept for adapters that are not
/// plugged in. With `only`, the line of that interface alone, or `None`
/// if there is no such interface.
pub fn listing(ctl: &Control, only: Option<&str>) -> Result<Option<Vec<String>>> {
    let mut ifaces = ctl.interfaces()?;
    if let Some(name) = only {
        ifaces.retain(|i| i.name == name);
        if ifaces.is_empty() {
            return Ok(None);
        }
    }
    let kept = ctl.kept_names()?;
    let mut lines = Vec::new();
    for iface in &ifaces {
        let mut line = format!("{:<8} {:<10} {}", iface.name, iface.kind, describe(iface));
        if !iface.description.is_empty() {
            line.push_str(&format!("  [{}]", iface.description));
        }
        if let Some(kept) = kept.iter().find(|k| k.attached && k.name == iface.name) {
            line.push_str(kept_note(kept));
        }
        lines.push(line);
    }
    if only.is_none() {
        lines.extend(kept.iter().filter(|k| !k.attached).map(away_line));
    }
    Ok(Some(lines))
}

/// What to tell someone who has just given the interface `name` its
/// name, if that name stays with a USB port and not with the adapter.
pub fn port_warning_for(ctl: &Control, name: &str) -> Result<Option<String>> {
    Ok(ctl
        .kept_names()?
        .iter()
        .find(|k| k.name == name && k.by_port && k.attached)
        .map(port_warning))
}
