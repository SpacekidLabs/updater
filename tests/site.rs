//! The site's one answer for all tools, played by a small server here. GitHub is out of reach, so whatever is known came from the site.
use std::{fs, io::{Read, Write}, net::TcpListener, sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}}};
use updater::{Places, catalog::{self, Tool, tools}, releases};

fn answer(leave_out: &str, version: &str) -> String {
    let one = |t: &updater::catalog::Tool| { let f = format!("x.{}", if t.app { "dmg" } else { "pkg" }); format!(r#""{}":[{{"tag_name":"v{version}","published_at":"2026-12-24T10:00:00Z","body":"New.","draft":false,"prerelease":false,"assets":[{{"name":"{f}","browser_download_url":"https://github.com/SpacekidLabs/{}/releases/download/v1/{f}","size":5,"digest":"sha256:ab"}}]}}]"#, t.slug, t.repo) };
    format!(r#"{{"tools":{{{}}}}}"#, tools().iter().filter(|t| t.slug != leave_out).map(one).collect::<Vec<_>>().join(","))
}

#[test]
fn site_first_then_github() {
    unsafe { std::env::set_var("https_proxy", "http://127.0.0.1:9") }
    let (say, asked) = (Arc::new(Mutex::new((200, String::new()))), Arc::new(AtomicUsize::new(0)));
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", l.local_addr().unwrap());
    let (s, n) = (say.clone(), asked.clone());
    std::thread::spawn(move || for c in l.incoming() {
        let mut c = c.unwrap(); let mut b = [0; 4096]; let k = c.read(&mut b).unwrap();
        assert!(b[..k].starts_with(b"GET /api/updates HTTP"));
        n.fetch_add(1, Ordering::SeqCst); let (code, body) = s.lock().unwrap().clone();
        let _ = write!(c, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    });
    let dir = std::env::temp_dir().join(format!("updater-site-{}", std::process::id()));
    let place = |k: &str| Places { root: dir.join(k), home: dir.join(k), test: true, site: site.clone() };
    let check = |p: &Places| { releases::ask_site(p, false); tools().iter().map(|t| releases::fetch(p, t, false).map(|v| v[0].version.clone())).collect::<Vec<_>>() };

    let list = |since: &'static str| catalog::set(tools().iter().map(|t| Tool { since, slug: t.slug, name: t.name, repo: t.repo, file: t.file, app: t.app, glow: t.glow, hook: t.hook, video: t.video, shot: t.shot }).collect());
    list("2026-12-24");

    // everything from one question, and no second question while that is fresh
    *say.lock().unwrap() = (200, answer("", "2.0.0"));
    let p = place("all");
    assert!(check(&p).iter().all(|r| r.as_deref() == Ok("2.0.0")));
    assert_eq!(releases::cached(&p, &tools()[0])[0].file.as_ref().unwrap().sha256.as_deref(), Some("ab"));
    check(&p); assert_eq!(asked.load(Ordering::SeqCst), 1);
    // what an app from before the banner kept is asked for again, even when it is fresh
    list(""); check(&p); assert_eq!(asked.load(Ordering::SeqCst), 2);
    list("2026-12-24"); check(&p); assert_eq!(asked.load(Ordering::SeqCst), 2);

    // a tool the site leaves out is the only one GitHub is asked for
    *say.lock().unwrap() = (200, answer("coil", "2.0.0"));
    for (t, r) in tools().iter().zip(check(&place("part"))) { assert_eq!(r.is_err(), t.slug == "coil", "{}", t.slug) }

    // site down, not there yet, or talking nonsense: GitHub is asked for all, and nothing is kept
    for (k, bad) in [("down", (502, "{}".into())), ("missing", (404, String::new())), ("nonsense", (200, "<html>".into())), ("empty", (200, r#"{"tools":{"coil":[]}}"#.into()))] {
        *say.lock().unwrap() = bad; let p = place(k);
        assert!(check(&p).iter().all(|r| r.is_err()), "{k}"); assert!(releases::cached(&p, &tools()[0]).is_empty());
    }

    // an old answer stays readable when both are out of reach
    let old = p.support().join(format!("releases/{}.json", tools()[0].repo));
    fs::File::options().append(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200)).unwrap();
    assert!(check(&p)[0].is_err()); assert_eq!(releases::cached(&p, &tools()[0])[0].version, "2.0.0");
    fs::remove_dir_all(&dir).unwrap();
}
