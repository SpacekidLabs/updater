//! Messages to SpaceKidLabs and the answers. They are kept on this Mac, and on the site under a random key that is made with
//! the first message. The key only ever goes to the site, and not on a command line, where other programs could read it.
use crate::{Places, crash::called, pictures::{self, Pic}, releases::curl, scan};
use serde::{Deserialize, Serialize};
use std::{fs, io::{Read, Write}, path::PathBuf, process::Stdio, sync::OnceLock};

/// The site takes no more.
pub const LONGEST: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    /// From SpaceKidLabs.
    #[serde(rename = "mine", default)] pub lab: bool,
    pub text: String,
    #[serde(default)] pub facts: String,
    /// The version that solves it.
    #[serde(default)] pub fix: String,
    pub created: u64,
    /// SpaceKidLabs had it on the screen.
    #[serde(default)] pub seen: bool,
    /// Not on the site yet: "problem", "request", "crash" or "answer".
    #[serde(default, skip_serializing_if = "Option::is_none")] pub unsent: Option<String>,
    #[serde(default)] pub pictures: Vec<Pic>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Thread { pub id: String, pub tool: String, pub lines: Vec<Line>, /// The newest answer that was looked at.
    #[serde(default)] pub looked: u64, /// Only for the owner: nobody has answered yet.
    #[serde(default)] pub waiting: bool }
