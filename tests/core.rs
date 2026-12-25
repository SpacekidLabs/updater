use updater::{catalog::tools, cmp, notes, releases, scan};
use std::cmp::Ordering::*;
#[test] fn versions() { assert_eq!(cmp("0.10.0", "0.9.9"), Greater); assert_eq!(cmp("v1.2", "1.2.0"), Equal); assert_eq!(cmp("0.2.0-beta", "0.2.0"), Equal) }
#[test] fn oldest_copy_counts() { let c = |v: &str| scan::Copy { path: "x".into(), version: v.into() }; assert_eq!(scan::have(&[c("0.5.0"), c("0.3.0"), c("0.10.0")]), Some("0.3.0")); assert_eq!(scan::have(&[]), None) }
#[test] fn notes_drop_install_part() {
    let md = "Fixes for the MÖBIUS effect.\r\n\r\n- MÖBIUS no longer `clicks`.\r\n- **MOD page.** See [this](http://x).\r\n\r\n**Install (macOS 11 or later):** download it\r\nand open it.\r\n\r\n**Windows:** beta.\r\n";
    let v = notes::lines(md); assert_eq!(v.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Fixes for the MÖBIUS effect.", "MÖBIUS no longer clicks.", "MOD page. See this."]);
    assert_eq!(notes::summary(md), "MÖBIUS no longer clicks.");
}
#[test] fn foreign_links_are_refused() {
    let j = br#"[{"tag_name":"v9.0.0","published_at":"2026-12-01T00:00:00Z","body":"","draft":false,"prerelease":false,"assets":[{"name":"X.pkg","browser_download_url":"https://evil.example/X.pkg","size":1,"digest":null}]},{"tag_name":"windows-test","published_at":null,"body":null,"draft":false,"prerelease":true,"assets":[]}]"#;
    let v = releases::parse(j, &tools()[0]).unwrap(); assert_eq!(v.len(), 1); assert!(v[0].file.is_none())
}
/// Needs real installers: UPDATER_PKG=<a released FAX pkg> UPDATER_FOREIGN=<a pkg of another company>
#[test] #[ignore] fn only_our_untouched_installers_pass() {
    use updater::{install::check, releases::File};
    let d = std::env::temp_dir().join(format!("updater-test-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
    let fax = tools().iter().find(|t| t.slug == "fax").unwrap();
    let put = |k: &str| { let f = d.join(k); std::fs::copy(std::env::var(k).unwrap(), &f).unwrap(); let size = std::fs::metadata(&f).unwrap().len(); (f, File { name: "x.pkg".into(), url: String::new(), size, sha256: None }) };
    let (f, w) = put("UPDATER_PKG");
    let sum = check(&f, fax, &w).unwrap(); assert!(f.exists());
    assert!(check(&f, fax, &File { sha256: Some("00".into()), ..w.clone() }).unwrap_err().contains("damaged")); assert!(!f.exists());
    let (f, w) = put("UPDATER_PKG"); let mut b = std::fs::read(&f).unwrap(); let m = b.len() / 2; b[m] ^= 0xff; std::fs::write(&f, b).unwrap();
    assert!(check(&f, fax, &File { sha256: Some(sum), ..w.clone() }).is_err());
    let (f, w) = put("UPDATER_PKG"); let mut b = std::fs::read(&f).unwrap(); b[m] ^= 0xff; std::fs::write(&f, b).unwrap();
    println!("changed byte, no checksum known: {:?}", check(&f, fax, &w));
    let (f, w) = put("UPDATER_FOREIGN"); assert!(check(&f, fax, &w).unwrap_err().contains("not signed")); assert!(!f.exists());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn list_from_the_site() {
    let one = |slug: &str, name: &str, repo: &str, file: &str| format!(r##"{{"slug":"{slug}","name":"{name}","repo":"{repo}","file":"{file}","app":false,"glow":"#7375f2","image":"/x"}}"##);
    let good = one("new-thing", "NEW THING", "new-thing", "NEW THING");
    let v = updater::catalog::parse(format!("[{good},{},{}]", one("fax", "FAX", "fax", "FAX"), good).as_bytes()).unwrap();
    assert_eq!(v.iter().map(|t| t.name).collect::<Vec<_>>(), ["FAX", "NEW THING"]);
    assert_eq!((v[1].glow, v[1].shot.len()), (0x7375f2, 0));
    assert!(v[0].glow != 0x7375f2 && !v[0].shot.is_empty(), "a tool that is built in keeps its light and picture");
    // names that lead somewhere else, the app itself, and entries that miss something
    for bad in [one("../x", "x", "x", "x"), one("x", "x", "../x", "x"), one("x", "x", "x", "../../x"), one("x", "x", "x", ".x"), one("x", "x", "x", ""), one("x", "x", "x/y", "x"), one("updater", "x", "x", "x"), r#"{"slug":"x"}"#.into(), "7".into()] {
        assert!(updater::catalog::parse(format!("[{bad}]").as_bytes()).is_none(), "{bad}");
        assert_eq!(updater::catalog::parse(format!("[{bad},{good}]").as_bytes()).unwrap().len(), 1, "{bad}");
    }
    assert!(updater::catalog::parse(b"[]").is_none() && updater::catalog::parse(b"{}").is_none());
}
