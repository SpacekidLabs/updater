//! What there is and what is out: asked once from the site for all tools, or from GitHub for a tool the site has no answer for. Kept on disk
//! so the app also opens without a connection.
use crate::{Places, catalog::{self, ME, Tool, tools}, cmp};
use serde::Deserialize;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, process::Command};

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

/// `-q`: the user's own .curlrc has no say here.
pub(crate) fn curl(p: &Places) -> Command {
    let mut c = Command::new("/usr/bin/curl");
    c.args(["-q", "-sS", "-A", "updater"]);
    if !p.test { c.args(["--proto", "=https"]); }
    c
}
/// Gets `url` into `to` unless it is still what `tag` stands for. Gives back the status and, with a new file, its tag.
/// By hand, because the curl of macOS 11 has no --etag-save.
pub(crate) fn if_new(p: &Places, url: &str, tag: &Path, to: &Path, more: &[&str]) -> (String, Option<String>) {
    let head = to.with_extension("head");
    let mut c = curl(p);
    if let Some(t) = fs::read_to_string(tag).ok().filter(|t| !t.trim().is_empty() && !t.trim().contains(char::is_control)) { c.arg("-H").arg(format!("If-None-Match: {}", t.trim())); }
    let code = c.args(["-L", "-m", "20", "-w", "%{http_code}"]).args(more).arg("-D").arg(&head).arg("-o").arg(to).arg(url).stderr(std::process::Stdio::null()).output().map(|o| if o.status.success() { String::from_utf8_lossy(&o.stdout).trim().to_string() } else { String::new() }).unwrap_or_default();
    let new = fs::read_to_string(&head).ok().and_then(|h| h.lines().rev().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("etag")).map(|(_, v)| v.trim().to_string())));
    let _ = fs::remove_file(&head);
    (code, new)
}

/// An answer is good for an hour, or a minute when the user pressed "check again" (`now`).
fn fresh(p: &Places, t: &Tool, now: bool) -> bool {
    let age = fs::metadata(kept(p, t)).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
    age.is_some_and(|e| e.as_secs() < if now { 60 } else { 3600 }) && !cached(p, t).is_empty()
}

/// One question to the site for everything (worker/updates.ts there): the list of tools, and each one's releases, which are
/// kept as if GitHub had sent them, so `fetch` finds them fresh. Nothing is kept when the site can't answer, and `fetch`
/// then asks GitHub. None = no answer; otherwise the list, if there was a new look at it.
pub fn ask_site(p: &Places, now: bool) -> Option<Option<Vec<Tool>>> {
    #[derive(Deserialize)]
    struct All { list: Option<serde_json::Value>, tools: HashMap<String, serde_json::Value> }
    // a list kept by an app from before the banner has none of what the banner says, however fresh it is
    let whole = tools().iter().any(|t| !t.since.is_empty());
    if whole && tools().iter().all(|t| fresh(p, t, now)) { return Some(None) }
    let out = curl(p).args(["-f", "-m", "20", "--max-filesize", "5000000", "--compressed"]).arg(format!("{}/api/updates", p.site)).output().ok()?;
    if !out.status.success() || fs::create_dir_all(p.support().join("releases")).is_err() { return None }
    let all: All = serde_json::from_slice(&out.stdout).ok()?;
    let raw = all.list.and_then(|l| serde_json::to_vec(&l).ok());
    let list = raw.as_deref().and_then(catalog::parse);
    if list.is_some() && let Some(j) = &raw { catalog::keep(p, j) }
    let mut any = false;
    for t in list.as_deref().unwrap_or(tools()).iter().chain([&ME]) {
        let Some(j) = all.tools.get(t.slug).and_then(|v| serde_json::to_vec(v).ok()) else { continue };
        if parse(&j, t).is_none_or(|v| v.is_empty()) { continue }
        let new = kept(p, t).with_extension("site");
        any = true;
        // GitHub's tag belongs to GitHub's own answer
        if fs::write(&new, &j).is_ok() && fs::rename(&new, kept(p, t)).is_ok() { let _ = fs::remove_file(kept(p, t).with_extension("etag")); }
    }
    any.then_some(list)
}

