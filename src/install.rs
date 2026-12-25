//! Downloads updates, checks they are ours, and installs them with one password for all.
use crate::{Places, catalog::{Tool, tools}, releases::File, scan};
use std::{fs, io, path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc::Sender}, thread::sleep, time::Duration};

/// The Apple team every installer and app of ours is signed by.
const TEAM: &str = "86824VTUD6";

#[derive(Clone, Debug, PartialEq)]
pub enum Step { Waiting, Loading(u64), Ready, Installing, Done, Failed(String) }
#[derive(Clone, Debug)]
pub enum Msg {
    Step(usize, Step),
    /// Every download is in and macOS now asks for the password.
    Password,
    /// The run is over. The text is something the user has to do or know.
    End(Option<String>),
}
#[derive(Clone, Debug)]
pub struct Job { pub tool: usize, pub version: String, pub file: File }

pub fn run(p: Places, jobs: Vec<Job>, stop: Arc<AtomicBool>, tx: Sender<Msg>, wake: impl Fn()) {
    let say = |m| { let _ = tx.send(m); wake() };
    let dir = p.support().join("downloads");
    let _ = fs::create_dir_all(&dir);
    tidy(&dir);
    let mut ready: Vec<(&Job, PathBuf, String)> = vec![];
    for j in &jobs {
        if stop.load(Relaxed) { break }
        say(Msg::Step(j.tool, Step::Loading(0)));
        let r = download(&dir, &j.file, &stop, |n| say(Msg::Step(j.tool, Step::Loading(n)))).and_then(|f| { let sum = check(&f, &tools()[j.tool], &j.file)?; Ok((f, sum)) });
        match r {
            Ok((f, sum)) => { say(Msg::Step(j.tool, Step::Ready)); ready.push((j, f, sum)) }
            Err(_) if stop.load(Relaxed) => {}
            Err(e) => say(Msg::Step(j.tool, Step::Failed(e))),
        }
    }
    if stop.load(Relaxed) { return say(Msg::End(None)) }
    let users = in_use(&p, &ready.iter().map(|r| r.0.tool).collect::<Vec<_>>());
    let mut done = vec![];
    for (j, f, _) in ready.iter().filter(|r| tools()[r.0.tool].app) {
        say(Msg::Step(j.tool, Step::Installing));
        match install_app(&p, &tools()[j.tool], f) { Ok(()) => { done.push(j.tool); say(Msg::Step(j.tool, Step::Done)) } Err(e) => say(Msg::Step(j.tool, Step::Failed(e))) }
    }
    let pkgs: Vec<_> = ready.iter().filter(|r| !tools()[r.0.tool].app).collect();
    let mut end = None;
    if !pkgs.is_empty() && !stop.load(Relaxed) {
        for r in &pkgs { say(Msg::Step(r.0.tool, Step::Installing)) }
        say(Msg::Password);
        let script = script(&p, &pkgs.iter().map(|r| (tools()[r.0.tool].slug, r.1.as_path(), r.2.as_str())).collect::<Vec<_>>());
        match as_admin(&p, &script) {
            Ok(out) => for r in &pkgs {
                let slug = tools()[r.0.tool].slug;
                let said = out.lines().any(|l| l == format!("ok {slug}"));
                // what counts is what is on the disk now
                let copies = scan::scan(&p, &tools()[r.0.tool]);
                if said && scan::have(&copies) == Some(r.0.version.as_str()) { done.push(r.0.tool); say(Msg::Step(r.0.tool, Step::Done)) }
                else { say(Msg::Step(r.0.tool, Step::Failed(if said { "An older copy is still there".into() } else { "The installer stopped".into() }))) }
            },
            Err(e) => { end = Some(if done.is_empty() { format!("Nothing was installed: {e}") } else { format!("The plugins were not installed: {e}") }); for r in &pkgs { say(Msg::Step(r.0.tool, Step::Waiting)) } }
        }
    }
    for r in &ready { if done.contains(&r.0.tool) { let _ = fs::remove_file(&r.1); } }
    if end.is_none() {
        let mut hosts: Vec<String> = users.into_iter().filter(|u| done.contains(&u.0)).map(|u| u.1).collect();
        hosts.sort(); hosts.dedup();
        if !hosts.is_empty() { end = Some(format!("Restart {} to use the new version{}.", hosts.join(" and "), if done.len() == 1 { "" } else { "s" })) }
    }
    say(Msg::End(end));
}

