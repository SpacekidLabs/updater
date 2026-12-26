//! Pictures that go with a message. Each is drawn anew as a JPEG that isn't too big, so nothing a camera wrote into the file
//! (where it was taken) leaves this Mac. They are kept in the support folder under their id, the site's ones too.
use crate::{Places, messages::random, releases::curl};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, codecs::jpeg::JpegEncoder};
use serde::{Deserialize, Serialize};
use std::{fs, io::Cursor, path::{Path, PathBuf}, process::Stdio};

/// In one message; the site takes no more.
pub const MOST: usize = 4;
const LONGEST: u32 = 2000;
const BYTES: usize = 1_400_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pic { pub id: String, pub w: u32, pub h: u32 }

fn folder(p: &Places) -> PathBuf { p.support().join("message-pictures") }
/// The id also comes from the site, so it has to be one before it is part of a path.
pub fn file(p: &Places, id: &str) -> PathBuf { folder(p).join(format!("{}.jpg", if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) { id } else { "none" })) }

/// A picture file of any kind macOS can read.
pub fn from_file(p: &Places, f: &Path) -> Result<Pic, String> {
    let no = || format!("{} is not a picture", f.file_name().unwrap_or_default().to_string_lossy());
    if fs::metadata(f).map_err(|_| no())?.len() > 200_000_000 { return Err("That picture is too big".into()) }
    if let Some(im) = fs::read(f).ok().and_then(|b| read(&b)) { return keep(p, im) }
    // what the image library doesn't know (an iPhone's HEIC) macOS turns into a JPEG first
    let t = std::env::temp_dir().join(format!("skl-{}.jpg", random(8)));
    let ok = std::process::Command::new("/usr/bin/sips").args(["-s", "format", "jpeg", "-Z", "4000"]).arg(f).arg("--out").arg(&t).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let im = ok.then(|| fs::read(&t).ok().and_then(|b| read(&b))).flatten();
    let _ = fs::remove_file(&t);
    keep(p, im.ok_or_else(no)?)
}
/// From the clipboard.
pub fn from_pixels(p: &Places, w: u32, h: u32, rgba: Vec<u8>) -> Result<Pic, String> { keep(p, DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, rgba).ok_or("That is not a picture")?)) }
fn read(b: &[u8]) -> Option<DynamicImage> {
    let mut d = ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = d.orientation().ok()?;
    let mut im = DynamicImage::from_decoder(d).ok()?;
    im.apply_orientation(turn);
    Some(im)
}
fn keep(p: &Places, im: DynamicImage) -> Result<Pic, String> {
    let mut size = LONGEST;
    let (small, jpg) = loop {
        let im = if im.width().max(im.height()) > size { im.resize(size, size, image::imageops::FilterType::Triangle) } else { im.clone() };
        let rgb = on_white(&im);
        let best = [86, 74, 62].into_iter().find_map(|q| { let mut v = vec![]; JpegEncoder::new_with_quality(&mut v, q).encode_image(&rgb).ok()?; (v.len() <= BYTES).then_some(v) });
        match best { Some(v) => break (rgb, v), None if size > 300 => size = size * 7 / 10, None => return Err("That picture is too big".into()) }
    };
    let pic = Pic { id: random(8), w: small.width(), h: small.height() };
    fs::create_dir_all(folder(p)).and_then(|_| fs::write(file(p, &pic.id), jpg)).map_err(|_| "The picture could not be kept".to_string())?;
    Ok(pic)
}
/// A window's screenshot is clear around its edge.
fn on_white(im: &DynamicImage) -> RgbImage {
    if !im.color().has_alpha() { return im.to_rgb8() }
    let im = im.to_rgba8();
    RgbImage::from_fn(im.width(), im.height(), |x, y| { let [r, g, b, a] = im.get_pixel(x, y).0; let m = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8; image::Rgb([m(r), m(g), m(b)]) })
}