/// The site's picture of each tool, kept as a JPEG at most `WIDE` pixels wide. Only a picture that changed is sent again.
/// `new` is told the slug of each one that came in.
pub fn pictures(p: &Places, new: impl Fn(&'static str)) {
    let dir = p.support().join("pictures");
    if fs::create_dir_all(&dir).is_err() { return }
    for t in tools() {
        let (tag, got) = (dir.join(format!("{}.etag", t.slug)), dir.join(format!("{}.new", t.slug)));
        if !picture(p, t).exists() { let _ = fs::remove_file(&tag); }
        let (code, tag_new) = if_new(p, &format!("{}/tools/{}.webp", p.site, t.slug), &tag, &got, &["--max-filesize", "4000000"]);
        if code == "200" && let Some(j) = fs::read(&got).ok().and_then(|b| shrink(&b)) && fs::write(dir.join("part"), j).is_ok() && fs::rename(dir.join("part"), picture(p, t)).is_ok() {
            let _ = match tag_new { Some(t) => fs::write(&tag, t), None => fs::remove_file(&tag) };
            new(t.slug)
        }
        let _ = fs::remove_file(&got);
    }
}
pub fn picture(p: &Places, t: &Tool) -> PathBuf { p.support().join(format!("pictures/{}.jpg", t.slug)) }
/// As wide as the banner of a new plugin draws it, on a Retina screen.
const WIDE: u32 = 1280;
fn shrink(webp: &[u8]) -> Option<Vec<u8>> {
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(webp), image::ImageFormat::WebP);
    let mut l = image::Limits::default();
    (l.max_image_width, l.max_image_height) = (Some(6000), Some(6000));
    r.limits(l);
    let im = r.decode().ok()?;
    let mut im = if im.width() > WIDE { im.resize(WIDE, 6000, image::imageops::FilterType::Lanczos3) } else { im }.to_rgba8();
    // see-through corners get the colour just inside them, so no other colour shines through
    let (w, h) = im.dimensions();
    if w < 40 || h < 40 { return None }
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        let c = im.get_pixel(x, y).0;
        if c[3] < 255 { let e = im.get_pixel(if x < w / 2 { 24 } else { w - 25 }, if y < h / 2 { 3 } else { h - 4 }).0; let a = c[3] as u32; im.put_pixel(x, y, image::Rgba([0, 1, 2, 3].map(|k| if k == 3 { 255 } else { ((c[k] as u32 * a + e[k] as u32 * (255 - a)) / 255) as u8 }))); }
    }
    let mut out = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgba8(im).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)).ok()?;
    Some(out.into_inner())
}

/// This app's own releases. GitHub is only asked when the site gave no answer at all: until the app is out, neither knows it.
pub fn own(p: &Places, site: bool, now: bool) -> Vec<Release> { if site { cached(p, &ME) } else { fetch(p, &ME, now).unwrap_or_else(|_| cached(p, &ME)) } }

/// The releases of one tool: what is kept when it is fresh, otherwise GitHub's answer. GitHub answers 60 questions an hour
/// per connection, which is why the site is asked first.
pub fn fetch(p: &Places, t: &Tool, now: bool) -> Result<Vec<Release>, String> {
    let dir = p.support().join("releases");
    if fresh(p, t, now) { return Ok(cached(p, t)) }
    fs::create_dir_all(&dir).map_err(|_| "Can't write to your Library folder")?;
    let (keep, tag, new) = (dir.join(format!("{}.json", t.repo)), dir.join(format!("{}.etag", t.repo)), dir.join(format!("{}.new", t.repo)));
    if !keep.exists() { let _ = fs::remove_file(&tag); }
    let (code, tag_new) = if_new(p, &format!("https://api.github.com/repos/SpacekidLabs/{}/releases?per_page=60", t.repo), &tag, &new, &["-H", "Accept: application/vnd.github+json"]);
    let r = match code.as_str() {
        "304" => { let _ = fs::File::options().append(true).open(&keep).and_then(|f| f.set_modified(std::time::SystemTime::now())); Ok(cached(p, t)) }
        "200" => match fs::read(&new).ok().and_then(|j| parse(&j, t)) {
            Some(v) => { if fs::rename(&new, &keep).is_ok() { let _ = match tag_new { Some(t) => fs::write(&tag, t), None => fs::remove_file(&tag) }; } Ok(v) }
            None => Err("GitHub's answer could not be read".into()),
        },
        "403" | "429" => Err("Too many checks. Try again in an hour".into()),
        "" | "000" => Err("No connection. Try again".into()),
        c => Err(format!("GitHub answered {c}")),
    };
    let _ = fs::remove_file(&new);
    r
}
