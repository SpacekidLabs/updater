//! Release notes, from GitHub's Markdown to plain lines without the how-to-install part.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub text: String, pub bullet: bool }

fn plain(s: &str) -> String {
    let mut o = s.replace("**", "").replace('`', "");
    // [text](link) → text
    while let Some(m) = o.find("](") {
        let (Some(a), Some(b)) = (o[..m].rfind('['), o[m..].find(')')) else { break };
        o = format!("{}{}{}", &o[..a], &o[a + 1..m], &o[m + b + 1..]);
    }
    o.trim().to_string()
}

pub fn lines(md: &str) -> Vec<Line> {
    let mut v: Vec<Line> = vec![];
    let mut skip = false;
    for raw in md.lines() {
        let l = raw.trim();
        if l.is_empty() { skip = false; if v.last().is_some_and(|l| !l.text.is_empty()) { v.push(Line { text: String::new(), bullet: false }) } continue }
        let p = plain(l.trim_start_matches('#').trim_start_matches("- ").trim_start_matches("* "));
        let low = p.to_lowercase();
        if ["install", "windows", "linux", "vst3, clap", "download", "macos", "requires", "free beta", "mac:"].iter().any(|w| low.starts_with(w)) { skip = true }
        if skip || l.starts_with('#') || l.starts_with("![") || l.starts_with('<') || l == "---" || p.ends_with(':') && p.len() < 24 { continue }
        // a bare heading such as **New**
        if l.starts_with("**") && l.ends_with("**") && l.matches("**").count() == 2 && p.len() < 24 { continue }
        let bullet = l.starts_with("- ") || l.starts_with("* ");
        if !bullet && let Some(last) = v.last_mut() && !last.text.is_empty() { last.text = format!("{} {p}", last.text); continue }
        v.push(Line { text: p, bullet });
    }
    v.retain(|l| !l.text.is_empty());
    v
}

/// One line for the list: the first real change when the notes open with "Fixes for…", otherwise their opening.
pub fn summary(md: &str) -> String {
    let v = lines(md);
    let first = v.iter().find(|l| l.bullet);
    let s = match v.first() { Some(l) if !l.bullet && !l.text.to_lowercase().trim_start_matches("a ").starts_with("fix") => Some(l), l => first.or(l) };
    let s = s.map(|l| l.text.as_str()).unwrap_or("");
    match s.find(". ") { Some(i) if i > 24 => s[..=i].to_string(), _ => s.to_string() }
}
