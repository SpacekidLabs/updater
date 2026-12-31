//! Everything but the window: which plugins are installed, what is out, and how an update gets in.
pub mod book;
pub mod catalog;
pub mod crash;
pub mod install;
pub mod messages;
pub mod news;
pub mod notes;
pub mod own;
pub mod pictures;
pub mod releases;
pub mod scan;

use std::path::PathBuf;

/// Where plugins live, and the site that knows every release. `SKL_ROOT=<folder>` makes the whole app work inside that
/// folder and never ask for a password (tests); only then does `UPDATER_SITE` name another site.
#[derive(Clone, Debug)]
pub struct Places { pub root: PathBuf, pub home: PathBuf, pub test: bool, pub site: String }
impl Places {
    pub fn new() -> Self {
        let live = || "https://spacekidlabs.com".to_string();
        match std::env::var_os("SKL_ROOT") {
            Some(r) => { let root = PathBuf::from(r); Places { home: root.join("home"), root, test: true, site: std::env::var("UPDATER_SITE").unwrap_or_else(|_| live()) } }
            None => Places { root: "/".into(), home: std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default(), test: false, site: live() },
        }
    }
    pub fn support(&self) -> PathBuf { self.home.join("Library/Application Support/SpaceKidLabs/Updater") }
}
impl Default for Places { fn default() -> Self { Self::new() } }

/// "0.10.0" is newer than "0.9.0"; a leading v and anything after - or + don't count.
pub fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let p = |v: &str| { let mut n: Vec<u64> = v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("").split('.').map(|x| x.parse().unwrap_or(0)).collect(); n.resize(n.len().max(4), 0); n };
    p(a).cmp(&p(b))
}
