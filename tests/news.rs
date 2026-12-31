//! Which plugin the banner shows.
use updater::{catalog::{self, Tool}, news, releases::{File, Release}};

fn tool(slug: &'static str, since: &'static str) -> Tool { Tool { slug, name: slug, repo: slug, file: slug, app: false, glow: 0, since, hook: "", video: "", shot: &[] } }
fn out(date: &str, file: bool) -> Release { Release { version: "0.1.0".into(), date: date.into(), notes: "X is an effect.\n\n- One.".into(), file: file.then(|| File { name: "x.pkg".into(), url: String::new(), size: 1, sha256: None }) } }

#[test] fn days() {
    assert_eq!(news::day("1970-01-01"), Some(0)); assert_eq!(news::day("2026-12-31"), Some(20818)); assert_eq!(news::day("2028-03-01").unwrap() - news::day("2028-02-28").unwrap(), 2);
    for bad in ["", "2026", "2026-13-01", "2026-12-xx", "x2026-12-3", "ä026-12-31"] { assert_eq!(news::day(bad), None, "{bad}") }
}
#[test] fn only_the_last_one_and_only_while_new() {
    let d = |s: &str| news::day(s).unwrap();
    let (tools, o) = ([tool("fuzz", ""), tool("raster", ""), tool("old", "2026-11-30")], [vec![out("2026-12-30", true), out("2026-12-24", true)], vec![out("2026-12-31", true)], vec![out("2027-01-02", true)]]);
    // an update of an older plugin doesn't make it new, whether the site or the first release says how old it is
    assert_eq!(news::newest(&tools, &o, d("2026-12-31")), Some(1));
    assert_eq!(news::newest(&tools, &o, d("2027-01-13")), Some(1));
    assert_eq!(news::newest(&tools, &o, d("2027-01-14")), None);
    assert_eq!(news::newest(&tools, &o, d("2026-12-30")), Some(1), "a day ahead of us");
    assert_eq!(news::newest(&tools, &o, d("2026-12-20")), None, "a clock that is wrong");
    // nothing to install, nothing known
    assert_eq!(news::newest(&tools[1..2], &[vec![out("2026-12-31", false)]], d("2026-12-31")), None);
    assert_eq!(news::newest(&tools, &[vec![], vec![], vec![]], d("2026-12-31")), None);
    assert_eq!(news::about(&tools[1], &o[1]), "X is an effect.");
}
#[test] fn extras_from_the_site() {
    let one = |more: &str| catalog::parse(format!(r##"[{{"slug":"x","name":"X","repo":"x","file":"X","app":false,"glow":"#ffffff"{more}}}]"##).as_bytes()).unwrap().remove(0);
    let t = one(r#","since":"2026-12-31","hook":"An effect.","video":"dCRVlYr4l6c""#);
    assert_eq!((t.since, t.hook, t.video), ("2026-12-31", "An effect.", "dCRVlYr4l6c"));
    // missing or strange ones are left out, the plugin stays
    for more in ["", r#","since":"soon","hook":"a\nb","video":"../../../x&""#, r#","since":null,"video":"-F /etc/hosts""#] { let t = one(more); assert_eq!((t.since, t.hook, t.video), ("", "", ""), "{more}") }
}
