//! What is installed: every copy of a tool, in the Mac's shared plug-ins folder and in the user's own.
use crate::{Places, catalog::Tool, cmp};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Copy { pub path: PathBuf, pub version: String }

pub fn scan(p: &Places, t: &Tool) -> Vec<Copy> {
    let mut v = vec![];
    for base in [&p.root, &p.home] {
        let paths: Vec<PathBuf> = if t.app { vec![base.join("Applications").join(format!("{}.app", t.file))] }
            else { [("VST3", "vst3"), ("CLAP", "clap"), ("Components", "component")].iter().map(|(d, e)| base.join("Library/Audio/Plug-Ins").join(d).join(format!("{}.{e}", t.file))).collect() };
        for path in paths { if let Some(version) = version(&path) { v.push(Copy { path, version }) } }
    }
    v
}

/// The oldest copy counts: one format left behind means there is something to update.
pub fn have(c: &[Copy]) -> Option<&str> { c.iter().map(|c| c.version.as_str()).min_by(|a, b| cmp(a, b)) }

pub fn version(bundle: &Path) -> Option<String> {
    let plist = bundle.join("Contents/Info.plist");
    let raw = std::fs::read(&plist).ok()?;
    let text = if raw.starts_with(b"bplist") { String::from_utf8_lossy(&std::process::Command::new("/usr/bin/plutil").args(["-convert", "xml1", "-o", "-"]).arg(&plist).output().ok()?.stdout).into_owned() } else { String::from_utf8_lossy(&raw).into_owned() };
    let after = text.split("<key>CFBundleShortVersionString</key>").nth(1)?;
    Some(after.split("<string>").nth(1)?.split("</string>").next()?.trim().to_string())
}
