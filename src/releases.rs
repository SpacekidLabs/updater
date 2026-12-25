//! What is out: asked once from the site for all tools, or from GitHub for a tool the site has no answer for. Kept on disk
//! so the app also opens without a connection.
use crate::{Places, catalog::{TOOLS, Tool}, cmp};
use serde::Deserialize;
use std::{collections::HashMap, fs, path::PathBuf, process::Command};

#[derive(Clone, Debug)]
pub struct Release { pub version: String, pub date: String, pub notes: String, pub file: Option<File> }
#[derive(Clone, Debug)]
pub struct File { pub name: String, pub url: String, pub size: u64, pub sha256: Option<String> }

#[derive(Deserialize)]
struct Raw { tag_name: String, published_at: Option<String>, body: Option<String>, draft: bool, prerelease: bool, assets: Vec<Asset> }
#[derive(Deserialize)]
struct Asset { name: String, browser_download_url: String, size: u64, digest: Option<String> }

/// Newest first. Test builds (pre-releases) are left out.
pub fn parse(json: &[u8], t: &Tool) -> Option<Vec<Release>> {
    let ext = if t.app { ".dmg" } else { ".pkg" };
    let home = format!("https://github.com/SpacekidLabs/{}/releases/download/", t.repo);
    let mut v: Vec<Release> = serde_json::from_slice::<Vec<Raw>>(json).ok()?.into_iter().filter(|r| !r.draft && !r.prerelease).map(|r| Release {
        version: r.tag_name.trim_start_matches(['v', 'V']).to_string(),
        date: r.published_at.unwrap_or_default().chars().take(10).collect(),
        notes: r.body.unwrap_or_default(),
        file: r.assets.into_iter().find(|a| a.name.ends_with(ext) && a.browser_download_url.starts_with(&home)).map(|a| File { name: a.name, url: a.browser_download_url, size: a.size, sha256: a.digest.and_then(|d| d.strip_prefix("sha256:").map(str::to_string)) }),
    }).collect();
    v.sort_by(|a, b| cmp(&b.version, &a.version));
    Some(v)
}

fn kept(p: &Places, t: &Tool) -> PathBuf { p.support().join(format!("releases/{}.json", t.repo)) }
pub fn cached(p: &Places, t: &Tool) -> Vec<Release> { fs::read(kept(p, t)).ok().and_then(|j| parse(&j, t)).unwrap_or_default() }

/// An answer is good for an hour, or a minute when the user pressed "check again" (`now`).
fn fresh(p: &Places, t: &Tool, now: bool) -> bool {
    let age = fs::metadata(kept(p, t)).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
    age.is_some_and(|e| e.as_secs() < if now { 60 } else { 3600 }) && !cached(p, t).is_empty()
}

/// One question to the site for every tool (worker/updates.ts there). Each tool's part is kept as if GitHub had sent it,
/// so `fetch` finds it fresh. Nothing is kept when the site can't answer, and `fetch` then asks GitHub.
pub fn ask_site(p: &Places, now: bool) {
    #[derive(Deserialize)]
    struct All { tools: HashMap<String, serde_json::Value> }
    if TOOLS.iter().all(|t| fresh(p, t, now)) { return }
    let mut c = Command::new("/usr/bin/curl");
    if !p.test { c.args(["--proto", "=https"]); }
    let Ok(out) = c.args(["-sSf", "-m", "20", "--max-filesize", "5000000", "--compressed", "-A", "updater"]).arg(format!("{}/api/updates", p.site)).output() else { return };
    if !out.status.success() || fs::create_dir_all(p.support().join("releases")).is_err() { return }
    let Ok(all) = serde_json::from_slice::<All>(&out.stdout) else { return };
    for t in TOOLS.iter() {
        let Some(j) = all.tools.get(t.slug).and_then(|v| serde_json::to_vec(v).ok()) else { continue };
        if parse(&j, t).is_none_or(|v| v.is_empty()) { continue }
        let new = kept(p, t).with_extension("site");
        // GitHub's tag belongs to GitHub's own answer
        if fs::write(&new, &j).is_ok() && fs::rename(&new, kept(p, t)).is_ok() { let _ = fs::remove_file(kept(p, t).with_extension("etag")); }
    }
}

/// The releases of one tool: what is kept when it is fresh, otherwise GitHub's answer. GitHub answers 60 questions an hour
/// per connection, which is why the site is asked first.
pub fn fetch(p: &Places, t: &Tool, now: bool) -> Result<Vec<Release>, String> {
    let dir = p.support().join("releases");
    if fresh(p, t, now) { return Ok(cached(p, t)) }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (keep, tag, new) = (dir.join(format!("{}.json", t.repo)), dir.join(format!("{}.etag", t.repo)), dir.join(format!("{}.new", t.repo)));
    if !keep.exists() { let _ = fs::remove_file(&tag); }
    let mut c = Command::new("/usr/bin/curl");
    c.args(["-sSL", "-m", "20", "-A", "updater", "-H", "Accept: application/vnd.github+json", "-w", "%{http_code}"]).arg("--etag-compare").arg(&tag).arg("-o").arg(&new);
    // the tag is only kept with the answer it belongs to
    let tag_new = dir.join(format!("{}.etag.new", t.repo));
    c.arg("--etag-save").arg(&tag_new).arg(format!("https://api.github.com/repos/SpacekidLabs/{}/releases?per_page=60", t.repo));
    let out = c.output().map_err(|e| e.to_string())?;
    let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let r = match code.as_str() {
        "304" => { let _ = fs::File::options().append(true).open(&keep).and_then(|f| f.set_modified(std::time::SystemTime::now())); Ok(cached(p, t)) }
        "200" => match fs::read(&new).ok().and_then(|j| parse(&j, t)) {
            Some(v) => { let _ = fs::rename(&new, &keep); let _ = fs::rename(&tag_new, &tag); Ok(v) }
            None => Err("GitHub's answer could not be read".into()),
        },
        "403" | "429" => Err("Too many checks. Try again in an hour".into()),
        "" | "000" => Err("No connection. Try again".into()),
        c => Err(format!("GitHub answered {c}")),
    };
    let _ = (fs::remove_file(&new), fs::remove_file(&tag_new));
    r
}
