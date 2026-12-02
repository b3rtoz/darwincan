// SPDX-License-Identifier: GPL-2.0-only

//! The names of hardware interfaces that their users chose, kept from one
//! run of the daemon to the next.
//!
//! As on Linux, a hardware interface is called the first `can<N>` that is
//! free when its adapter is found, and nothing is kept of that. A name
//! set by hand (`canctl link set <name> name <new name>`) is kept, as a
//! udev rule would keep it on Linux: the channel has it every time its
//! adapter is attached, and no other interface gets it meanwhile.
//!
//! A name is kept under the channel's identity: a line of text that says
//! which adapter and which of its channels it is (model, serial number,
//! channel; or where it is plugged in, for an adapter without a serial
//! number of its own).
//!
//! The file is a list of `name = identity` lines, and may be edited while
//! the daemon is stopped.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use darwincan_core::is_valid_ifname;

#[derive(Default)]
pub(crate) struct Names {
    /// Where the names are kept; `None` remembers them for this run only.
    path: Option<PathBuf>,
    /// Name and identity, in the order they were set.
    entries: Vec<(String, String)>,
}

/// The line that tells this file from the one darwinCAN 0.1.0 wrote, in
/// which every adapter ever attached had a line.
const MARKER: &str = "# darwinCAN interface names, version 2";

const HEADER: &str = "\
# Names given to CAN interfaces with 'canctl link set <name> name <new name>'.
# darwincand calls an adapter channel by the name on its line every time,
# and gives that name to nothing else. A channel with no line here is
# called the first can<N> that is free.
# Each line is: name = which channel it is. Remove one with
# 'canctl link forget <name>', or edit this file while the daemon is
# stopped (leave the first line as it is).
";

/// What an interface is to be called, and why not something lower.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Given {
    pub(crate) name: String,
    /// A lower `can<N>` that was passed over because it is kept, and the
    /// identity of the channel it is kept for.
    pub(crate) passed_over: Option<(String, String)>,
    /// The name kept for this channel, when an interface that is there
    /// has it and the channel could not.
    pub(crate) in_use: Option<String>,
}

/// What the name of the file ends in when it is copied before being
/// written anew for this version.
const BEFORE_UPGRADE: &str = "before-upgrade";

/// The most names that are kept. Far more than there are adapters, and
/// few enough that the list is quick to search and to send.
const MAX_KEPT: usize = 1024;

/// Whether text can be an identity in the file: on one line, with
/// nothing in it that would be read as something else, and not endless.
fn is_identity(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 256
        && text == text.trim()
        && !text.chars().any(|c| c.is_control() || c == '=')
}

/// Put `text` in the file at `path`.
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Written beside and moved into place, so that a daemon stopped in
    // the middle leaves the old list and not half of the new one.
    let beside = path.with_extension("new");
    fs::write(&beside, text)?;
    fs::rename(&beside, path)
}

