//! The app's own update: the new version is checked like any other, swapped in for the running one, and opened. The old
//! copy stays beside it until the new one has started, and comes back when it doesn't.
use crate::{Places, catalog::ME, cmp, install, releases::Release};
use std::{fs, os::unix::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}, sync::atomic::AtomicBool};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The .app this runs from. None for a bare binary, and in tests for anything outside the test folder.
pub fn bundle(p: &Places) -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?.canonicalize().ok()?.ancestors().nth(3)?.to_path_buf();
    let ours = app.extension().is_some_and(|e| e == "app") && (!p.test || p.root.canonicalize().is_ok_and(|r| app.starts_with(r)));
    ours.then_some(app)
}
/// The release to offer: newer than this one, and with a checksum to hold the download against.
pub fn newer(v: &[Release]) -> Option<&Release> { v.iter().find(|r| r.file.as_ref().is_some_and(|f| f.sha256.is_some())).filter(|r| cmp(VERSION, &r.version).is_lt()) }

fn old(app: &Path) -> PathBuf { app.with_extension("app.old") }
fn mark(p: &Places) -> PathBuf { p.support().join("version") }
fn failed(p: &Places) -> PathBuf { p.support().join("did-not-start") }

/// Downloads, checks and swaps. The running copy goes on running until `reopen`.
pub fn update(p: &Places, r: &Release, stop: &AtomicBool, said: impl Fn(Option<u64>)) -> Result<(), String> {
    let app = bundle(p).ok_or("This copy can't update itself")?;
    // opened straight from the disk image or from Downloads, macOS runs the app from a place nobody can write to
    let probe = app.with_extension("app.try");
    let _ = fs::remove_dir(&probe);
    if fs::create_dir(&probe).and_then(|_| fs::remove_dir(&probe)).is_err() { return Err("Move SpaceKidLabs to your Applications folder first".into()) }
    let file = r.file.as_ref().filter(|f| f.sha256.is_some()).ok_or("This version has no download")?;
    let dir = p.support().join("downloads");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    install::tidy(&dir);
    said(Some(0));
    let dmg = install::download(&dir, file, stop, |n| said(Some(n)))?;
    install::check(&dmg, &ME, file)?;
    said(None);
    let done = install::swap(p, &ME, &dmg, &app, Some((&r.version, &old(&app))));
    let _ = fs::remove_file(&dmg);
    done
}

/// Waits for this copy to quit and opens the new one. When that one goes away without having said that it started, or doesn't
/// show up for a minute, the old copy goes back in its place. Quit right after this.
pub fn reopen(p: &Places, version: &str) -> Result<(), String> {
    const SCRIPT: &str = r#"pid=$1 app=$2 old=$3 mark=$4 want=$5 failed=$6; shift 6
i=0; while kill -0 "$pid" 2>/dev/null && [ $i -lt 200 ]; do sleep 0.1; i=$((i+1)); done
back() {
  [ -d "$old" ] || exit 1
  rm -rf "$app.bad"; mv "$app" "$app.bad" && mv "$old" "$app" && rm -rf "$app.bad"
  printf %s "$want" > "$failed"; open "$@" "$app"; exit 1
}
open "$@" "$app" || back "$@"
seen=; i=0; while [ $i -lt 300 ]; do
  [ "$(cat "$mark" 2>/dev/null)" = "$want" ] && exit 0
  if ps -axww -o comm= | grep -qF "$app/Contents/MacOS/"; then seen=1
  elif [ "$seen" ] || [ $i -gt 250 ]; then
    # it may have said so in the last moment before it was quit
    [ "$(cat "$mark" 2>/dev/null)" = "$want" ] && exit 0
    back "$@"
  fi
  sleep 0.2; i=$((i+1))
done"#;
    let app = bundle(p).ok_or("This copy can't update itself")?;
    let mut c = Command::new("/bin/sh");
    c.args(["-c", SCRIPT, "reopen"]).arg(std::process::id().to_string()).arg(&app).arg(old(&app)).arg(mark(p)).arg(version).arg(failed(p));
    if p.test { for k in ["SKL_ROOT", "UPDATER_SITE"] { if let Ok(v) = std::env::var(k) { c.arg("--env").arg(format!("{k}={v}")); } } }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Ends this copy at once, from any thread; everything is on disk by now.
pub fn quit() -> ! {
    unsafe extern "C" { fn _exit(code: i32) -> !; }
    // Safety: takes no pointers and does not come back
    unsafe { _exit(0) }
}

/// Called once the window is really there: says so to `reopen`, clears the old copy, and gives back what to tell the user.
pub fn started(p: &Places) -> Option<String> {
    let app = bundle(p)?;
    let before = fs::read_to_string(mark(p)).ok();
    let _ = fs::create_dir_all(p.support()).and_then(|_| fs::write(mark(p), VERSION));
    let _ = fs::remove_dir_all(old(&app));
    if let Ok(v) = fs::read_to_string(failed(p)) { let _ = fs::remove_file(failed(p)); return Some(format!("SpaceKidLabs {v} didn't start, so {VERSION} is back.")) }
    before.filter(|b| cmp(b, VERSION).is_lt()).map(|_| format!("SpaceKidLabs is now {VERSION}."))
}