impl Thread {
    pub fn title(&self) -> &str { self.lines.iter().find(|l| !l.lab).map_or("", |l| l.text.lines().next().unwrap_or("")) }
    pub fn new_answer(&self) -> bool { self.lines.iter().any(|l| l.lab && l.created > self.looked) }
    pub fn last(&self) -> u64 { self.lines.iter().map(|l| l.created).max().unwrap_or(0) }
    /// The version that solves it, from the newest answer that names one.
    pub fn fix(&self) -> Option<&str> { self.lines.iter().rev().find(|l| l.lab && !l.fix.is_empty()).map(|l| l.fix.as_str()) }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub key: String,
    #[serde(default)] pub threads: Vec<Thread>,
    /// The program the last message was about.
    #[serde(default)] pub program: String,
    /// Crashes up to here were sent or waved away (seconds).
    #[serde(default)] pub crashes: u64,
    /// The owner's own copy of the app: these are everybody's conversations, and the key is the one made on /dev.
    #[serde(skip)] pub owner: bool,
    /// The owner was told about messages up to here.
    #[serde(default)] pub told: u64,
}
/// What the owner's key looks like. Pasted into any field of the Messages page, it turns this copy into the owner's.
pub fn owner_key(s: &str) -> Option<&str> { let s = s.trim(); (s.starts_with("skli_") && (25..=100).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then_some(s) }

fn file(p: &Places, owner: bool) -> PathBuf { p.support().join(if owner { "inbox.json" } else { "messages.json" }) }
impl Post {
    pub fn load(p: &Places) -> Post { fs::read(file(p, false)).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default() }
    /// Everybody's messages, when this copy is the owner's.
    pub fn inbox(p: &Places) -> Option<Post> { let mut i: Post = serde_json::from_slice(&fs::read(file(p, true)).ok()?).ok()?; i.owner = true; Some(i) }
    pub fn forget(&self, p: &Places) { let _ = fs::remove_file(file(p, self.owner)); }
    /// Written beside the old one first: a full disk must not cost the messages.
    pub fn save(&self, p: &Places) -> bool {
        use std::os::unix::fs::OpenOptionsExt;
        let new = file(p, self.owner).with_extension("new");
        fs::create_dir_all(p.support()).is_ok() && serde_json::to_vec(self).is_ok_and(|j| fs::File::options().write(true).create(true).truncate(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(&j)).is_ok()) && fs::rename(&new, file(p, self.owner)).is_ok()
    }
    /// Adds a line that still has to be sent, to a conversation or as a new one. Gives back the conversation.
    pub fn write(&mut self, thread: Option<&str>, tool: &str, kind: &str, text: &str, facts: String, pictures: Vec<Pic>) -> String {
        if self.key.is_empty() { self.key = random(16) }
        let text = if text.trim().is_empty() && !pictures.is_empty() { PICTURE } else { text.trim() };
        let line = Line { id: random(8), lab: self.owner, text: text.chars().take(LONGEST).collect(), facts, pictures, created: now(), unsent: Some(kind.into()), ..Default::default() };
        match thread.and_then(|id| self.threads.iter_mut().find(|t| t.id == id)) {
            Some(t) => { t.lines.push(line); t.id.clone() }
            None => { let id = random(8); self.threads.push(Thread { id: id.clone(), tool: tool.into(), lines: vec![line], ..Default::default() }); id }
        }
    }
    pub fn unsent(&self) -> Vec<(String, String, Line)> { let mut v: Vec<_> = self.threads.iter().flat_map(|t| t.lines.iter().filter(|l| l.unsent.is_some()).map(|l| (t.id.clone(), t.tool.clone(), l.clone()))).collect(); v.sort_by_key(|l| l.2.created); v }
    /// What the site knows wins; what only this Mac has stays.
    pub fn merge(&mut self, site: Vec<Thread>) {
        for s in site {
            let Some(t) = self.threads.iter_mut().find(|t| t.id == s.id) else { if !s.lines.is_empty() { self.threads.push(s) } continue };
            for l in s.lines { match t.lines.iter_mut().find(|m| m.id == l.id) { Some(m) => *m = l, None => t.lines.push(l) } }
            t.lines.sort_by_key(|l| l.created);
        }
    }
    /// The owner's list is the site's: what was deleted there goes here too. Only answers that weren't sent stay.
    pub fn replace(&mut self, site: Vec<Thread>) {
        let old = std::mem::replace(&mut self.threads, site);
        for o in old {
            let mut left: Vec<Line> = o.lines.into_iter().filter(|l| l.unsent.is_some()).collect();
            if let Some(t) = self.threads.iter_mut().find(|t| t.id == o.id) { left.retain(|l| !t.lines.iter().any(|m| m.id == l.id)); t.lines.append(&mut left) }
        }
    }
    /// What the owner hasn't been told about yet, oldest first.
    pub fn news(&mut self) -> Vec<(String, String, String)> {
        let mut v: Vec<(u64, String, String, String)> = self.threads.iter().flat_map(|t| t.lines.iter().filter(|l| !l.lab && !l.seen && l.created > self.told).map(|l| (l.created, t.id.clone(), t.tool.clone(), l.text.clone()))).collect();
        v.sort();
        self.told = self.threads.iter().flat_map(|t| &t.lines).filter(|l| !l.lab).map(|l| l.created).max().unwrap_or(0).max(self.told);
        v.into_iter().map(|(_, a, b, c)| (a, b, c)).collect()
    }
    /// Newest first.
    pub fn sorted(&self) -> Vec<&Thread> { let mut v: Vec<&Thread> = self.threads.iter().collect(); v.sort_by_key(|t| std::cmp::Reverse(t.last())); v }
}

/// The words of a message that is only pictures.
pub const PICTURE: &str = "A picture";

/// Sends what waits, one after the other, and asks for the answers. The conversations as the site has them, and what went
/// wrong if something did.
pub fn talk(p: &Places, key: &str, unsent: &[(String, String, Line)]) -> (Option<Vec<Thread>>, Option<String>) {
    let mut got = None;
    for l in unsent.iter().map(Some).chain(unsent.is_empty().then_some(None)) {
        // pictures first: with its words the message is complete
        if let Some(e) = l.and_then(|(_, _, l)| l.pictures.iter().find_map(|x| pictures::send(p, key, x, &l.id).err())) { return (got, Some(e)) }
        let send = l.map(|(thread, tool, l)| serde_json::json!({ "id": l.id, "thread": thread, "tool": tool, "kind": l.unsent, "message": l.text, "facts": l.facts }));
        match ask(p, "app-messages", None, &serde_json::json!({ "key": key, "send": send })) { Ok(t) => got = Some(t), Err(e) => return (got, Some(e)) }
    }
    (got, None)
}
/// The owner's side: sends answers, then what else there is to say ({"seen": …}, {"done": …}), and gets everybody's messages.
pub fn inbox(p: &Places, key: &str, unsent: &[(String, String, Line)], say: &[serde_json::Value]) -> Result<Vec<Thread>, String> {
    let mut got = None;
    for (thread, _, l) in unsent {
        for x in &l.pictures { pictures::send(p, key, x, &l.id)? }
        got = Some(ask(p, "app-inbox", Some(key), &serde_json::json!({ "answer": { "id": l.id, "thread": thread, "text": l.text, "fix": l.fix } }))?);
    }
    for s in say { got = Some(ask(p, "app-inbox", Some(key), s)?) }
    match got { Some(g) => Ok(g), None => ask(p, "app-inbox", Some(key), &serde_json::json!({})) }
}
/// Keys and words go in through curl's input: the command line of a program can be read by others.
fn ask(p: &Places, to: &str, key: Option<&str>, body: &serde_json::Value) -> Result<Vec<Thread>, String> {
    #[derive(Deserialize)]
    struct All { threads: Vec<Thread> }
    let none = || "No connection".to_string();
    let mut c = curl(p).args(["-m", "20", "--max-filesize", "5000000", "-w", "\n%{http_code}", "-H", "Content-Type: application/json", "-K", "-"]).arg(format!("{}/api/{to}", p.site))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| none())?;
    if let Some(mut i) = c.stdin.take() { let _ = i.write_all(format!("{}data-binary = \"{}\"\n", key.map(|k| format!("header = \"Authorization: Bearer {k}\"\n")).unwrap_or_default(), body.to_string().replace('\\', "\\\\").replace('"', "\\\"")).as_bytes()); }
    let out = c.wait_with_output().map_err(|_| none())?;
    if !out.status.success() { return Err(none()) }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').ok_or_else(none)?;
    match code.trim() {
        "200" => serde_json::from_str::<All>(body).map(|a| a.threads).map_err(|_| "The site's answer could not be read".into()),
        "401" => Err(NO_KEY.into()),
        "429" => Err("Too many messages today".into()),
        c => Err(format!("The site answered {c}")),
    }
}

