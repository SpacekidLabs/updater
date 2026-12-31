//! A plugin that has just come out: which one the banner shows, and for how long.
use crate::{Places, catalog::Tool, notes, releases::Release};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

/// How long a plugin is new.
const DAYS: i64 = 14;

/// Days since 1970 of a "2026-12-31".
pub fn day(date: &str) -> Option<i64> {
    let mut n = date.get(..10)?.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    if n.next().is_some() || !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None }
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719468)
}
pub fn today() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86400) }

/// Since when a tool is out: the site says so, or its first release does.
pub fn since<'a>(t: &'a Tool, out: &'a [Release]) -> &'a str { if t.since.is_empty() { out.last().map_or("", |r| &r.date) } else { t.since } }
/// What it is, in a sentence: the site's, or the first line about its first release.
pub fn about(t: &Tool, out: &[Release]) -> String { if t.hook.is_empty() { out.last().and_then(|r| notes::lines(&r.notes).into_iter().next()).map(|l| l.text).unwrap_or_default() } else { t.hook.into() } }

/// The one that came out last, while it is new. Only ever that one: putting it away doesn't bring up the one before it.
pub fn newest(tools: &[Tool], out: &[Vec<Release>], today: i64) -> Option<usize> {
    let (at, i) = tools.iter().zip(out).enumerate().filter(|(_, (_, o))| o.iter().any(|r| r.file.is_some())).filter_map(|(i, (t, o))| Some((day(since(t, o))?, i))).max_by_key(|(d, i)| (*d, std::cmp::Reverse(*i)))?;
    // a day ahead is only another time zone
    (-1..DAYS).contains(&(today - at)).then_some(i)
}

fn kept(p: &Places) -> PathBuf { p.support().join("news-closed") }
/// The plugin whose banner was put away.
pub fn closed(p: &Places) -> String { fs::read_to_string(kept(p)).unwrap_or_default().trim().into() }
pub fn close(p: &Places, slug: &str) { let _ = fs::create_dir_all(p.support()).and_then(|_| fs::write(kept(p), slug)); }

/// Opens its video in the browser. A test only writes down what it would open.
pub fn watch(p: &Places, id: &str) {
    let url = format!("https://www.youtube.com/watch?v={id}");
    if p.test { let _ = fs::write(p.root.join("opened"), url); } else { let _ = std::process::Command::new("/usr/bin/open").arg(url).status(); }
}
