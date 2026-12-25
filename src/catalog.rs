//! The released tools. The site sends the list (`/api/updates`, from the data behind its /tools page), so a new release
//! turns up here by itself. The ones built in are for the first start and for no connection.
use crate::Places;
use serde::Deserialize;
use std::{fs, sync::RwLock};

#[derive(Debug)]
pub struct Tool {
    pub slug: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    /// The file name without .vst3 / .clap / .component / .app
    pub file: &'static str,
    pub app: bool,
    /// Its own light in the dark window.
    pub glow: u32,
    /// The built-in picture; the site's is kept on disk (`releases::pictures`). Empty for a tool that came from the site.
    pub shot: &'static [u8],
}
impl PartialEq for Tool { fn eq(&self, o: &Self) -> bool { (self.slug, self.name, self.repo, self.file, self.app, self.glow) == (o.slug, o.name, o.repo, o.file, o.app, o.glow) } }

static NOW: RwLock<&'static [Tool]> = RwLock::new(&BUILT_IN);
/// The tools of this moment. It only changes through `set`, which the window calls while nothing is being installed.
pub fn tools() -> &'static [Tool] { *NOW.read().unwrap() }
pub fn set(v: Vec<Tool>) { *NOW.write().unwrap() = Vec::leak(v) }

fn kept(p: &Places) -> std::path::PathBuf { p.support().join("tools.json") }
/// The list from the last answer.
pub fn last(p: &Places) -> Option<Vec<Tool>> { parse(&fs::read(kept(p)).ok()?) }
pub fn keep(p: &Places, json: &[u8]) { let _ = fs::write(kept(p), json); }

/// Reads the site's list. A name that could lead outside the plug-in folders or to somebody else's repository is left out.
/// Sorted by name. None when there is nothing in it.
pub fn parse(json: &[u8]) -> Option<Vec<Tool>> {
    #[derive(Deserialize)]
    struct Raw { slug: String, name: String, repo: String, file: String, app: bool, glow: String }
    let word = |s: &str| !s.is_empty() && s.len() <= 60 && !s.starts_with(['.', '-']) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    let text = |s: &str| !s.trim().is_empty() && s.chars().count() <= 60 && !s.starts_with(['.', '-']) && !s.chars().any(|c| c.is_control() || "/\\:".contains(c));
    let leak = |s: String| -> &'static str { s.leak() };
    let mut v: Vec<Tool> = serde_json::from_slice::<Vec<serde_json::Value>>(json).ok()?.into_iter().filter_map(|r| serde_json::from_value::<Raw>(r).ok())
        .filter(|r| word(&r.slug) && word(&r.repo) && text(&r.name) && text(&r.file) && r.slug != ME.slug).map(|r| {
            // the colours chosen for this window stay
            let own = BUILT_IN.iter().find(|t| t.slug == r.slug);
            let glow = own.map(|t| t.glow).or_else(|| u32::from_str_radix(r.glow.trim_start_matches('#'), 16).ok()).unwrap_or(0xffffff) & 0xffffff;
            Tool { glow, app: r.app, shot: own.map_or(&[], |t| t.shot), slug: leak(r.slug), name: leak(r.name), repo: leak(r.repo), file: leak(r.file) }
        }).collect();
    v.sort_by_key(|t| t.name.to_lowercase());
    v.dedup_by(|a, b| a.slug == b.slug);
    (!v.is_empty()).then_some(v)
}

macro_rules! tool {
    ($slug:literal, $name:literal, $repo:literal, $file:literal, $app:literal, $glow:literal) => {
        Tool { slug: $slug, name: $name, repo: $repo, file: $file, app: $app, glow: $glow, shot: include_bytes!(concat!("../assets/shots/", $slug, ".jpg")) }
    };
}
/// What the app knows without a connection. The site's list takes over as soon as it has been read once.
pub static BUILT_IN: [Tool; 12] = [
    tool!("alias", "ALIAS", "alias", "ALIAS", false, 0xff5d63),
    tool!("alias-filter", "ALIAS FILTER", "alias-filter", "ALIAS FILTER", false, 0x6f8bff),
    tool!("bird", "BIRD", "bird-synth", "BIRD", false, 0x5fd0a8),
    tool!("coil", "COIL", "coil", "COIL", false, 0xff7a45),
    tool!("fax", "FAX", "fax", "FAX", false, 0x38cdbb),
    // GENDY's bundles are still called GENDY-1.
    tool!("gendy", "GENDY", "gendy", "GENDY-1", false, 0x8fdcf7),
    tool!("granular-drums", "Granular Drums", "granular-drums", "Granular Drums", false, 0xffd24f),
    tool!("odd-diode", "ODD DIODE", "odd-diode", "ODD DIODE", false, 0xb79cf0),
    tool!("phaser", "PHASER", "phaser", "PHASER", false, 0xc9e368),
    tool!("pv-synth", "PV Synth", "pv-synth", "PV Synth", false, 0xffb84d),
    tool!("squigs", "Squigs", "squigs", "Squigs", true, 0xc9c9cf),
    tool!("weird-fuzz", "WEIRD FUZZ", "weird-fuzz", "WEIRD FUZZ", false, 0xff6a4f),
];
/// This app itself. Not in the list: it has its own line in the window (`own`).
pub static ME: Tool = Tool { slug: "updater", name: "SpaceKidLabs", repo: "updater", file: "SpaceKidLabs", app: true, glow: 0xff6a33, shot: &[] };