/// Downloads that were never installed don't stay for ever.
pub(crate) fn tidy(dir: &Path) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        if f.metadata().ok().and_then(|m| m.modified().ok()?.elapsed().ok()).is_some_and(|e| e.as_secs() > 7 * 86400) { let _ = fs::remove_file(f.path()); }
    }
}

fn sha256(f: &Path) -> Option<String> { String::from_utf8_lossy(&Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(f).output().ok()?.stdout).split_whitespace().next().map(str::to_string) }

pub(crate) fn download(dir: &Path, f: &File, stop: &AtomicBool, said: impl Fn(u64)) -> Result<PathBuf, String> {
    let to = dir.join(Path::new(&f.name).file_name().ok_or("Bad file name")?);
    if f.sha256.is_some() && sha256(&to) == f.sha256 { said(f.size); return Ok(to) }
    let part = to.with_extension("part");
    let _ = fs::remove_file(&part);
    let mut c = Command::new("/usr/bin/curl").args(["-q", "-sSfL", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "30", "-A", "updater", "-o"]).arg(&part).arg(&f.url).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let ok = loop {
        if stop.load(Relaxed) { let _ = c.kill(); let _ = c.wait(); let _ = fs::remove_file(&part); return Err("Stopped".into()) }
        if let Some(s) = c.try_wait().map_err(|e| e.to_string())? { break s.success() }
        said(fs::metadata(&part).map(|m| m.len()).unwrap_or(0));
        sleep(Duration::from_millis(80));
    };
    if !ok { let _ = fs::remove_file(&part); return Err("The download stopped. Check the connection".into()) }
    said(f.size);
    fs::rename(&part, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Right size, right checksum, signed by us and notarized by Apple. Gives back the checksum. A file that fails is deleted.
pub fn check(f: &Path, t: &Tool, want: &File) -> Result<String, String> {
    let bad = |why: &str| { let _ = fs::remove_file(f); Err(why.to_string()) };
    if fs::metadata(f).map(|m| m.len()).ok() != Some(want.size) { return bad("The download is not complete") }
    let Some(sum) = sha256(f) else { return bad("The download could not be read") };
    if want.sha256.as_ref().is_some_and(|w| *w != sum) { return bad("The download is damaged") }
    if !t.app && !signed_pkg(f) { return bad("The installer is not signed by SpaceKidLabs") }
    Ok(sum)
}
fn signed_pkg(f: &Path) -> bool {
    let sig = Command::new("/usr/sbin/pkgutil").arg("--check-signature").arg(f).output();
    let ours = sig.is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).lines().any(|l| l.trim().starts_with("1. Developer ID Installer:") && l.trim().ends_with(&format!("({TEAM})"))));
    ours && Command::new("/usr/sbin/spctl").args(["--assess", "--type", "install"]).arg(f).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn q(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }

/// The one script that runs as root. Each package is copied to a folder only root can write to and its checksum compared
/// again there, so nothing can swap it between the check and the install.
fn script(p: &Places, pkgs: &[(&str, &Path, &str)]) -> String {
    let install = if p.test {
        // tests: unpack into the test folder and clear the test home the way the packages' own postinstall does
        format!("R={}; /usr/sbin/pkgutil --expand-full \"$1\" \"$d/x\" && for s in \"$d\"/x/*.pkg; do /usr/bin/ditto \"$s/Payload\" \"$R\" || return 1; done && (cd \"$R/Library/Audio/Plug-Ins\" && for b in \"$d\"/x/plugins.pkg/Payload/Library/Audio/Plug-Ins/*/*; do rm -rf \"$R/home/Library/Audio/Plug-Ins/$(basename \"$(dirname \"$b\")\")/$(basename \"$b\")\"; done); r=$?; rm -rf \"$d/x\"; return $r", q(&p.root.to_string_lossy()))
    } else { "/usr/sbin/installer -pkg \"$1\" -target / >/dev/null 2>&1".to_string() };
    let mut s = format!("PATH=/usr/bin:/bin:/usr/sbin:/sbin; export PATH; umask 022\nd=$(mktemp -d /private/tmp/skl-update.XXXXXX) || exit 1\nchmod 700 \"$d\"\ntrap 'rm -rf \"$d\"' EXIT\nput() {{ {install}\n}}\none() {{\n  cp \"$2\" \"$d/$1.pkg\" && [ \"$(shasum -a 256 \"$d/$1.pkg\" | cut -d' ' -f1)\" = \"$3\" ] && put \"$d/$1.pkg\" && echo \"ok $1\" || echo \"failed $1\"\n  rm -f \"$d/$1.pkg\"\n}}\n");
    for (slug, path, sum) in pkgs { s += &format!("one {} {} {}\n", q(slug), q(&path.to_string_lossy()), q(sum)) }
    s + "exit 0\n"
}

fn as_admin(p: &Places, script: &str) -> Result<String, String> {
    let out = if p.test { Command::new("/bin/sh").arg("-c").arg(script).output() } else {
        Command::new("/usr/bin/osascript").args(["-e", "on run argv", "-e", "do shell script (item 1 of argv) with prompt \"SpaceKidLabs wants to install plugin updates.\" with administrator privileges without altering line endings", "-e", "end run"]).arg(script).output()
    }.map_err(|e| e.to_string())?;
    if out.status.success() { return Ok(String::from_utf8_lossy(&out.stdout).into_owned()) }
    let e = String::from_utf8_lossy(&out.stderr);
    Err(if e.contains("-128") { "the password was cancelled.".into() } else { "macOS did not allow it.".into() })
}

fn install_app(p: &Places, t: &Tool, dmg: &Path) -> Result<(), String> {
    if !p.test && Command::new("/usr/bin/pgrep").args(["-xi", t.file]).stdout(Stdio::null()).status().is_ok_and(|s| s.success()) { return Err(format!("Quit {} first", t.name)) }
    // replace the copy that is there; a new one goes into Applications
    let apps = p.root.join("Applications");
    fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let to = scan::scan(p, t).first().map(|c| c.path.clone()).unwrap_or_else(|| apps.join(format!("{}.app", t.file)));
    swap(p, t, dmg, &to, None)
}

/// Puts the app from a disk image at `to`, after checking that it is signed by us. `own` is for this app itself: the version
/// it has to be, and where the copy it replaces is kept.
pub(crate) fn swap(p: &Places, t: &Tool, dmg: &Path, to: &Path, own: Option<(&str, &Path)>) -> Result<(), String> {
    let at = p.support().join("dmg");
    let _ = fs::create_dir_all(&at);
    let sh = |c: &str, a: &[&std::ffi::OsStr]| Command::new(c).args(a).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let o = |s: &'static str| std::ffi::OsStr::new(s);
    // one left open by a run that was cut off is in the way
    let dev = |f: &Path| { use std::os::unix::fs::MetadataExt; fs::metadata(f).map(|m| m.dev()).ok() };
    if dev(&at) != dev(&p.support()) { sh("/usr/bin/hdiutil", &[o("detach"), o("-force"), at.as_os_str()]); }
    if !sh("/usr/bin/hdiutil", &[o("attach"), o("-nobrowse"), o("-readonly"), o("-mountpoint"), at.as_os_str(), dmg.as_os_str()]) { return Err("The download could not be opened".into()) }
    let r = (|| {
        let from = at.join(format!("{}.app", t.file));
        let ours = format!("-R=anchor apple generic and certificate leaf[subject.OU] = \"{TEAM}\"");
        if !sh("/usr/bin/codesign", &[o("--verify"), o("--deep"), o("--strict"), std::ffi::OsStr::new(&ours), from.as_os_str()]) { return Err("The app is not signed by SpaceKidLabs".to_string()) }
        if let Some((want, _)) = own && scan::version(&from).as_deref() != Some(want) { return Err("The download is another version".into()) }
        let (new, old) = (to.with_extension("app.new"), own.map(|o| o.1.to_path_buf()).unwrap_or_else(|| to.with_extension("app.old")));
        let clear = |f: &Path| match fs::remove_dir_all(f) { Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()), _ => Ok(()) };
        clear(&new)?; clear(&old)?;
        if !sh("/usr/bin/ditto", &[from.as_os_str(), new.as_os_str()]) { let _ = clear(&new); return Err("Could not write to Applications".into()) }
        // this app only makes way for one that runs here; it also lets macOS do its first look at the new one now, not after the swap
        if let Some((want, _)) = own && !answers(&new.join("Contents/MacOS/updater"), want) { let _ = clear(&new); return Err("The new version doesn't run on this Mac".into()) }
        if !to.exists() { return fs::rename(&new, to).map_err(|e| e.to_string()) }
        // both change places in one go, so there is always an app; a disk that can't do that gets two steps
        if exchange(&new, to) { let _ = fs::rename(&new, &old); } else {
            fs::rename(to, &old).map_err(|e| e.to_string())?;
            if let Err(e) = fs::rename(&new, to) { let _ = fs::rename(&old, to); return Err(e.to_string()) }
        }
        if own.is_none() { clear(&old)? }
        Ok(())
    })();
    sh("/usr/bin/hdiutil", &[o("detach"), o("-force"), at.as_os_str()]);
    r
}
/// Asks a copy of this app for its version (`main` answers `--version`), and gives it a minute.
fn answers(bin: &Path, want: &str) -> bool {
    let Ok(mut c) = Command::new(bin).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return false };
    for _ in 0..600 {
        match c.try_wait() {
            Ok(Some(s)) => { let mut o = String::new(); let _ = c.stdout.take().map(|mut p| io::Read::read_to_string(&mut p, &mut o)); return s.success() && o.trim() == want }
            Ok(None) => sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    let _ = (c.kill(), c.wait());
    false
}
#[cfg(target_os = "macos")]
fn exchange(a: &Path, b: &Path) -> bool {
    use std::{ffi::{CString, c_char, c_int, c_uint}, os::unix::ffi::OsStrExt};
    unsafe extern "C" { fn renamex_np(a: *const c_char, b: *const c_char, flags: c_uint) -> c_int; }
    let (Ok(a), Ok(b)) = (CString::new(a.as_os_str().as_bytes()), CString::new(b.as_os_str().as_bytes())) else { return false };
    // Safety: two valid C strings; 2 = RENAME_SWAP
    unsafe { renamex_np(a.as_ptr(), b.as_ptr(), 2) == 0 }
}
#[cfg(not(target_os = "macos"))]
fn exchange(_: &Path, _: &Path) -> bool { false }

/// Which running programs have an installed copy of these tools open: (tool, program).
fn in_use(p: &Places, which: &[usize]) -> Vec<(usize, String)> {
    let mut v = vec![];
    for &i in which.iter().filter(|i| !tools()[**i].app) {
        for c in scan::scan(p, &tools()[i]) {
            let Ok(dir) = fs::read_dir(c.path.join("Contents/MacOS")) else { continue };
            for bin in dir.flatten() {
                let Ok(out) = Command::new("/usr/sbin/lsof").arg("-Fc").arg("--").arg(bin.path()).output() else { continue };
                for l in String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_prefix('c')) { v.push((i, if l.starts_with("AUHosting") || l.starts_with("com.apple") { "your DAW".to_string() } else { l.replace("\\x20", " ") })) }
            }
        }
    }
    v
}
