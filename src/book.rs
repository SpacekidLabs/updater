//! The manuals, as the site sends them: one file with the words of all of them (`/manuals/books.json`, made from the site's own
//! manuals by its docs/manuals/export_books.py) and each manual's pictures, which are only asked for when it is opened.
//! Both are kept, so a manual that was open once also opens without a connection.
use crate::{Places, releases::{curl, if_new}};
use serde::Deserialize;
use std::{collections::HashMap, fs, path::PathBuf};

#[derive(Deserialize, Clone, Debug)]
pub struct Book { pub title: String, pub about: String, pub chapters: Vec<Chapter> }
#[derive(Deserialize, Clone, Debug)]
pub struct Chapter { pub title: String, pub blocks: Vec<Block> }
/// One of these is there. A kind this version doesn't know is left out.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Block { pub text: Option<String>, pub head: Option<String>, pub pic: Option<Pic>, pub items: Option<Vec<Item>> }
/// A part of a picture (`src`: x, y, w, h as parts of the whole), how big the manual shows it, and its dots.
#[derive(Deserialize, Clone, Debug)]
pub struct Pic { pub file: String, pub src: [f32; 4], pub w: f32, pub h: f32, #[serde(default)] pub dots: Vec<(String, f32, f32)> }
/// Its dot, name, range, words (**bold**) and small print.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Item { pub d: String, pub n: String, pub r: String, pub t: String, pub k: String }

pub type Books = HashMap<String, Book>;

fn dir(p: &Places) -> PathBuf { p.support().join("manuals") }
fn word(s: &str) -> bool { !s.is_empty() && s.len() <= 60 && !s.starts_with(['.', '-']) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) }

pub fn parse(json: &[u8]) -> Option<Books> {
    #[derive(Deserialize)]
    struct All { books: HashMap<String, serde_json::Value> }
    let sound = |b: &Book| !b.chapters.is_empty() && b.chapters.iter().flat_map(|c| &c.blocks).filter_map(|b| b.pic.as_ref()).all(|p| word(&p.file) && p.w >= 1.0 && p.h >= 1.0 && p.src.iter().all(|x| x.is_finite()) && p.src[2] > 0.0 && p.src[3] > 0.0);
    let v: Books = serde_json::from_slice::<All>(json).ok()?.books.into_iter().filter(|(s, _)| word(s)).filter_map(|(s, b)| Some((s, serde_json::from_value::<Book>(b).ok().filter(sound)?))).collect();
    (!v.is_empty()).then_some(v)
}
pub fn kept(p: &Places) -> Books { fs::read(dir(p).join("books.json")).ok().and_then(|j| parse(&j)).unwrap_or_default() }

/// Asks the site for the manuals' words. Some = they are new.
pub fn ask(p: &Places) -> Option<Books> {
    let (d, keep) = (dir(p), dir(p).join("books.json"));
    fs::create_dir_all(&d).ok()?;
    let (tag, new) = (d.join("books.etag"), d.join("books.new"));
    if !keep.exists() { let _ = fs::remove_file(&tag); }
    let (code, t) = if_new(p, &format!("{}/manuals/books.json", p.site), &tag, &new, &["--max-filesize", "5000000", "--compressed"]);
    let v = (code == "200").then(|| fs::read(&new).ok().and_then(|j| parse(&j))).flatten().filter(|_| fs::rename(&new, &keep).is_ok());
    if v.is_some() { let _ = match t { Some(t) => fs::write(&tag, t), None => fs::remove_file(&tag) }; }
    let _ = fs::remove_file(&new);
    v
}

/// Every picture of a manual: first the kept ones, then any that are new on the site. `say` gets the name and the picture,
/// or None when there is no kept one and none came in, and answers whether anybody still wants the rest.
pub fn pictures(p: &Places, slug: &str, book: &Book, say: impl Fn(&str, Option<image::RgbaImage>) -> bool) {
    let mut names: Vec<&str> = vec![];
    for b in book.chapters.iter().flat_map(|c| &c.blocks) { if let Some(p) = &b.pic && !names.contains(&p.file.as_str()) { names.push(&p.file) } }
    let d = dir(p).join(slug);
    if !word(slug) || fs::create_dir_all(&d).is_err() { return }
    let read = |f: &PathBuf| fs::read(f).ok().and_then(|b| decode(&b));
    let mut have = vec![];
    for n in &names { if let Some(im) = read(&d.join(n)) { have.push(*n); if !say(n, Some(im)) { return } } }
    for n in &names {
        let (tag, new) = (d.join(format!("{n}.etag")), d.join(format!("{n}.new")));
        if !have.contains(n) { let _ = fs::remove_file(&tag); }
        let (code, t) = if_new(p, &format!("{}/manuals/{slug}/{n}", p.site), &tag, &new, &["--max-filesize", "12000000"]);
        let im = (code == "200").then(|| read(&new)).flatten().filter(|_| fs::rename(&new, d.join(n)).is_ok());
        if im.is_some() { let _ = match t { Some(t) => fs::write(&tag, t), None => fs::remove_file(&tag) }; }
        let _ = fs::remove_file(&new);
        if (im.is_some() || !have.contains(n)) && !say(n, im) { return }
    }
}
fn decode(b: &[u8]) -> Option<image::RgbaImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
    let mut l = image::Limits::default();
    (l.max_image_width, l.max_image_height) = (Some(8000), Some(8000));
    r.limits(l);
    let im = r.decode().ok()?;
    Some(if im.width().max(im.height()) > 4096 { im.resize(4096, 4096, image::imageops::FilterType::Lanczos3) } else { im }.to_rgba8())
}

/// The manual as a PDF, in Downloads. A file that is there already is left alone.
pub fn pdf(p: &Places, slug: &str, title: &str) -> Result<PathBuf, String> {
    let d = p.home.join("Downloads");
    fs::create_dir_all(&d).map_err(|_| "Can't write to Downloads")?;
    let name = title.replace(['/', ':', '\\'], "-");
    let to = (1..100).map(|n| d.join(if n == 1 { format!("{name} manual.pdf") } else { format!("{name} manual {n}.pdf") })).find(|f| !f.exists()).ok_or("Too many copies in Downloads")?;
    let part = to.with_extension("part");
    let ok = curl(p).args(["-f", "-L", "-m", "120", "--max-filesize", "40000000", "-o"]).arg(&part).arg(format!("{}/manuals/{slug}/{slug}-manual.pdf", p.site)).output().is_ok_and(|o| o.status.success());
    // a site that doesn't have it may answer with a page
    let done = ok && fs::read(&part).is_ok_and(|b| b.starts_with(b"%PDF")) && fs::rename(&part, &to).is_ok();
    let _ = fs::remove_file(&part);
    if done { Ok(to) } else { Err("Couldn't get the PDF".into()) }
}