fn run(p: &Places, key: &str, more: &[&str], end: &str, to: Option<&Path>) -> Result<String, String> {
    use std::io::Write;
    let mut c = curl(p);
    c.args(["-m", "60", "-o"]).arg(to.unwrap_or(Path::new("/dev/null"))).args(["-w", "%{http_code}", "-K", "-"]).args(more).arg(format!("{}/api/app-picture{end}", p.site));
    // the key goes in from the side: the command line of a program can be read by others
    let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "No connection")?;
    if let Some(mut i) = c.stdin.take() { let _ = i.write_all(format!("header = \"Authorization: Bearer {key}\"\n").as_bytes()); }
    let out = c.wait_with_output().map_err(|_| "No connection")?;
    if !out.status.success() { return Err("No connection".into()) }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// Sends one, for the message `line`.
pub fn send(p: &Places, key: &str, pic: &Pic, line: &str) -> Result<(), String> {
    let f = file(p, &pic.id);
    if !f.exists() { return Ok(()) } // gone from this Mac: the words still go
    let (head, data) = (format!("X-Picture: {}.{line}.{}x{}", pic.id, pic.w, pic.h), format!("@{}", f.display()));
    match run(p, key, &["-H", "Content-Type: image/jpeg", "-H", &head, "--data-binary", &data], "", None)?.as_str() {
        "200" => Ok(()), "429" => Err("Too many pictures today".into()), "401" => Err("The key doesn't work".into()), c => Err(format!("The site answered {c}")),
    }
}
/// The picture, at most `most` wide and high. From this Mac, else from the site.
pub fn load(p: &Places, key: &str, id: &str, most: u32) -> Option<image::RgbaImage> {
    let f = file(p, id);
    if !f.exists() {
        let new = f.with_extension("new");
        fs::create_dir_all(folder(p)).ok()?;
        let ok = run(p, key, &["--max-filesize", "3000000"], &format!("?id={id}"), Some(&new)).is_ok_and(|c| c == "200");
        if !ok || fs::rename(&new, &f).is_err() { let _ = fs::remove_file(&new); return None }
    }
    let im = image::load_from_memory_with_format(&fs::read(&f).ok()?, image::ImageFormat::Jpeg).ok()?;
    Some(if im.width().max(im.height()) > most { im.resize(most, most, image::imageops::FilterType::Triangle) } else { im }.to_rgba8())
}
/// Clears what no message has any more.
pub fn tidy(p: &Places, used: &[&str]) { for f in fs::read_dir(folder(p)).into_iter().flatten().flatten() { if !f.path().file_stem().is_some_and(|s| used.iter().any(|u| s == *u)) { let _ = fs::remove_file(f.path()); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_and_without_its_past() {
        let root = std::env::temp_dir().join(format!("skl-test-{}", random(8)));
        let p = Places { home: root.join("home"), root: root.clone(), test: true, site: String::new() };
        fs::create_dir_all(&root).unwrap();
        // noise is the hardest to make small
        let mut s = 7u32;
        let im = RgbImage::from_fn(3000, 2400, |_, _| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); image::Rgb([(s >> 24) as u8, (s >> 16) as u8, (s >> 8) as u8]) });
        im.save(root.join("a.png")).unwrap();
        let a = from_file(&p, &root.join("a.png")).unwrap();
        let b = fs::read(file(&p, &a.id)).unwrap();
        assert!(b.len() <= BYTES && a.w <= LONGEST && (a.w as f32 / a.h as f32 - 1.25).abs() < 0.01 && b.starts_with(&[0xff, 0xd8, 0xff]) && !b.windows(4).any(|w| w == b"Exif"));
        // clear becomes white
        let c = from_pixels(&p, 2, 1, vec![0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        assert!(load(&p, "", &c.id, 100).unwrap().get_pixel(0, 0).0[0] > 250);
        fs::write(root.join("b.txt"), "hello").unwrap();
        assert_eq!(from_file(&p, &root.join("b.txt")).unwrap_err(), "b.txt is not a picture");
        assert!(file(&p, "../../x").ends_with("message-pictures/none.jpg"));
        tidy(&p, &[&a.id]);
        assert!(file(&p, &a.id).exists() && !file(&p, &c.id).exists());
        let _ = fs::remove_dir_all(root);
    }
}