/// The owner's key was turned off or replaced on /dev.
pub const NO_KEY: &str = "The key doesn't work";

pub(crate) fn random(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    if fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() { let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos()); for (k, x) in b.iter_mut().enumerate() { *x = (t >> ((k * 5) % 64)) as u8 ^ k as u8 } }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---- time ----
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
/// Days since 1970 of a date, and back.
pub fn days(y: i64, m: i64, d: i64) -> i64 { let y = if m <= 2 { y - 1 } else { y }; let (e, m) = (y.div_euclid(400), (m + 9) % 12); let yoe = y - e * 400; e * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1 - 719468 }
fn date(n: i64) -> (i64, i64) { let n = n + 719468; let doe = n - n.div_euclid(146097) * 146097; let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let m = (5 * doy + 2) / 153; (if m < 10 { m + 3 } else { m - 9 }, doy - (153 * m + 2) / 5 + 1) }
/// This Mac's distance from UTC, in seconds.
fn zone() -> i64 {
    static Z: OnceLock<i64> = OnceLock::new();
    *Z.get_or_init(|| std::process::Command::new("/bin/date").arg("+%z").output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<i64>().ok()).map_or(0, |z| (z / 100) * 3600 + (z % 100) * 60))
}
fn local(ms: u64) -> i64 { (ms as i64 / 1000 + zone()).div_euclid(86400) }
/// "26 Dec"
pub fn day_of(ms: u64) -> String { let (m, d) = date(local(ms)); format!("{d} {}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1).clamp(0, 11) as usize]) }
/// "today", or its day.
pub fn when(ms: u64) -> String { if local(ms) == local(now()) { "today".into() } else { day_of(ms) } }

// ---- what goes with a message ----
pub fn macos() -> String {
    std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|v| !v.is_empty()).map_or("macOS".into(), |v| format!("macOS {v}"))
}
/// The music programs in the Applications folder, and which of them is open.
pub fn programs(p: &Places) -> Vec<(String, bool)> {
    const KNOWN: [&str; 17] = ["Ableton Live", "Logic Pro", "GarageBand", "MainStage", "Bitwig Studio", "REAPER", "Cubase", "Nuendo", "Studio One", "FL Studio", "Pro Tools", "Reason", "Renoise", "Digital Performer", "LUNA", "Ardour", "Waveform"];
    let open = if p.test { String::new() } else { std::process::Command::new("/bin/ps").args(["-axo", "comm="]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default() };
    let mut v: Vec<(String, bool)> = fs::read_dir(p.root.join("Applications")).into_iter().flatten().flatten().filter_map(|f| {
        let name = f.file_name().to_string_lossy().strip_suffix(".app")?.to_string();
        KNOWN.iter().any(|k| name == *k || name.strip_prefix(k).is_some_and(|r| r.starts_with(' '))).then(|| (called(&name, &scan::version(&f.path()).unwrap_or_default()), open.contains(&format!("/{name}.app/"))))
    }).collect();
    v.sort();
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2026, 12, 26) * 86400, 1798243200);
        for n in [0, 59, 60, 11016, 20813, 20878] { let (m, d) = date(n); assert!((1970..2040).any(|y| days(y, m, d) == n), "{n}") }
        assert_eq!((date(days(2028, 2, 29)), date(days(2026, 12, 31))), ((2, 29), (12, 31)));
    }
    #[test]
    fn nothing_written_is_lost() {
        let mut p = Post::default();
        let id = p.write(None, "coil", "problem", "  It stops  ", "COIL 0.1.2".into(), vec![]);
        assert!(p.key.len() == 32 && id.len() == 16 && p.unsent().len() == 1 && p.threads[0].title() == "It stops");
        let l = p.threads[0].lines[0].clone();
        // the site has it, and an answer
        p.merge(vec![Thread { id: id.clone(), tool: "coil".into(), lines: vec![Line { unsent: None, seen: true, ..l }, Line { id: "a".into(), lab: true, text: "Fixed".into(), fix: "0.1.3".into(), created: now() + 5, ..Default::default() }], ..Default::default() }]);
        assert!(p.unsent().is_empty() && p.threads.len() == 1 && p.threads[0].new_answer() && p.threads[0].fix() == Some("0.1.3"));
        // an answer that can't be sent yet stays, also when the site has forgotten the rest
        p.write(Some(&id), "coil", "answer", "", String::new(), vec![Pic::default()]);
        p.merge(vec![]);
        assert_eq!((p.threads[0].lines.len(), p.unsent()[0].2.text.as_str()), (3, PICTURE));
    }
    #[test]
    fn the_owners_list() {
        let line = |id: &str, lab, created| Line { id: id.into(), lab, created, text: id.into(), ..Default::default() };
        let t = |id: &str, lines| Thread { id: id.into(), tool: "coil".into(), lines, ..Default::default() };
        let mut p = Post { owner: true, key: "k".into(), ..Default::default() };
        p.replace(vec![t("1", vec![line("a", false, 10)]), t("2", vec![line("b", false, 20)])]);
        assert_eq!(p.news().iter().map(|n| n.2.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(p.news().is_empty());
        p.write(Some("1"), "coil", "answer", "Yes", String::new(), vec![]);
        p.write(Some("2"), "coil", "answer", "No", String::new(), vec![]);
        assert!(p.threads[0].lines[1].lab);
        // 2 was deleted on the site; the answer to 1 isn't there yet
        p.replace(vec![t("1", vec![line("a", false, 10), line("c", false, 30)])]);
        assert_eq!((p.threads.len(), p.unsent().len(), p.news().len()), (1, 1, 1));
        let sent = Line { unsent: None, ..p.unsent()[0].2.clone() };
        p.replace(vec![t("1", vec![line("a", false, 10), sent])]);
        assert_eq!((p.unsent().len(), p.threads[0].lines.len()), (0, 2));
        assert!(owner_key(" skli_0123456789abcdef0123 \n").is_some() && owner_key("skli_ is what it says in my log file").is_none() && owner_key("skli_\"0123456789abcdef0123").is_none());
    }
    #[test]
    fn the_sites_words() {
        let t: Thread = serde_json::from_str(r#"{"id":"1","tool":"coil","lines":[{"id":"2","created":5,"text":"a","facts":"","mine":true,"fix":"0.1.3","seen":true}]}"#).unwrap();
        assert!(t.lines[0].lab && t.lines[0].unsent.is_none() && t.looked == 0);
    }
}