/// Whether a name is one the daemon gives by itself.
fn is_numbered(name: &str) -> bool {
    name.strip_prefix("can")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

impl Names {
    /// The names kept in `path`. A file that is not there yet starts an
    /// empty list; lines that make no sense are left out. In a file
    /// written by darwinCAN 0.1.0 the `can<N>` names are left out too: it
    /// kept one for every adapter, chosen or not.
    ///
    /// A file that is there and cannot be read is left as it is: names
    /// are then kept for this run only, so that what it holds is not
    /// written over.
    pub(crate) fn load(path: &Path) -> Names {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                crate::backends::log(format!(
                    "cannot read {} ({e}): the names in it are not used, and a name \
                     given to an interface now is lost when the daemon stops",
                    path.display()
                ));
                return Names::default();
            }
        };
        let mut names = Names {
            path: Some(path.to_path_buf()),
            entries: Vec::new(),
        };
        let from_0_1 = !text.is_empty() && !text.lines().any(|line| line.trim() == MARKER);
        let mut left_out = 0;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((name, identity)) = line.split_once('=') else {
                continue;
            };
            let (name, identity) = (name.trim(), identity.trim());
            let known = names
                .entries
                .iter()
                .any(|(n, i)| n == name || i == identity);
            if !is_valid_ifname(name) || !is_identity(identity) || known {
                continue;
            }
            if from_0_1 && is_numbered(name) {
                left_out += 1;
                continue;
            }
            if names.entries.len() == MAX_KEPT {
                crate::backends::log(format!(
                    "{} holds more than {MAX_KEPT} names; the rest are not used",
                    path.display()
                ));
                break;
            }
            names.entries.push((name.to_string(), identity.to_string()));
        }
        if from_0_1 {
            // The file as it was stays beside the new one: its can<N>
            // lines are in no other place once it is written anew.
            let before = path.with_extension(BEFORE_UPGRADE);
            let copied = match fs::write(&before, &text) {
                Ok(()) => format!("the file as it was is in {}", before.display()),
                Err(e) => format!("no copy of the file as it was could be made ({e})"),
            };
            crate::backends::log(format!(
                "{} was written by an earlier version, which kept a name for every adapter: \
                 {left_out} can<N> name(s) are no longer kept, {} chosen name(s) are; {copied}",
                path.display(),
                names.entries.len()
            ));
            if let Err(e) = names.save() {
                crate::backends::log(format!("cannot write {} ({e})", path.display()));
            }
        }
        names
    }

    /// The file as it should be now: where it is and what it holds.
    /// `None` if the names are kept for this run only. Writing it is
    /// [`write`]'s part, so that it can be done with nothing locked.
    pub(crate) fn file(&self) -> Option<(PathBuf, String)> {
        let path = self.path.clone()?;
        let mut text = format!("{MARKER}\n{HEADER}");
        for (name, identity) in &self.entries {
            text.push_str(&format!("{name} = {identity}\n"));
        }
        Some((path, text))
    }

    fn save(&self) -> io::Result<()> {
        match self.file() {
            Some((path, text)) => write(&path, &text),
            None => Ok(()),
        }
    }

    /// The name for the channel with this identity: the one kept for it,
    /// or else the first `can<N>` that no interface has and that is kept
    /// for no other channel. `taken` says whether an interface with a
    /// name exists right now. Nothing is kept by this.
    pub(crate) fn name_for(&self, identity: &str, taken: impl Fn(&str) -> bool) -> Given {
        let mut in_use = None;
        if let Some((name, _)) = self.entries.iter().find(|(_, i)| i == identity) {
            if !taken(name) {
                return Given {
                    name: name.clone(),
                    passed_over: None,
                    in_use: None,
                };
            }
            // Something else has its name for now (it was written into
            // the file by hand, say): the name stays kept for next time.
            in_use = Some(name.clone());
        }
        let mut passed_over = None;
        let name = (0u32..)
            .map(|n| format!("can{n}"))
            .find(|n| {
                if taken(n) {
                    return false;
                }
                match self.entries.iter().find(|(kept, _)| kept == n) {
                    Some(entry) => {
                        passed_over.get_or_insert_with(|| entry.clone());
                        false
                    }
                    None => true,
                }
            })
            .expect("some can<N> name is free");
        Given {
            name,
            passed_over,
            in_use,
        }
    }

    /// The identity of the channel `name` is kept for, if that is another
    /// than `identity`.
    pub(crate) fn belongs_to_another(&self, name: &str, identity: Option<&str>) -> Option<&str> {
        self.entries
            .iter()
            .find(|(n, i)| n == name && Some(i.as_str()) != identity)
            .map(|(_, i)| i.as_str())
    }

    /// Keep `name` for the channel with this identity from now on.
    /// Returns whether that changes anything: the file is to be written
    /// then (see [`file`](Self::file)). An identity that could not be
    /// read back from the file is not kept.
    pub(crate) fn keep(&mut self, identity: &str, name: &str) -> bool {
        let kept = self.entries.iter().any(|(n, i)| n == name && i == identity);
        if kept || !is_identity(identity) {
            return false;
        }
        self.entries.retain(|(_, i)| i != identity);
        self.entries.push((name.to_string(), identity.to_string()));
        true
    }

    /// Keep `name` no longer. Returns the identity of the channel it was
    /// kept for, or `None` if it was not kept; the file is to be written
    /// if it was.
    pub(crate) fn forget(&mut self, name: &str) -> Option<String> {
        let at = self.entries.iter().position(|(n, _)| n == name)?;
        Some(self.entries.remove(at).1)
    }

    /// The names that are kept, each with the identity of its channel.
    pub(crate) fn kept(&self) -> &[(String, String)] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> bool {
        false
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("darwincan-names-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("interfaces")
    }

    /// Keep a name and write the file, as the daemon does.
    fn keep(names: &mut Names, identity: &str, name: &str) {
        assert!(names.keep(identity, name));
        names.save().unwrap();
    }

    fn forget(names: &mut Names, name: &str) -> Option<String> {
        let identity = names.forget(name);
        names.save().unwrap();
        identity
    }

    fn name(names: &Names, identity: &str, taken: impl Fn(&str) -> bool) -> String {
        names.name_for(identity, taken).name
    }

    #[test]
    fn a_name_that_was_not_chosen_is_not_kept() {
        let path = scratch("numbered");
        let names = Names::load(&path);
        assert_eq!(name(&names, "adapter A", none), "can0");
        // Nothing holds can0 for adapter A: whichever comes gets it.
        assert_eq!(name(&names, "adapter B", none), "can0");
        assert_eq!(name(&names, "adapter B", |n| n == "can0"), "can1");
        assert!(names.kept().is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn a_chosen_name_is_kept_and_held() {
        let path = scratch("chosen");
        let mut names = Names::load(&path);
        keep(&mut names, "adapter A", "chassis");
        // A numbered name can be chosen like any other.
        keep(&mut names, "adapter B", "can0");
        assert_eq!(
            names.belongs_to_another("chassis", Some("adapter B")),
            Some("adapter A")
        );
        assert_eq!(names.belongs_to_another("chassis", Some("adapter A")), None);
        assert_eq!(names.belongs_to_another("can1", None), None);

        let mut again = Names::load(&path);
        assert_eq!(name(&again, "adapter A", none), "chassis");
        // One that is away keeps its name from the others, who are told.
        assert_eq!(
            again.name_for("adapter C", none),
            Given {
                name: "can1".into(),
                passed_over: Some(("can0".into(), "adapter B".into())),
                in_use: None,
            }
        );
        assert_eq!(name(&again, "adapter B", |n| n == "can1"), "can0");

        // Another name for the same channel takes the place of the first.
        keep(&mut again, "adapter A", "body");
        assert_eq!(again.belongs_to_another("chassis", None), None);
        assert_eq!(name(&Names::load(&path), "adapter A", none), "body");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_name_that_is_forgotten_is_free_again() {
        let path = scratch("forget");
        let mut names = Names::load(&path);
        keep(&mut names, "adapter A", "can0");
        assert_eq!(name(&names, "adapter B", none), "can1");
        assert_eq!(forget(&mut names, "can0").as_deref(), Some("adapter A"));
        assert_eq!(forget(&mut names, "can0"), None);
        assert_eq!(name(&names, "adapter B", none), "can0");
        assert!(Names::load(&path).kept().is_empty());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_kept_name_in_use_by_something_else_stays_kept() {
        let mut names = Names::default();
        keep(&mut names, "adapter A", "chassis");
        // A virtual interface is called chassis just now.
        let taken = |name: &str| name == "chassis";
        assert_eq!(
            names.name_for("adapter A", taken),
            Given {
                name: "can0".into(),
                passed_over: None,
                in_use: Some("chassis".into()),
            }
        );
        assert_eq!(name(&names, "adapter A", none), "chassis");
    }

    #[test]
    fn a_file_edited_by_hand_is_read_with_care() {
        let path = scratch("edited");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "{MARKER}\n# a comment\n\n  body = adapter A  \nnot a line\nany = adapter B\n\
                 body = adapter C\nrear = adapter A\npowertrain=adapter D\ncan7 = adapter E\n"
            ),
        )
        .unwrap();
        let names = Names::load(&path);
        assert_eq!(name(&names, "adapter A", none), "body");
        // "any" is no name, and a name or a channel listed twice counts
        // the first time only.
        assert_eq!(name(&names, "adapter B", none), "can0");
        assert_eq!(name(&names, "adapter C", none), "can0");
        assert_eq!(name(&names, "adapter D", none), "powertrain");
        assert_eq!(name(&names, "adapter E", none), "can7");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_from_0_1_loses_its_numbered_names() {
        let path = scratch("upgrade");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "# Names of CAN interfaces, kept by darwincand so that each adapter channel\n\
             can0 = adapter A\nchassis = adapter B\ncan12 = adapter C\ncanal = adapter D\n",
        )
        .unwrap();
        let names = Names::load(&path);
        assert_eq!(
            names.kept(),
            [
                ("chassis".to_string(), "adapter B".to_string()),
                ("canal".to_string(), "adapter D".to_string())
            ]
        );
        // What it held is beside it, to the letter.
        let before = fs::read_to_string(path.with_extension(BEFORE_UPGRADE)).unwrap();
        assert!(
            before.ends_with("can12 = adapter C\ncanal = adapter D\n"),
            "{before}"
        );
        assert!(before.contains("can0 = adapter A"), "{before}");
        // The file is written anew, and what is in it now is all chosen.
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(MARKER), "{text}");
        let mut again = Names::load(&path);
        keep(&mut again, "adapter A", "can0");
        assert_eq!(Names::load(&path).kept().len(), 3);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let path = scratch("unreadable");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Not text: a byte that is no UTF-8.
        let held = [b"chassis = adapter A\n".as_slice(), &[0xFF, b'\n']].concat();
        fs::write(&path, &held).unwrap();
        let mut names = Names::load(&path);
        assert!(names.kept().is_empty());
        // What is kept now is for this run only, and the file stays.
        assert!(names.keep("adapter B", "body"));
        assert_eq!(names.file(), None);
        names.save().unwrap();
        assert_eq!(fs::read(&path).unwrap(), held);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn keeping_what_is_kept_changes_nothing() {
        let mut names = Names::default();
        assert!(names.keep("adapter A", "can0"));
        assert!(!names.keep("adapter A", "can0"));
        assert!(names.keep("adapter A", "chassis"));
        assert_eq!(names.kept().len(), 1);
        // An identity that would not survive the file is not kept.
        assert!(!names.keep("adapter = B", "can1"));
        assert!(!names.keep("adapter\nB", "can1"));
        assert_eq!(names.kept().len(), 1);
    }

    #[test]
    fn a_file_with_too_many_names_is_cut_short() {
        let path = scratch("many");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut text = format!("{MARKER}\n");
        for n in 0..MAX_KEPT + 10 {
            text.push_str(&format!("n{n} = adapter {n}\n"));
        }
        text.push_str(&format!("long = {}\n", "x".repeat(300)));
        fs::write(&path, text).unwrap();
        let names = Names::load(&path);
        assert_eq!(names.kept().len(), MAX_KEPT);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
