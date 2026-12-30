//! macOS writes a report when a program crashes. This finds the newest one where the crash was in one of our plugins, and
//! takes from it only what `facts` shows: no paths, no project, no names of files or people.
use crate::{Places, catalog::tools, messages::{day_of, now}};
use serde_json::Value;
use std::{fs, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub struct Crash {
    pub slug: &'static str,
    /// "Ableton Live", or the tool itself when it is a program of its own.
    pub program: String,
    /// When, in seconds.
    pub at: u64,
    /// "14:32"
    pub clock: String,
    /// What is sent: a label and its words.
    pub facts: Vec<(&'static str, String)>,
}
/// Older ones aren't asked about.
const DAYS: u64 = 7;
/// How many places in the plugin's own code are sent. When a Rust plugin stops itself, the first eight or so are Rust's own
/// panic code; the line that caused it comes after them.
const PLACES: usize = 32;

/// The newest crash after `seen`.
pub fn newest(p: &Places, seen: u64) -> Option<Crash> {
    let from = (now() / 1000).saturating_sub(DAYS * 86400).max(seen);
    let mut files = vec![];
    for base in [&p.home, &p.root] { for sub in ["", "Retired"] {
        for f in fs::read_dir(base.join("Library/Logs/DiagnosticReports").join(sub)).into_iter().flatten().flatten() {
            let path = f.path();
            let Ok(m) = f.metadata() else { continue };
            let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            if path.extension().is_some_and(|e| e == "ips") && at >= from && m.len() < 20_000_000 { files.push((at, path)) }
        }
    } }
    files.sort_by(|a, b| b.cmp(a));
    files.iter().take(200).filter_map(|(_, f)| read(f)).filter(|c| c.at > from).max_by_key(|c| c.at)
}
fn read(f: &Path) -> Option<Crash> { parse(&String::from_utf8_lossy(&fs::read(f).ok()?)) }

/// The outermost .app in a path: a plugin host inside a DAW belongs to the DAW.
fn app_of(path: &str) -> Option<&str> { path.split('/').find_map(|s| s.strip_suffix(".app")) }
/// "Ableton Live 12 Suite" and "12.2.1 (2025…)" make "Ableton Live 12.2.1".
pub fn called(name: &str, version: &str) -> String {
    let v = version.split_whitespace().next().unwrap_or("");
    let short = name.find(|c: char| c.is_ascii_digit()).filter(|n| *n > 2).map_or(name, |n| &name[..n]).trim();
    if v.is_empty() { name.trim().to_string() } else { format!("{short} {v}") }
}

pub fn parse(text: &str) -> Option<Crash> {
    let (_, body) = text.split_once('\n')?;
    let d: Value = serde_json::from_str(body).ok()?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let images = d.get("usedImages")?.as_array()?;
    let th = d.get("threads")?.as_array()?.get(d.get("faultingThread")?.as_u64()? as usize)?;
    let frames: Vec<(&Value, u64)> = th.get("frames")?.as_array()?.iter().filter_map(|f| Some((images.get(f.get("imageIndex")?.as_u64()? as usize)?, f.get("imageOffset")?.as_u64()?))).collect();
    // macOS's own code is on top when a plugin stops itself; the first other thing is where it went wrong
    let ours = |i: &Value| { let path = s(i, "path"); tools().iter().find_map(|t| {
        let ends: &[&str] = if t.app { &["app"] } else { &["vst3", "clap", "component"] };
        ends.iter().find(|e| path.contains(&format!("/{}.{e}/", t.file))).map(|e| (t, *e))
    }) };
    let system = |i: &Value| { let p = s(i, "path"); p.is_empty() || p.starts_with("/usr/lib/") || p.starts_with("/System/") };
    let first = frames.iter().find(|(i, _)| !system(i))?.0;
    let (t, kind) = ours(first)?;
    let (path, version) = (s(&d, "procPath"), d.get("bundleInfo").map(|b| s(b, "CFBundleShortVersionString")).unwrap_or_default());
    // Logic and GarageBand keep plugins in a helper of macOS; anything else without a window of its own (a test, a scan) isn't a program someone was using
    let program = if t.app { t.name.to_string() } else if let Some(a) = app_of(&path) { called(a, &version) } else if path.contains("AUHostingService") { Some(s(&d, "responsibleProc")).filter(|r| !r.is_empty())? } else { return None };
    let (time, began) = (moment(&s(&d, "captureTime"))?, moment(&s(&d, "procLaunch")));
    let place = |k: &str| s(th, k).to_lowercase();
    let whole = format!("{} {}", place("name"), place("queue"));
    let part = if whole.contains("audio") || whole.contains("iothread") { format!("The audio part of {}", t.name) } else if whole.contains("main-thread") { format!("{}, on the main thread", t.name) } else { t.name.to_string() };
    let at: Vec<String> = frames.iter().filter(|(i, _)| s(i, "uuid") == s(first, "uuid")).take(PLACES).map(|(_, o)| format!("{o:x}")).collect();
    let signal = d.get("exception").map(|e| s(e, "signal")).filter(|x| !x.is_empty()).unwrap_or("Crash".into());
    let mac = d.get("osVersion").map(|o| s(o, "train")).unwrap_or_default();
    let clock = time.1.clone();
    let mut when = format!("{}, {clock}", day_of(time.0 * 1000));
    if let Some((b, _)) = began && b <= time.0 { let m = (time.0 - b) / 60; when += &match m { 0 => ", right after it opened".into(), 1 => ", a minute after it opened".to_string(), 2..=119 => format!(", {m} minutes after it opened"), _ => format!(", {} hours after it opened", m / 60) } }
    let format = match kind { "vst3" => ", VST3", "clap" => ", CLAP", "component" => ", AU", _ => "" };
    let translated = d.get("translated").and_then(Value::as_bool) == Some(true);
    let mut facts = vec![("Plugin", format!("{} {}{format}", t.name, s(first, "CFBundleShortVersionString")))];
    if t.app { facts[0].0 = "Program" } else { facts.push(("Program", program.clone())) }
    facts.extend([("Mac", format!("{}, {mac}{}", s(&d, "modelCode"), if translated { ", Rosetta" } else { "" })), ("When", when), ("Where", part),
        ("Code", format!("{signal} at {}, build {}", at.join(" "), s(first, "uuid").chars().take(8).collect::<String>()))]);
    let facts = facts.into_iter().map(|(k, v)| (k, v.replace("  ", " ").trim_matches([' ', ',']).to_string())).collect();
    Some(Crash { slug: t.slug, program: program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ').to_string(), at: time.0, clock, facts })
}

/// "2026-12-21 19:21:23.8163 +0200": in seconds, and its own clock.
fn moment(t: &str) -> Option<(u64, String)> {
    let mut w = t.split_whitespace();
    let (d, c, z) = (w.next()?, w.next()?, w.next()?);
    let n = |s: &str| s.parse::<i64>().ok();
    let mut d = d.split('-').map(n);
    let days = crate::messages::days(d.next()??, d.next()??, d.next()??);
    let mut h = c.split([':', '.']).map(n);
    let (hh, mm, ss) = (h.next()??, h.next()??, h.next()??);
    let z = n(z)?;
    let off = (z / 100) * 3600 + (z % 100) * 60;
    Some(((days * 86400 + hh * 3600 + mm * 60 + ss - off).try_into().ok()?, format!("{hh:02}:{mm:02}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report(proc_path: &str, frames: &str, thread: &str) -> String {
        format!(r#"{{"app_name":"x"}}
{{"procPath":"{proc_path}","responsibleProc":"Logic Pro","bundleInfo":{{"CFBundleShortVersionString":"12.2 (2025-01-01_abc)"}},"modelCode":"Mac14,2","osVersion":{{"train":"macOS 26.1"}},
"captureTime":"2026-12-26 14:32:10.1234 +0200","procLaunch":"2026-12-26 13:51:00.0000 +0200","exception":{{"signal":"SIGSEGV"}},"faultingThread":1,
"threads":[{{"frames":[]}},{{{thread},"frames":[{frames}]}}],
"usedImages":[{{"path":"/usr/lib/system/libsystem_kernel.dylib","uuid":"k"}},{{"path":"/Applications/Ableton Live 12 Suite.app/Contents/MacOS/Live","uuid":"l"}},
{{"path":"/Users/USER/Library/Audio/Plug-Ins/VST3/COIL.vst3/Contents/MacOS/COIL","uuid":"8956b5d4-1906","CFBundleShortVersionString":"0.1.2"}},{{"path":"/Library/Audio/Plug-Ins/VST3/Other.vst3/Contents/MacOS/Other","uuid":"o"}}]}}"#)
    }
    const LIVE: &str = "/Applications/Ableton Live 12 Suite.app/Contents/MacOS/Live";
    const AT: &str = r#"{"imageIndex":0,"imageOffset":1},{"imageIndex":2,"imageOffset":592096},{"imageIndex":2,"imageOffset":255},{"imageIndex":1,"imageOffset":3}"#;
    #[test]
    fn reads_only_what_it_shows() {
        let c = parse(&report(LIVE, AT, r#""name":"AudioCalc-1""#)).unwrap();
        assert_eq!((c.slug, c.program.as_str(), c.clock.as_str()), ("coil", "Ableton Live", "14:32"));
        assert_eq!(c.at, 1798288330);
        let f = c.facts.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>();
        assert_eq!(f, ["Plugin: COIL 0.1.2, VST3", "Program: Ableton Live 12.2", "Mac: Mac14,2, macOS 26.1", "When: 26 Dec, 14:32, 41 minutes after it opened", "Where: The audio part of COIL", "Code: SIGSEGV at 908e0 ff, build 8956b5d4"]);
        assert!(!f.join(" ").contains(['/', '\\']));
    }
    /// A Rust plugin that stopped itself: macOS, then eleven places of Rust's own panic code, then the line that caused it.
    #[test]
    fn a_panic_shows_its_cause() {
        let ours = |o: u64| format!(r#"{{"imageIndex":2,"imageOffset":{o}}}"#);
        let mut at = vec![r#"{"imageIndex":0,"imageOffset":1}"#.to_string()];
        at.extend((1..=11).map(|n| ours(0xa00000 + n)));
        at.push(ours(0x7cafe));
        // called by the DAW, over and over
        for n in 0..100 { at.extend([r#"{"imageIndex":1,"imageOffset":3735928559}"#.to_string(), ours(0xb000000 + n)]) }
        let c = parse(&report(LIVE, &at.join(","), r#""queue":"com.apple.main-thread""#)).unwrap();
        let code = &c.facts.last().unwrap().1;
        let sent: Vec<&str> = code.strip_prefix("SIGSEGV at ").unwrap().split(", build ").next().unwrap().split(' ').collect();
        assert_eq!((sent.len(), sent[0], sent[11], sent[31]), (PLACES, "a00001", "7cafe", "b000013"));
        // nothing of the DAW or of macOS, and the build is still there
        assert!(!code.contains("deadbeef") && !sent.contains(&"1") && code.ends_with(", build 8956b5d4"));
        // the site keeps 1500 characters of what goes with a message (LIMITS.facts in worker/app-messages.ts)
        assert!(c.facts.iter().map(|(k, v)| k.len() + v.len() + 3).sum::<usize>() < 1000);
    }
    #[test]
    fn somebody_elses_crash_is_none_of_ours() {
        // another plugin first, the DAW first, a test tool, and nonsense
        assert!(parse(&report(LIVE, r#"{"imageIndex":3,"imageOffset":1},{"imageIndex":2,"imageOffset":2}"#, r#""name":"a""#)).is_none());
        assert!(parse(&report(LIVE, r#"{"imageIndex":1,"imageOffset":1},{"imageIndex":2,"imageOffset":2}"#, r#""name":"a""#)).is_none());
        assert!(parse(&report("/private/tmp/*/nil3", AT, r#""name":"a""#)).is_none());
        assert!(parse("{}\n{").is_none() && parse("").is_none() && parse("a\n{}").is_none());
    }
    #[test]
    fn logic_keeps_plugins_in_a_helper() {
        let c = parse(&report("/System/Library/Frameworks/AudioToolbox.framework/XPCServices/AUHostingServiceXPC_arrow.xpc/Contents/MacOS/AUHostingServiceXPC_arrow", AT, r#""queue":"com.apple.main-thread""#)).unwrap();
        assert_eq!(c.program, "Logic Pro");
        assert_eq!(c.facts[4].1, "COIL, on the main thread");
    }
}
