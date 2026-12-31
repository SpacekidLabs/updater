//! The window: the list of plugins, one page per plugin with what changed, the manuals (booklet.rs) and the messages (talk.rs).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui::{self, Align2, Color32, CursorIcon, FontFamily, FontId, Id, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use std::{collections::{BTreeMap, HashMap}, path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc}, time::SystemTime};
use updater::{Places, catalog::{self, Tool, tools}, cmp, install::{self, Job, Msg, Step}, news, notes, own, releases::{self, Release}, scan::{self, Copy}};

mod banner;
mod booklet;
mod flip;
mod mac;
mod stay;
mod talk;

const W: f32 = 900.0;
/// The least height: what the What's new page needs.
const LOW: f32 = 674.0;
/// The middle of the top bar, where macOS puts its window buttons.
const BAR: f32 = 26.0;
const ROOM: Color32 = hex(0x151311);
const INK: Color32 = hex(0xf3efe9);
const DIM: Color32 = hex(0xa1988f);
const EDGE: Color32 = hex(0x4b453f);
const LINE: Color32 = hex(0x332e29);
const RED: Color32 = hex(0xff7b6e);
const fn hex(c: u32) -> Color32 { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }
fn font(name: &str, size: f32) -> FontId { FontId::new(size, FontFamily::Name(name.into())) }
fn mb(b: u64) -> String { let m = b as f64 / 1048576.0; if m < 99.95 { format!("{m:.1}") } else { format!("{m:.0}") } }

enum Ev { Found(&'static [Tool], Vec<Vec<Copy>>), List(Option<Option<Vec<Tool>>>, bool), Releases(usize, Result<Vec<Release>, String>), Picture(&'static str), Run(Msg), Own(Option<Release>), Mine(Mine), Started(String), Books(updater::book::Books), Plate(&'static str, String, Option<egui::ColorImage>), Pdf(&'static str, Option<String>), Talk(talk::Got) }
/// The app's own update.
enum Mine { Idle, Loading(u64), Installing, Failed(String) }

struct App {
    at: Places, tx: mpsc::Sender<Ev>, rx: mpsc::Receiver<Ev>,
    copies: Vec<Vec<Copy>>, out: Vec<Vec<Release>>, asking: usize, scanned: bool, trouble: Option<String>, checked: Option<String>, tried: Option<SystemTime>, front: bool,
    steps: BTreeMap<usize, Step>, jobs: Vec<usize>, running: bool, password: bool, stop: Arc<AtomicBool>, note: Option<String>,
    /// `closed`: the new plugin whose banner was put away.
    skip: BTreeMap<String, String>, closed: String, page: Option<usize>, was: HashMap<usize, String>,
    own: Option<Release>, mine: Mine, shots: HashMap<&'static str, TextureHandle>, mark: Vec<Pos2>, tall: f32,
    /// The manuals, whether their page is showing, and the one that is open.
    books: HashMap<String, Arc<updater::book::Book>>, manuals: bool, open: Option<booklet::Open>,
    talk: talk::Talk, stay: stay::Stay,
    /// In the menu bar the app only hides when its window is closed, unless it was told to quit; and it can start there.
    quitting: bool, quiet: bool,
    frame: u32, script: Vec<(u32, egui::Event)>, shot: Option<(PathBuf, Vec<u32>)>,
}

fn shelf(b: updater::book::Books) -> HashMap<String, Arc<updater::book::Book>> { b.into_iter().map(|(s, b)| (s, Arc::new(b))).collect() }
/// Space Grotesk and Space Mono, then egui's own, then macOS's symbols for what the manuals use (↔ ⌫).
fn fonts() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    for (n, b) in [("g5", &include_bytes!("../assets/fonts/grotesk-500.ttf")[..]), ("g7", include_bytes!("../assets/fonts/grotesk-700.ttf")), ("mono", include_bytes!("../assets/fonts/SpaceMono.ttf"))] {
        f.font_data.insert(n.into(), Arc::new(egui::FontData::from_static(b)));
        let mut v = vec![n.to_string()];
        v.extend(f.families[&FontFamily::Proportional].clone());
        f.families.insert(FontFamily::Name(n.into()), v);
    }
    if let Ok(b) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
        f.font_data.insert("symbols".into(), Arc::new(egui::FontData::from_owned(b)));
        for v in f.families.values_mut() { v.push("symbols".into()) }
    }
    f
}
fn clock() -> String { String::from_utf8_lossy(&std::process::Command::new("/bin/date").arg("+%H:%M").output().map(|o| o.stdout).unwrap_or_default()).trim().to_string() }
fn picture(ctx: &egui::Context, name: String, jpg: &[u8]) -> Option<TextureHandle> {
    let im = image::load_from_memory_with_format(jpg, image::ImageFormat::Jpeg).ok()?.to_rgba8();
    Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], &im), egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }))
}

/// The window opens as tall as it last was, so it doesn't jump when the list comes in.
fn last_height(p: &Places) -> f32 { std::fs::read_to_string(p.support().join("height")).ok().and_then(|s| s.trim().parse::<f32>().ok()).filter(|h| (LOW..2000.0).contains(h)).unwrap_or(LOW) }

/// A taller title bar, so the window buttons stand in the middle of the top bar. An empty toolbar is macOS's own way to get
/// one, but its view lies over the bar and would take every click there, so it is hidden. Called every frame: macOS can bring it back.
#[cfg(target_os = "macos")]
fn tall_bar(h: &impl raw_window_handle::HasWindowHandle) {
    use objc2::{class, msg_send, rc::Retained, runtime::{AnyObject, Bool}};
    let Ok(raw_window_handle::RawWindowHandle::AppKit(h)) = h.window_handle().map(|h| h.as_raw()) else { return };
    // Safety: eframe's own live view, on the main thread
    unsafe {
        let view: &AnyObject = h.ns_view.cast::<AnyObject>().as_ref();
        let win: *mut AnyObject = msg_send![view, window];
        if win.is_null() { return }
        let bar: *mut AnyObject = msg_send![win, toolbar];
        if bar.is_null() {
            let bar: Retained<AnyObject> = msg_send![class!(NSToolbar), new];
            let _: () = msg_send![win, setToolbar: &*bar];
            let _: () = msg_send![win, setToolbarStyle: 3isize]; // unified
            let _: () = msg_send![win, setTitlebarSeparatorStyle: 1isize]; // no line under it
        }
        let close: *mut AnyObject = msg_send![win, standardWindowButton: 0usize];
        if close.is_null() { return }
        let title: *mut AnyObject = msg_send![close, superview];
        if title.is_null() { return }
        let views: Retained<AnyObject> = msg_send![title, subviews];
        let n: usize = msg_send![&*views, count];
        for k in 0..n {
            let v: *mut AnyObject = msg_send![&*views, objectAtIndex: k];
            if (*v).class().name().to_bytes().ends_with(b"NSToolbarView") { let _: () = msg_send![v, setHidden: Bool::YES]; }
        }
    }
}

impl App {
    /// Makes the window as tall as its list, so nothing is cut. A list too long for the screen scrolls, and ends between two rows.
    /// Gives back where the list ends.
    fn fit(&mut self, ctx: &egui::Context, all: f32, top: f32, row: f32) -> f32 {
        let (screen, at) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
        // the menu bar and the Dock
        let room = std::env::var("UPDATER_SCREEN").ok().and_then(|s| s.parse().ok()).or(screen.map(|s| s.y)).unwrap_or(900.0) - 34.0 - 84.0;
        let end = if all <= room.max(LOW) { all } else { top + ((room.max(LOW) - top) / row).floor() * row };
        let h = end.max(LOW).round();
        if h == self.tall { return end }
        self.tall = h;
        let _ = std::fs::create_dir_all(self.at.support()).and_then(|_| std::fs::write(self.at.support().join("height"), h.to_string()));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(W, h)));
        if let (Some(s), Some(r)) = (screen, at) && r.top() < s.y && r.top() + h > s.y - 84.0 { ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(r.left(), (s.y - 84.0 - h).max(34.0)))) }
        end
    }

    fn new(cc: &eframe::CreationContext) -> Self {
        #[cfg(target_os = "macos")]
        tall_bar(cc);
        cc.egui_ctx.set_fonts(fonts());
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let mark = include_str!("../assets/mark.svg").split(" d=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").split(['M', 'L', 'Z']).filter_map(|p| { let mut n = p.split_whitespace().filter_map(|x| x.parse().ok()); Some(pos2(n.next()?, n.next()?)) }).collect();
        let at = Places::new();
        if let Some(v) = catalog::last(&at) { catalog::set(v) }
        let (tx, rx) = mpsc::channel();
        let env = |k: &str| std::env::var(k).ok();
        let mut a = App {
            out: tools().iter().map(|t| releases::cached(&at, t)).collect(), copies: vec![vec![]; tools().len()], asking: 0, scanned: false, trouble: None, checked: None, tried: None, front: true,
            steps: BTreeMap::new(), jobs: vec![], running: false, password: false, stop: Arc::default(), note: None,
            skip: std::fs::read(at.support().join("skipped.json")).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default(), closed: news::closed(&at), page: None, was: HashMap::new(),
            own: None, mine: Mine::Idle, shots: HashMap::new(), mark, tall: last_height(&at), books: shelf(updater::book::kept(&at)), manuals: false, open: None, talk: talk::Talk::load(&at), stay: stay::Stay::load(&at), at, tx, rx,
            quitting: false, quiet: false, frame: 0, script: env("UPDATER_SCRIPT").map(|s| script(&s)).unwrap_or_default(), shot: env("UPDATER_SHOT").map(|p| (p.into(), env("UPDATER_FRAMES").unwrap_or("120".into()).split(',').filter_map(|n| n.parse().ok()).collect())),
        };
        mac::start(&cc.egui_ctx);
        a.stay_start();
        if a.at.test { let ctx = cc.egui_ctx.clone(); std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_millis(500)); ctx.request_repaint() }); }
        a.check(&cc.egui_ctx, false);
        a.talk_tick(&cc.egui_ctx);
        // a window that opens behind others isn't drawn, but it runs
        let (at, tx, ctx) = (a.at.clone(), a.tx.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(3)); if let Some(n) = own::started(&at) { let _ = tx.send(Ev::Started(n)); ctx.request_repaint() } });
        a
    }

    // ---- what is known ----
    fn have(&self, i: usize) -> Option<&str> { scan::have(&self.copies[i]) }
    fn newest(&self, i: usize) -> Option<&Release> { self.out[i].iter().find(|r| r.file.is_some()) }
    fn behind(&self, i: usize) -> bool { matches!((self.have(i), self.newest(i)), (Some(h), Some(n)) if cmp(h, &n.version).is_lt()) }
    fn skipped(&self, i: usize) -> bool { self.newest(i).is_some_and(|n| self.skip.get(tools()[i].slug) == Some(&n.version)) }
    /// The rows on top: everything to update, and what this run is doing or has done.
    fn waiting(&self) -> Vec<usize> { (0..tools().len()).filter(|i| self.steps.contains_key(i) || self.behind(*i) && !self.skipped(*i)).collect() }
    fn todo(&self) -> Vec<usize> { self.waiting().into_iter().filter(|i| self.steps.get(i) != Some(&Step::Done)).collect() }
    /// A newer copy stands beside an old one: the update is only there to clear the old one.
    fn old_copy(&self, i: usize) -> bool { let c = &self.copies[i]; self.newest(i).is_some_and(|n| c.iter().any(|c| c.version == n.version) && self.behind(i) && { let h = self.have(i).unwrap_or(""); let old = c.iter().find(|c| c.version == h).and_then(|c| c.path.parent().map(|p| p.starts_with(&self.at.home))); let new = c.iter().find(|c| c.version == n.version).and_then(|c| c.path.parent().map(|p| p.starts_with(&self.at.home))); old != new }) }
    fn size(&self, v: &[usize]) -> u64 { v.iter().filter_map(|i| self.newest(*i)?.file.as_ref()).map(|f| f.size).sum() }

    // ---- actions ----
    fn look(&self, ctx: &egui::Context) {
        let (at, tx, ctx) = (self.at.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let t = tools(); let _ = tx.send(Ev::Found(t, t.iter().map(|t| scan::scan(&at, t)).collect())); ctx.request_repaint() });
    }
    fn check(&mut self, ctx: &egui::Context, now: bool) {
        if self.asking > 0 || self.running || self.busy() { return }
        (self.asking, self.trouble, self.tried) = (1, None, Some(SystemTime::now()));
        self.steps.clear();
        self.look(ctx);
        let (at, tx, ctx) = (self.at.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let _ = tx.send(Ev::List(releases::ask_site(&at, now), now)); ctx.request_repaint() });
    }
    /// The site has answered, or it can't: every tool's releases come from what is kept now, or from GitHub.
    fn ask(&mut self, answer: Option<Option<Vec<Tool>>>, now: bool, ctx: &egui::Context) {
        let (site, list) = (answer.is_some(), answer.flatten());
        let news = list.is_some();
        if let Some(v) = list && !self.running { self.adopt(v); self.look(ctx) }
        self.asking = tools().len();
        let go = |f: Box<dyn FnOnce(&Places, &dyn Fn(Ev)) + Send>| { let (at, tx, ctx) = (self.at.clone(), self.tx.clone(), ctx.clone()); std::thread::spawn(move || f(&at, &|e| { let _ = tx.send(e); ctx.request_repaint() })); };
        for (i, t) in tools().iter().enumerate() { go(Box::new(move |at, say| say(Ev::Releases(i, releases::fetch(at, t, now))))) }
        if own::bundle(&self.at).is_some() { go(Box::new(move |at, say| say(Ev::Own(own::newer(&releases::own(at, site, now)).cloned())))) }
        go(Box::new(|at, say| if let Some(b) = updater::book::ask(at) { say(Ev::Books(b)) }));
        if news { go(Box::new(|at, say| releases::pictures(at, |s| say(Ev::Picture(s))))) }
    }
    /// Another list than before: what is known of each tool moves to its new place.
    fn adopt(&mut self, v: Vec<Tool>) {
        let old = tools();
        if v == old { return }
        catalog::set(v);
        let to = |i: usize| tools().iter().position(|t| t.slug == old[i].slug);
        let (mut copies, mut out) = (vec![vec![]; tools().len()], tools().iter().map(|t| releases::cached(&self.at, t)).collect::<Vec<_>>());
        for (i, (c, o)) in std::mem::take(&mut self.copies).into_iter().zip(std::mem::take(&mut self.out)).enumerate() { if let Some(n) = to(i) { copies[n] = c; if out[n].is_empty() { out[n] = o } } }
        (self.copies, self.out) = (copies, out);
        self.steps = std::mem::take(&mut self.steps).into_iter().filter_map(|(i, s)| Some((to(i)?, s))).collect();
        self.was = std::mem::take(&mut self.was).into_iter().filter_map(|(i, s)| Some((to(i)?, s))).collect();
        self.jobs.clear();
        self.page = self.page.and_then(to);
        self.talk.back = self.talk.back.and_then(to);
    }
    fn busy(&self) -> bool { !matches!(self.mine, Mine::Idle | Mine::Failed(_)) }
    /// Updates the app itself, then quits and opens the new one.
    fn update_own(&mut self, ctx: &egui::Context) {
        let Some(new) = self.own.clone().filter(|_| !self.running && !self.busy()) else { return };
        (self.mine, self.page, self.stop) = (Mine::Loading(0), None, Arc::default());
        let (at, stop, tx, ctx) = (self.at.clone(), self.stop.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let say = |m| { let _ = tx.send(Ev::Mine(m)); ctx.request_repaint() };
            let done = own::update(&at, &new, &stop, |n| say(n.map_or(Mine::Installing, Mine::Loading)));
            // from here, not from the window: one that is hidden behind others isn't drawn and would never get to it
            if done.is_ok() && own::reopen(&at, &new.version).is_ok() { own::quit() }
            say(match done { Ok(()) => Mine::Failed("Updated. Quit the app and open it again".into()), Err(_) if stop.load(Relaxed) => Mine::Idle, Err(e) => Mine::Failed(e) });
        });
    }
    fn update(&mut self, v: Vec<usize>, ctx: &egui::Context) {
        if self.running || self.busy() { return }
        let jobs: Vec<Job> = v.iter().filter_map(|&i| { let n = self.newest(i)?; Some(Job { tool: i, version: n.version.clone(), file: n.file.clone()? }) }).collect();
        if jobs.is_empty() { return }
        self.steps.retain(|_, s| *s == Step::Done);
        self.jobs = jobs.iter().map(|j| j.tool).collect();
        for &i in &self.jobs { self.steps.insert(i, Step::Waiting); if let Some(h) = scan::have(&self.copies[i]) { self.was.insert(i, h.into()); } }
        for &i in &self.jobs { self.skip.remove(tools()[i].slug); }
        self.save();
        (self.running, self.password, self.note, self.stop) = (true, false, None, Arc::default());
        let (at, stop, tx, ctx) = (self.at.clone(), self.stop.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (t, r) = mpsc::channel();
            let pass = std::thread::spawn(move || for m in r { let _ = tx.send(Ev::Run(m)); });
            install::run(at, jobs, stop, t, || ctx.request_repaint());
            let _ = pass.join();
            ctx.request_repaint();
        });
    }
    fn save(&self) { let _ = std::fs::create_dir_all(self.at.support()); let _ = std::fs::write(self.at.support().join("skipped.json"), serde_json::to_vec(&self.skip).unwrap_or_default()); }
    fn events(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                // a list from before the tools changed is of no use
                Ev::Found(t, c) => if std::ptr::eq(t, tools()) { (self.copies, self.scanned) = (c, true) },
                Ev::List(l, now) => self.ask(l, now, ctx),
                Ev::Picture(slug) => { self.shots.remove(slug); }
                Ev::Own(r) => if !self.busy() { self.own = r },
                Ev::Started(n) => self.note = Some(n),
                // an open one stays as it is
                Ev::Books(b) => self.books = shelf(b),
                Ev::Plate(slug, name, im) => self.plate(ctx, slug, name, im),
                Ev::Pdf(slug, e) => if let Some(o) = self.open.as_mut().filter(|o| o.slug == slug) { o.pdf = e.map_or(booklet::Pdf::Saved, booklet::Pdf::Failed) },
                Ev::Mine(m) => self.mine = m,
                Ev::Talk(g) => self.talk_got(ctx, g),
                Ev::Releases(i, r) => {
                    self.asking = self.asking.saturating_sub(1);
                    match r { Ok(v) => self.out[i] = v, Err(e) => self.trouble = Some(e) }
                    if self.asking == 0 && self.trouble.is_none() { self.checked = Some(clock()) }
                }
                Ev::Run(Msg::Step(i, s)) => { if s == Step::Done { self.look(ctx) } self.steps.insert(i, s); }
                Ev::Run(Msg::Password) => self.password = true,
                Ev::Run(Msg::End(n)) => {
                    (self.running, self.password) = (false, false);
                    self.steps.retain(|_, s| matches!(s, Step::Done | Step::Failed(_)));
                    self.note = n;
                    self.look(ctx);
                }
            }
        }
        // coming back to the window after an hour asks again, sooner when the last try failed. Every time, it looks at what is
        // installed: a plugin may have been updated without this app.
        let front = ctx.input(|i| i.focused);
        if front && self.asking == 0 && !self.running && !self.busy() {
            let wait = if self.trouble.is_some() { 300 } else { 3700 };
            if self.tried.is_some_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > wait)) { self.check(ctx, false) } else if !self.front { self.look(ctx) }
        }
        // and whether a plugin took its program down meanwhile
        if front && (!self.front || self.frame == 2) { self.find_crash(ctx) }
        if (front || self.talk.owner()) && !self.busy() { self.talk_tick(ctx) }
        if !front && self.front { self.talk.keep_draft(&self.at) }
        self.front = front;
    }

    // ---- drawing ----
    fn header(&mut self, ui: &mut Ui, ink: Color32) {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(ui.ctx().content_rect().width(), 40.0));
        let drag = ui.interact(r, Id::unique("title"), Sense::click_and_drag());
        if drag.drag_started() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag) }
        let p = ui.painter();
        let word = |s: &str, size: f32, gap: f32| { let mut j = egui::text::LayoutJob::default(); j.append(s, 0.0, egui::TextFormat { font_id: font("mono", size), color: ink, extra_letter_spacing: gap, ..Default::default() }); p.layout_job(j) };
        let (a, b, k) = (word("SPACEKID", 15.7, 0.6), word("LABS", 11.2, 4.8), 28.0 / 52.0);
        let x = ((W - 39.0 - a.size().x) / 2.0).round();
        p.add(Shape::closed_line(self.mark.iter().map(|q| pos2(x + (q.x - 6.0) * k, BAR - 14.0 + (q.y - 6.0) * k)).collect(), Stroke::new(1.5, ink)));
        for (g, y) in [(a, -6.5), (b, 9.0)] { p.galley(pos2(x + 39.0, BAR + y - g.size().y / 2.0), g, ink); }
    }
    /// When it last checked; a click checks again.
    fn again(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let busy = self.asking > 0;
        let s = if busy { "Checking…".to_string() } else if let Some(t) = &self.trouble { t.clone() } else { self.checked.as_ref().map(|c| format!("Checked {c}")).unwrap_or_default() };
        let g = ui.painter().layout_no_wrap(s, font("g5", 13.0), Color32::PLACEHOLDER);
        let r = Rect::from_min_max(pos2(849.0 - g.size().x, BAR - g.size().y / 2.0), pos2(872.0, BAR + g.size().y / 2.0));
        let hit = ui.interact(r.expand(7.0), Id::unique("again"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Check again");
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Check again"));
        let c = if hit.hovered() { INK } else if self.trouble.is_some() && !busy { RED } else { DIM };
        let p = ui.painter();
        p.galley(r.min, g, c);
        let turn = if busy { ctx.request_repaint(); ctx.input(|i| i.time) as f32 * 5.0 } else { 0.0 };
        let at = |a: f32, r: f32| pos2(865.0, BAR) + egui::Vec2::angled(a + turn) * r;
        p.add(Shape::line((0..=28).map(|k| at(-0.15 + k as f32 / 28.0 * 5.35, 5.8)).collect(), Stroke::new(1.6, c)));
        // the arrow head, where the ring opens
        let (o, d) = (at(5.2, 5.8), egui::Vec2::angled(5.2 + turn));
        p.add(Shape::convex_polygon(vec![o - d.rot90() * 5.4, o + d * 3.6, o - d * 3.6], c, Stroke::NONE));
        if hit.clicked() && !busy { self.check(&ctx, true) }
    }

    /// The site's picture, the built-in one, or for a new tool whose picture isn't here yet, its colour.
    fn picture_of(&mut self, ctx: &egui::Context, i: usize) -> TextureHandle {
        let t = &tools()[i];
        self.shots.entry(t.slug).or_insert_with(|| std::fs::read(releases::picture(&self.at, t)).ok().and_then(|j| picture(ctx, t.slug.into(), &j)).or_else(|| picture(ctx, t.slug.into(), t.shot))
            .unwrap_or_else(|| ctx.load_texture(t.slug, egui::ColorImage::filled([5, 3], hex(t.glow).gamma_multiply(0.5)), egui::TextureOptions::NEAREST))).clone()
    }
    /// How much of a plugin's window is lit: all of it, or as much as is downloaded.
    fn lit(&self, i: usize) -> f32 {
        match self.steps.get(&i) { Some(Step::Loading(n)) => *n as f32 / self.size(&[i]).max(1) as f32, Some(Step::Waiting) if self.running => 0.0, _ => 1.0 }
    }

    fn list(&mut self, ui: &mut Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        // a new plugin has the banner; it is only in the list as well when there is an update for it
        let new = self.new_one();
        let alone = |i: &usize| new == Some(*i) && !self.behind(*i) && !self.was.contains_key(i);
        let (mut rows, mut todo) = (self.waiting(), self.todo());
        rows.retain(|i| !alone(i));
        todo.retain(|i| !alone(i));
        let p = ui.painter().clone();
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        self.tabs(ui);
        self.again(ui);
        if !self.scanned || (self.asking > 0 && self.out.iter().all(|r| r.is_empty())) { p.text(area.center(), Align2::CENTER_CENTER, "Checking…", font("g7", 24.0), DIM); return }

        let mut y = 58.0;
        if let Some(n) = self.note.clone() {
            let r = Rect::from_min_size(pos2(28.0, y), vec2(844.0, 36.0));
            p.rect_filled(r, 8.0, hex(0x40331a));
            let g = elide(&p, &n, font("g5", 14.0), hex(0xffdf9a), 770.0);
            p.galley(pos2(42.0, y + 18.0 - g.size().y / 2.0), g, hex(0xffdf9a));
            if link(ui, pos2(858.0, y + 18.0), Align2::RIGHT_CENTER, "OK", font("g7", 14.0), hex(0xffdf9a), false).clicked() { self.note = None }
            y += 44.0;
        }
        if let Some(new) = self.own.clone() {
            let r = Rect::from_min_size(pos2(28.0, y), vec2(844.0, 44.0));
            p.rect_filled(r, 8.0, hex(0x2a2521));
            let c = r.center().y;
            let t = p.text(pos2(42.0, c), Align2::LEFT_CENTER, "This app", font("g7", 14.0), INK);
            versions(&p, pos2(t.right() + 12.0, c), Some(own::VERSION), &new.version, ("g5", "g7"), 14.0, DIM, hex(catalog::ME.glow));
            let (s, w, line, col) = match &self.mine { Mine::Failed(e) => ("Try again", 88.0, e.clone(), RED), _ => ("Update", 78.0, notes::lines(&new.notes).into_iter().next().map(|l| l.text).unwrap_or_default(), DIM) };
            let b = Rect::from_min_size(pos2(r.right() - 7.0 - w, c - 15.0), vec2(w, 30.0));
            let g = elide(&p, &line, font("g5", 14.0), col, b.left() - 272.0);
            p.galley(pos2(256.0, c - g.size().y / 2.0), g, col);
            if !self.running && button(ui, b, s, true, 13.0, Id::unique("own")).clicked() { self.update_own(&ctx) }
            y += 52.0;
        }
        if !self.running { y += self.crash_note(ui, y) }
        let top = if y > 58.0 { y + 8.0 } else { 62.0 };
        // what waits stands in big windows with the summary after them; the rest goes in a strip below. With nothing waiting the rest gets the big windows.
        let rest: Vec<usize> = (0..tools().len()).filter(|i| !rows.contains(i) && self.have(*i).is_some()).chain((0..tools().len()).filter(|i| !rows.contains(i) && self.have(*i).is_none())).collect();
        let rest: Vec<usize> = rest.into_iter().filter(|i| new != Some(*i)).collect();
        let calm = rows.is_empty();
        // the banner takes room, so the windows are smaller below it and the summary is a line above them
        let (cols, gap) = if new.is_some() { (5, 16.0) } else if calm || rows.len() > 5 { (4, 20.0) } else { (3, 20.0) };
        let w = (844.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let (h, pitch) = ((w * 0.59).round(), (w * 0.59).round() + match (calm, new) { (true, None) => 54.0, (true, _) => 50.0, (_, None) => 72.0, _ => 60.0 });
        let head = match (calm, new) { (true, None) => 66.0, (_, None) => 0.0, (true, _) => banner::TALL + 68.0, _ => banner::TALL + 76.0 };
        let big = if calm { rest.len() } else { rows.len() + new.is_none() as usize }.div_ceil(cols) as f32 * pitch;
        let strip = if calm || rest.is_empty() { 0.0 } else { 54.0 + rest.len().div_ceil(7) as f32 * 92.0 };
        let all = head + big + strip + 6.0;
        let end = self.fit(&ctx, top + all, top + head, pitch);

        let (mut go, mut open) = (vec![], None);
        let view = Rect::from_min_max(pos2(0.0, top - 18.0), pos2(area.right(), end.min(area.bottom())));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(view));
        ui2.set_clip_rect(view);
        // the bar shows without the mouse over it: a long list ends between two rows, so nothing else says there is more
        let bar = &mut ui2.spacing_mut().scroll;
        (bar.dormant_handle_opacity, bar.active_handle_opacity, bar.floating_width) = (0.35, 0.5, 6.0);
        egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(&mut ui2, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(W, all + 18.0), Sense::hover());
            let (p, o) = (ui.painter().clone(), space.min + vec2(0.0, 18.0));
            let place = |n: usize| Rect::from_min_size(o + vec2(28.0 + (n % cols) as f32 * (w + gap), head + (n / cols) as f32 * pitch), vec2(w, h));
            if let Some(i) = new { self.banner(ui, i, Rect::from_min_size(o + vec2(28.0, 0.0), vec2(844.0, banner::TALL)), &mut go, &mut open) }
            if calm {
                // the line's middle and its size
                let (line, size) = if new.is_some() { (banner::TALL + 37.0, 24.0) } else { (26.0, 30.0) };
                let unknown = (0..tools().len()).any(|i| self.have(i).is_some() && self.newest(i).is_none());
                // for whoever said no, or never closes the window but quits
                if !self.stays() && self.copies.iter().any(|c| !c.is_empty()) && link(ui, o + vec2(872.0, line + 2.0), Align2::RIGHT_CENTER, "Tell me about updates", font("g5", 14.0), DIM, true).clicked() { self.ask_stay() }
                p.text(o + vec2(28.0, line), Align2::LEFT_CENTER, if self.copies.iter().all(|c| c.is_empty()) { "Nothing installed yet" } else if unknown || self.trouble.is_some() { "Couldn't check for updates" } else { "Everything is up to date" }, font("g7", size), INK);
                for (n, &i) in rest.iter().enumerate() { self.quiet(ui, i, place(n), &mut go, &mut open) }
                return;
            }
            // all the light first, so no window stands in another one's glow
            let hits: Vec<Response> = rows.iter().enumerate().map(|(n, &i)| {
                let hit = ui.interact(Rect::from_min_size(place(n).min, vec2(w, h + if new.is_some() { 44.0 } else { 48.0 })), Id::unique(("window", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("What's new in {}", tools()[i].name)));
                glow(&p, place(n), hex(tools()[i].glow), ((if hit.hovered() { 200.0 } else { 135.0 }) * self.lit(i)) as u8);
                hit
            }).collect();
            for (n, (&i, hit)) in rows.iter().zip(hits).enumerate() {
                if new.is_some() { self.waits_small(ui, i, place(n), hit.hovered(), &mut go) } else { self.waits(ui, i, place(n), hit.hovered(), cols == 4, &mut go) }
                if hit.clicked() { open = Some(i) }
            }
            if new.is_some() { self.tally(ui, Rect::from_min_size(o + vec2(28.0, banner::TALL + 16.0), vec2(844.0, 46.0)), &todo, &mut go) } else { self.summary(ui, place(rows.len()), &todo, &mut go) }
            if rest.is_empty() { return }
            let y = o.y + head + big + 2.0;
            p.hline(28.0..=872.0, y, Stroke::new(1.0, LINE));
            let here = rest.iter().filter(|i| self.have(**i).is_some()).count();
            if here > 0 { p.text(pos2(28.0, y + 24.0), Align2::LEFT_CENTER, "Up to date", font("g5", 13.0), DIM); }
            if here < rest.len() && here < 7 { p.text(pos2(28.0 + here as f32 * 122.6, y + 24.0), Align2::LEFT_CENTER, "Not installed", font("g5", 13.0), DIM); }
            for (n, &i) in rest.iter().enumerate() { self.quiet(ui, i, Rect::from_min_size(pos2(28.0 + (n % 7) as f32 * 122.6, y + 44.0 + (n / 7) as f32 * 92.0), vec2(108.0, 46.0)), &mut go, &mut open) }
        });
        if !go.is_empty() { self.update(go, &ctx) }
        if open.is_some() { self.page = open }
    }

    /// The last place in the grid: how many, how much, and the one button for all of them.
    fn summary(&mut self, ui: &mut Ui, r: Rect, todo: &[usize], go: &mut Vec<usize>) {
        let (p, k) = (ui.painter().clone(), if r.width() < 240.0 { 0.72 } else { 1.0 });
        let line = |y: f32, a: &str, b: &str| { let t = p.text(pos2(r.left(), r.top() + y * k), Align2::LEFT_CENTER, a, font("g5", 16.0), INK); p.text(pos2(t.max.x + if a.is_empty() { 0.0 } else { 6.0 }, t.center().y), Align2::LEFT_CENTER, b, font("g5", 16.0), DIM); };
        let number = |s: String| { p.text(pos2(r.left() - 4.0 * k, r.top() + 42.0 * k), Align2::LEFT_CENTER, s, font("g7", 92.0 * k), INK); };
        let b = Rect::from_min_size(pos2(r.left(), r.top() + 136.0 * k), vec2(r.width(), 46.0));
        if self.password {
            p.text(pos2(r.left(), r.top() + 42.0 * k), Align2::LEFT_CENTER, "Installing", font("g7", 34.0), INK);
            line(84.0, "", "macOS asks for your"); line(106.0, "", "password once");
        } else if self.running {
            let now = self.jobs.iter().filter(|i| matches!(self.steps.get(i), Some(Step::Ready | Step::Loading(_) | Step::Failed(_)))).count().max(1);
            number(now.to_string());
            line(105.0, &format!("of {},", self.jobs.len()), &self.jobs.iter().find_map(|i| match self.steps.get(i) { Some(Step::Loading(n)) => Some(format!("{} of {} MB", mb(*n), mb(self.size(&[*i])))), _ => None }).unwrap_or_else(|| "almost there".into()));
            // an install that has begun is not cut off
            let more = self.jobs.iter().any(|i| matches!(self.steps.get(i), Some(Step::Waiting | Step::Loading(_) | Step::Ready)));
            if more && button(ui, b, "Stop", false, 16.0, Id::unique("stop")).clicked() { self.stop.store(true, Relaxed) }
        } else if todo.is_empty() {
            tick(&p, pos2(r.left() + 30.0 * k, r.top() + 44.0 * k), 6.0 * k, INK);
            line(105.0, "Everything is up to date", "");
        } else {
            number(todo.len().to_string());
            line(105.0, if todo.len() == 1 { "update," } else { "updates," }, &format!("{} MB", mb(self.size(todo))));
            if button(ui, b, if todo.len() == 1 { "Update" } else { "Update all" }, true, 16.0, Id::unique("all")).clicked() { *go = todo.to_vec() }
        }
    }

    /// A plugin with an update: its window, lit, with the versions and the button under it.
    fn waits(&mut self, ui: &mut Ui, i: usize, r: Rect, over: bool, small: bool, go: &mut Vec<usize>) {
        let (p, t) = (ui.painter().clone(), self.picture_of(ui.ctx(), i));
        window(&p, &t, r, 8.0, self.lit(i));
        let step = self.steps.get(&i);
        let Some(new) = self.newest(i) else { return };
        let (y, right, light) = (r.bottom() + 26.0, r.right(), hex(tools()[i].glow));
        let say = |s: &str, c: Color32| p.text(pos2(right, y), Align2::RIGHT_CENTER, s, font("g5", 13.0), c).left();
        let left = match step {
            Some(Step::Done) => { let x = say("Updated", light); tick(&p, pos2(x - 13.0, y), 1.0, light); x - 22.0 }
            Some(Step::Loading(n)) => say(&format!("{:.0} %", *n as f32 / self.size(&[i]).max(1) as f32 * 100.0), INK),
            Some(Step::Ready) => say("Downloaded", DIM),
            Some(Step::Installing) => say("Installing…", INK),
            Some(Step::Waiting) if self.running => say("Waiting", DIM),
            _ if self.running => right,
            s => {
                let (s, w) = if matches!(s, Some(Step::Failed(_))) { ("Try again", 88.0) } else { ("Update", if small { 68.0 } else { 78.0 }) };
                let b = Rect::from_min_size(pos2(right - w, y - 16.0), vec2(w, 32.0));
                if button(ui, b, s, over, 13.0, Id::unique(("update", i))).clicked() { *go = vec![i] }
                b.left()
            }
        };
        let room = left - r.left() - 8.0;
        p.galley(pos2(r.left(), y - 19.0), elide(&p, tools()[i].name, font("g7", if small { 14.5 } else { 16.0 }), INK, room), INK);
        if let Some(Step::Failed(e)) = step {
            let g = elide(&p, e, font("g5", 13.0), RED, room);
            let at = Rect::from_min_size(pos2(r.left(), y + 2.0), g.size());
            p.galley(at.min, g, RED);
            ui.interact(at, Id::unique(("why", i)), Sense::hover()).on_hover_text(e);
        } else { versions(&p, pos2(r.left(), y + 11.0), if step == Some(&Step::Done) { None } else { self.have(i) }, &new.version, ("g5", "g7"), 13.0, DIM, light) }
    }

    /// A plugin with nothing to do: a small window, its name and version, or Get when it isn't installed.
    fn quiet(&mut self, ui: &mut Ui, i: usize, r: Rect, go: &mut Vec<usize>, open: &mut Option<usize>) {
        let p = ui.painter().clone();
        let hit = ui.interact(Rect::from_min_size(r.min, r.size() + vec2(0.0, 22.0)), Id::unique(("quiet", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tools()[i].name));
        let t = self.picture_of(ui.ctx(), i);
        if hit.hovered() { glow(&p, r, hex(tools()[i].glow), 100) }
        window(&p, &t, r, 5.0, 1.0);
        if !hit.hovered() && !self.waiting().is_empty() { p.rect_filled(r, 5.0, ROOM.gamma_multiply(0.22)); }
        let at = |y: f32| pos2(r.left(), r.bottom() + y);
        p.text(at(14.0), Align2::LEFT_CENTER, tools()[i].name, font("g7", 13.0), INK);
        match (self.have(i), self.newest(i)) {
            (Some(h), Some(new)) if self.behind(i) => { p.text(at(31.0), Align2::LEFT_CENTER, format!("{h}, {} skipped", new.version), font("g5", 12.5), DIM); }
            (Some(h), _) => { p.text(at(31.0), Align2::LEFT_CENTER, h, font("g5", 12.5), DIM); }
            (None, Some(new)) => if link(ui, at(31.0), Align2::LEFT_CENTER, &format!("Get {}", new.version), font("g5", 12.5), INK, true).clicked() { *go = vec![i] },
            _ => {}
        }
        if hit.clicked() { *open = Some(i) }
    }

    /// While the app updates itself: its mark fills with light like the plugins' windows do.
    fn own_page(&mut self, ui: &mut Ui, area: Rect) {
        let (p, light) = (ui.painter().clone(), hex(catalog::ME.glow));
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        let Some(new) = self.own.clone() else { return };
        let all = new.file.as_ref().map_or(1, |f| f.size).max(1);
        let u = if let Mine::Loading(n) = self.mine { n as f32 / all as f32 } else { 1.0 };
        let mid = pos2(area.center().x, area.center().y - 78.0);
        let r = Rect::from_center_size(mid, vec2(190.0, 190.0));
        glow(&p, r, light, (110.0 * u) as u8);
        let line = |p: &egui::Painter, c: Color32| { p.add(Shape::closed_line(self.mark.iter().map(|q| r.min + (vec2(q.x, q.y) - vec2(6.0, 6.0)) * (190.0 / 52.0)).collect(), Stroke::new(8.0, c))); };
        line(&p, EDGE);
        let lit = r.expand(6.0);
        line(&p.with_clip_rect(Rect::from_min_size(lit.min, vec2(lit.width() * u.min(1.0), lit.height()))), light);
        p.text(pos2(mid.x, r.bottom() + 44.0), Align2::CENTER_CENTER, "Updating this app", font("g7", 30.0), INK);
        let wide = |s: &str, f: &str| p.layout_no_wrap(s.into(), font(f, 16.0), INK).size().x;
        versions(&p, pos2(mid.x - (wide(own::VERSION, "g5") + 16.0 * 1.82 + wide(&new.version, "g7")) / 2.0, r.bottom() + 80.0), Some(own::VERSION), &new.version, ("g5", "g7"), 16.0, DIM, light);
        let y = r.bottom() + 108.0;
        if let Mine::Loading(n) = self.mine {
            p.text(pos2(mid.x, y), Align2::CENTER_CENTER, format!("{} of {} MB", mb(n), mb(all)), font("g5", 16.0), DIM);
            if button(ui, Rect::from_center_size(pos2(mid.x, y + 48.0), vec2(140.0, 46.0)), "Stop", false, 16.0, Id::unique("stop own")).clicked() { self.stop.store(true, Relaxed) }
        } else { p.text(pos2(mid.x, y), Align2::CENTER_CENTER, "It opens again in a moment", font("g5", 16.0), DIM); }
    }

    fn whats_new(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let ctx = ui.ctx().clone();
        let (t, p, light) = (&tools()[i], ui.painter().clone(), hex(tools()[i].glow));
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        let mut line = self.waiting();
        if !line.contains(&i) { line.clear() }
        let place = line.iter().position(|x| *x == i);
        if let Some(n) = place { p.text(pos2(872.0, BAR), Align2::RIGHT_CENTER, format!("{} of {}", n + 1, line.len()), font("g5", 13.0), DIM); }
        chevron(&p, pos2(106.0, BAR), INK);
        if link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, if self.talk.show { "Messages" } else { "All plugins" }, font("g7", 13.0), INK, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.page = None }
        if let Some(n) = place { for (k, d) in [(egui::Key::ArrowRight, 1), (egui::Key::ArrowLeft, line.len() - 1)] { if ctx.input(|i| i.key_pressed(k)) { self.page = Some(line[(n + d) % line.len()]) } } }

        // a taller window gives the picture and the notes more room; the buttons stay at the bottom
        // the row of the others needs the room below, so the line about problems goes between it and the buttons
        let more = (area.height() - LOW).max(0.0) - if line.len() > 1 { 16.0 } else { 0.0 };
        let tex = self.picture_of(&ctx, i);
        let s = tex.size_vec2();
        let shot = Rect::from_min_size(pos2(28.0, 82.0), s * (560.0 / s.x).min((336.0 + more) / s.y));
        let u = self.lit(i);
        glow(&p, shot, light, (150.0 * u) as u8);
        window(&p, &tex, shot, 9.0, u);

        let step = self.steps.get(&i).cloned();
        let done = step == Some(Step::Done);
        let wide = p.layout_no_wrap(t.name.into(), font("g7", 40.0), INK).size().x;
        p.text(pos2(615.0, 98.0), Align2::LEFT_CENTER, t.name, font("g7", 40.0 * (256.0 / wide).min(1.0)), INK);
        let have = self.was.get(&i).filter(|_| done || self.running).cloned().or(self.have(i).map(str::to_string));
        let Some(new) = self.newest(i).cloned() else { return };
        versions(&p, pos2(616.0, 134.0), have.as_deref().filter(|h| cmp(h, &new.version).is_lt()), &new.version, ("g5", "g7"), 16.0, DIM, light);
        // everything since the installed version; the newest release's notes when there is nothing to catch up on
        let since: Vec<Release> = self.out[i].iter().filter(|r| match &have { Some(h) if cmp(h, &new.version).is_lt() => cmp(&r.version, h).is_gt(), _ => r.version == new.version }).cloned().collect();
        let nr = Rect::from_min_max(pos2(616.0, 152.0), pos2(880.0, 450.0 + more));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(nr));
        ui2.set_clip_rect(nr);
        egui::ScrollArea::vertical().id_salt(("notes", i)).auto_shrink(false).show(&mut ui2, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let para = |ui: &mut Ui, s: String, c: Color32| { ui.add_space(9.0); let mut j = egui::text::LayoutJob::simple(s, font("g5", 14.0), c, 252.0); for s in &mut j.sections { s.format.line_height = Some(20.5) } ui.label(j); };
            if self.old_copy(i) && !done { para(ui, format!("An old copy, {}, is installed beside {}. This removes it.", self.have(i).unwrap_or(""), new.version), light) }
            for (n, r) in since.iter().enumerate() {
                if since.len() > 1 { ui.add_space(if n == 0 { 10.0 } else { 20.0 }); ui.label(egui::RichText::new(format!("{} · {}", r.version, day(&r.date))).font(font("g7", 13.0)).color(DIM)); }
                for l in notes::lines(&r.notes) { para(ui, l.text, INK) }
            }
            ui.add_space(16.0);
        });
        p.add(fade(Rect::from_min_max(pos2(610.0, 430.0 + more), pos2(880.0, 451.0 + more)), ROOM));

        // the one thing to do here
        let mut b = Rect::from_min_size(pos2(28.0, 464.0 + more), vec2(844.0, 46.0));
        // and the manual, always at the right end; it is the light one when there is nothing to install
        if self.books.contains_key(t.slug) {
            let w = p.layout_no_wrap("Read the manual".into(), font("g7", 15.0), INK).size().x + 48.0;
            let idle = !self.running && self.have(i).is_some() && !self.behind(i);
            if button(ui, Rect::from_min_max(pos2(b.right() - w, b.top()), b.max), "Read the manual", idle, 15.0, Id::unique("manual")).clicked() { self.open_book(&ctx, i) }
            b.max.x -= w + 12.0;
        }
        let say = |s: String| { p.rect_stroke(b, 10.0, Stroke::new(1.5, LINE), StrokeKind::Inside); let g = elide(&p, &s, font("g5", 15.0), INK, b.width() - 40.0); p.galley(b.center() - g.size() / 2.0, g, INK); };
        match step {
            Some(Step::Loading(n)) => {
                let all = self.size(&[i]).max(1);
                p.rect_filled(b, 10.0, LINE);
                let cut = Rect::from_min_size(b.min, vec2(b.width() * (n as f32 / all as f32).clamp(0.0, 1.0), 46.0));
                p.with_clip_rect(cut).rect_filled(b, 10.0, light);
                let s = format!("{} of {} MB", mb(n), mb(all));
                for (r, c) in [(Rect::from_min_max(pos2(cut.right(), b.top()), b.max), INK), (cut, ROOM)] { p.with_clip_rect(r).text(pos2(b.left() + 22.0, b.center().y), Align2::LEFT_CENTER, &s, font("g7", 15.0), c); }
                if link(ui, pos2(b.right() - 22.0, b.center().y), Align2::RIGHT_CENTER, "Stop", font("g7", 15.0), if cut.width() > b.width() - 44.0 { ROOM } else { INK }, false).clicked() { self.stop.store(true, Relaxed) }
            }
            Some(Step::Done) => say(self.note.clone().unwrap_or_else(|| format!("{} is installed", new.version))),
            Some(Step::Ready) => say(if self.jobs.len() > 1 { "Downloaded, waiting for the others" } else { "Downloaded" }.into()),
            Some(Step::Installing) => say("Installing. macOS asks for your password once".into()),
            Some(Step::Waiting) if self.running => say("Waiting for its turn".into()),
            _ if self.running => say("Another update is running".into()),
            _ if self.have(i).is_some() && !self.behind(i) => say(format!("{} is the newest version", new.version)),
            s => {
                let (todo, get) = (self.todo(), self.have(i).is_none());
                let mut x = b.left();
                let mut next = |ui: &mut Ui, s: &str, light: bool, right: bool| { let w = p.layout_no_wrap(s.into(), font("g7", 15.0), INK).size().x + 48.0; let r = Rect::from_min_size(pos2(if right { b.right() - w } else { x }, b.top()), vec2(w, 46.0)); x += w + 12.0; button(ui, r, s, light, 15.0, Id::unique(("do", s))).clicked() };
                if next(ui, &(if matches!(s, Some(Step::Failed(_))) { format!("Try {} again", t.name) } else { format!("{} {} · {} MB", if get { "Get" } else { "Update" }, t.name, mb(self.size(&[i]))) }), true, false) { self.update(vec![i], &ctx) }
                if !get && !self.skipped(i) && next(ui, "Skip this one", false, false) {
                    self.skip.insert(t.slug.into(), new.version.clone()); self.steps.remove(&i); self.save();
                    self.page = place.and_then(|n| line.get(n + 1).or(n.checked_sub(1).and_then(|n| line.get(n)))).copied();
                }
                if todo.len() > 1 && todo.contains(&i) && next(ui, &format!("Update all {}", todo.len()), false, true) { self.update(todo, &ctx) }
                if let Some(Step::Failed(e)) = s { p.text(pos2(b.left(), b.bottom() + 14.0), Align2::LEFT_CENTER, e, font("g5", 13.0), RED); }
            }
        }
        // something wrong, or missing
        let (q, a, b2) = ("Something wrong with", "Report a problem", "Ask for something");
        let low = matches!(self.steps.get(&i), Some(Step::Failed(_)));
        let go = if line.len() > 1 {
            let y = b.bottom() + if low { 31.0 } else { 23.0 };
            let x = p.text(pos2(28.0, y), Align2::LEFT_CENTER, format!("{q} {}, or missing?", t.name), font("g7", 13.5), INK).right() + 16.0;
            let r = link(ui, pos2(x, y), Align2::LEFT_CENTER, a, font("g5", 13.5), INK, true);
            (r.clicked(), link(ui, pos2(r.rect.right() + 10.0, y), Align2::LEFT_CENTER, b2, font("g5", 13.5), INK, true).clicked())
        } else {
            let y = b.bottom() + if low { 57.0 } else { 49.0 };
            p.text(pos2(28.0, y), Align2::LEFT_CENTER, format!("{q} {}, or missing?", t.name), font("g7", 17.0), INK);
            let r = link(ui, pos2(28.0, y + 29.0), Align2::LEFT_CENTER, a, font("g5", 15.0), INK, true);
            (r.clicked(), link(ui, pos2(r.rect.right() + 16.0, y + 29.0), Align2::LEFT_CENTER, b2, font("g5", 15.0), INK, true).clicked())
        };
        if go.0 || go.1 { self.write_to(&ctx, Some(i), go.1); return }
        // the others, five at a time
        if line.len() > 1 {
            let from = place.unwrap_or(0).saturating_sub(2).min(line.len().saturating_sub(5));
            for (n, &o) in line.iter().skip(from).take(5).enumerate() {
                let r = Rect::from_min_size(pos2(28.0 + n as f32 * 171.5, 556.0 + more), vec2(158.0, 93.0));
                let hit = ui.interact(r, Id::unique(("tab", o)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tools()[o].name));
                let on = o == i || hit.hovered();
                if o == i { glow(&p, r, hex(tools()[o].glow), (100.0 * self.lit(o)) as u8) }
                let (t, u) = (self.picture_of(&ctx, o), if on || self.steps.contains_key(&o) { self.lit(o) } else { 0.0 });
                window(&p, &t, r, 6.0, u);
                let c = if on { INK } else { DIM };
                let t = p.text(pos2(r.left(), r.bottom() + 15.0), Align2::LEFT_CENTER, tools()[o].name, font("g5", 13.0), c);
                if self.steps.get(&o) == Some(&Step::Done) { tick(&p, pos2(t.right() + 14.0, t.center().y), 0.85, hex(tools()[o].glow)) }
                if hit.clicked() { self.page = Some(o) }
            }
        }
    }
}

fn day(d: &str) -> String {
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let v: Vec<usize> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    if v.len() == 3 && (1..=12).contains(&v[1]) { format!("{} {}", v[2], m[v[1] - 1]) } else { d.into() }
}
fn fade(r: Rect, c: Color32) -> egui::Mesh {
    let mut m = egui::Mesh::default();
    for (q, c) in [(r.left_top(), Color32::TRANSPARENT), (r.right_top(), Color32::TRANSPARENT), (r.right_bottom(), c), (r.left_bottom(), c)] { m.colored_vertex(q, c) }
    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3); m
}
fn elide(p: &egui::Painter, s: &str, f: FontId, c: Color32, w: f32) -> Arc<egui::Galley> {
    let mut j = egui::text::LayoutJob::simple_singleline(s.into(), f, c);
    j.wrap = egui::text::TextWrapping { max_width: w, max_rows: 1, break_anywhere: false, overflow_character: Some('…') };
    p.layout_job(j)
}
fn versions(p: &egui::Painter, at: Pos2, from: Option<&str>, to: &str, fam: (&str, &str), size: f32, dim: Color32, ink: Color32) {
    let mut x = at.x;
    if let Some(f) = from {
        x = p.text(at, Align2::LEFT_CENTER, f, font(fam.0, size), dim).max.x + size * 0.55;
        let (y, l, h) = (at.y + 0.5, size * 0.72, size * 0.23);
        let s = Stroke::new(size * 0.095, dim);
        p.line_segment([pos2(x, y), pos2(x + l, y)], s);
        p.add(Shape::line(vec![pos2(x + l - h, y - h), pos2(x + l, y), pos2(x + l - h, y + h)], s));
        x += l + size * 0.55;
    }
    p.text(pos2(x, at.y), Align2::LEFT_CENTER, to, font(fam.1, size), ink);
}
fn tick(p: &egui::Painter, c: Pos2, k: f32, col: Color32) { p.add(Shape::line(vec![c + vec2(-5.0, 0.5) * k, c + vec2(-1.4, 4.0) * k, c + vec2(5.0, -3.5) * k], Stroke::new(2.0 * k, col))); }
fn chevron(p: &egui::Painter, c: Pos2, col: Color32) { p.add(Shape::line(vec![c + vec2(2.5, -4.5), c + vec2(-2.0, 0.0), c + vec2(2.5, 4.5)], Stroke::new(1.8, col))); }
fn link(ui: &mut Ui, at: Pos2, a: Align2, s: &str, f: FontId, c: Color32, line: bool) -> Response {
    let g = ui.painter().layout_no_wrap(s.into(), f, c);
    let r = a.anchor_size(at, g.size());
    let hit = ui.interact(r.expand(6.0), Id::unique(("link", s, at.x as i32, at.y as i32)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
    if line || hit.hovered() { ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, c)); }
    ui.painter().galley(r.min, g, c);
    hit
}
/// Light = the thing to do here; the others are outlines.
fn button(ui: &mut Ui, r: Rect, s: &str, light: bool, size: f32, id: Id) -> Response {
    let hit = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
    let (p, round) = (ui.painter(), if r.height() > 40.0 { 10.0 } else { 8.0 });
    if light { p.rect_filled(r, round, if hit.hovered() { Color32::WHITE } else { INK }); } else { p.rect(r, round, if hit.hovered() { hex(0x2b2723) } else { ROOM }, Stroke::new(1.5, EDGE), StrokeKind::Inside); }
    p.text(r.center(), Align2::CENTER_CENTER, s, font("g7", size), if light { ROOM } else { INK });
    hit
}
/// The light a plugin's window throws into the room.
fn glow(p: &egui::Painter, r: Rect, c: Color32, a: u8) {
    let (mid, rad) = (r.center_top() + vec2(0.0, r.height() * 0.61), r.size() * vec2(0.62, 0.71));
    let mut m = egui::Mesh::default();
    m.colored_vertex(mid, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a));
    for k in 0..=64u32 { let (s, c) = (k as f32 / 64.0 * std::f32::consts::TAU).sin_cos(); m.colored_vertex(mid + vec2(c, s) * rad, Color32::TRANSPARENT); if k > 0 { m.add_triangle(0, k, k + 1) } }
    p.add(m);
}
/// A plugin's window: lit up to `u` from the left, the rest is dark.
fn window(p: &egui::Painter, t: &TextureHandle, r: Rect, round: f32, u: f32) {
    // the picture keeps its shape; what doesn't fit is cut at the bottom
    let s = t.size_vec2();
    let uv = Rect::from_min_max(pos2(0.0, 0.0), if s.y / s.x > r.height() / r.width() { pos2(1.0, r.height() / r.width() * s.x / s.y) } else { pos2(r.width() / r.height() * s.y / s.x, 1.0) });
    let pic = |p: &egui::Painter, k: f32| { p.add(egui::epaint::RectShape::filled(r, round, Color32::from_gray((255.0 * k) as u8)).with_texture(t.id(), uv)); };
    if u < 1.0 { pic(p, 0.3) }
    if u > 0.0 { pic(&p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.left() + r.width() * u.min(1.0), r.bottom())).intersect(p.clip_rect())), 1.0) }
    p.rect_stroke(r, round, Stroke::new(1.0, Color32::from_white_alpha(22)), StrokeKind::Inside);
}

impl eframe::App for App {
    /// Runs before every picture of the window, and also while there is none because it is hidden.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // test input that also works while there is no window
        if self.at.test && let Ok(c) = std::fs::read_to_string(self.at.root.join("press")) { let _ = std::fs::remove_file(self.at.root.join("press")); let _ = std::fs::write(self.at.root.join("pressed"), mac::press(c.trim())); }
        for c in mac::take() { self.picked(ctx, c) }
        self.events(ctx);
        self.stay_tick(ctx);
        mac::ask_before_quit(self.shot.is_none() && self.would_ask());
        if ctx.input(|i| i.viewport().close_requested()) && self.shot.is_none() && !self.may_close() { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose) }
        // started with the Mac: the window is there once it was drawn, and goes before anybody saw it
        if self.quiet && self.frame > 1 { self.quiet = false; mac::away(); mac::unseen(false) }
        if self.quiet { ctx.request_repaint() }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        tall_bar(_frame);
        let ctx = ui.ctx().clone();
        self.frame += 1;
        let area = ctx.content_rect();
        // the window is up: an update of the app itself has worked
        if self.frame == 3 && let Some(n) = own::started(&self.at) { self.note = Some(n) }
        if self.busy() { self.own_page(ui, area) } else if let Some(o) = self.open.take() { self.booklet(ui, area, o) } else if self.stay.asking { self.stay_page(ui, area) } else if self.zoomed(ui, area) {} else if self.talk.report { self.crash_page(ui, area) } else { match self.page { Some(i) => self.whats_new(ui, area, i), None if self.talk.show => self.letters(ui, area), None if self.manuals => self.covers(ui, area), None => self.list(ui, area) } }
        if self.running || self.busy() || self.frame < 4 { ctx.request_repaint_after(std::time::Duration::from_millis(100)) }
        if self.shot.is_some() || !self.script.is_empty() { ctx.request_repaint_after(std::time::Duration::from_millis(16)) }
        // test picture
        if let Some((p, n)) = &self.shot && n.contains(&self.frame) {
            let (p, c2, last) = (p.join(format!("{}.png", self.frame)), ctx.clone(), n.last() == Some(&self.frame));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |im| {
                let px: Vec<u8> = im.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
                let _ = image::save_buffer(&p, &px, im.size[0] as u32, im.size[1] as u32, image::ColorType::Rgb8);
                if last { c2.send_viewport_cmd(egui::ViewportCommand::Close) }
                c2.request_repaint();
            })));
        }
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let f = self.frame;
        self.script.retain(|(n, e)| { if *n <= f { raw.events.push(e.clone()) } *n > f });
        // pictures that are pasted or dropped on a message
        let to = self.slot();
        self.talk.over = to.is_some() && !raw.hovered_files.is_empty();
        let mut files: Vec<PathBuf> = std::mem::take(&mut raw.dropped_files).iter().map(|f| f.path().to_path_buf()).collect();
        let Some(to) = to else { return };
        let mut pasted = vec![];
        raw.events.retain(|e| match e {
            egui::Event::PasteImage(i) => { pasted.push(i.clone()); false }
            egui::Event::Paste(_) => { let v = mac::copied(); let none = v.is_empty(); files.extend(v); none }
            _ => true,
        });
        for i in pasted { self.add_pixels(ctx, &to, i) }
        self.add_files(ctx, &to, files);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.stop.store(true, Relaxed); self.talk.keep_draft(&self.at) }
}

/// Test input: "FRAME click X Y; FRAME move X Y; FRAME down X Y; FRAME up X Y; FRAME text some words; FRAME paste PICTURE; FRAME swipe DX; FRAME right; FRAME esc; FRAME enter".
fn script(s: &str) -> Vec<(u32, egui::Event)> {
    let mut v = vec![];
    for l in s.split(';') {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(f), n) = (w.first().and_then(|x| x.parse::<u32>().ok()), |i: usize| w.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0)) else { continue };
        match w.get(1) {
            Some(&"click") => { let at = pos2(n(2), n(3)); let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }; v.extend([(f, egui::Event::PointerMoved(at)), (f + 2, b(true)), (f + 4, b(false))]) }
            Some(w0 @ &("down" | "up")) => { let at = pos2(n(2), n(3)); v.extend([(f, egui::Event::PointerMoved(at)), (f, egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: *w0 == "down", modifiers: Default::default() })]) }
            Some(&"swipe") => for k in 0..6 { v.push((f + k, egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(n(2) / 6.0, 0.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() })) },
            Some(&"text") => v.push((f, egui::Event::Text(w[2..].join(" ")))),
            Some(&"enter") => for p in [true, false] { v.push((f + !p as u32, egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: p, repeat: false, modifiers: Default::default() })) },
            Some(&"esc") => for p in [true, false] { v.push((f + !p as u32, egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: p, repeat: false, modifiers: Default::default() })) },
            Some(&"paste") => if let Ok(i) = image::open(w[2..].join(" ")) { let i = i.to_rgba8(); v.push((f, egui::Event::PasteImage(Arc::new(egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))))) },
            Some(&"move") => v.push((f, egui::Event::PointerMoved(pos2(n(2), n(3))))),
            Some(&"right") => for p in [true, false] { v.push((f + !p as u32, egui::Event::Key { key: egui::Key::ArrowRight, physical_key: None, pressed: p, repeat: false, modifiers: Default::default() })) },
            _ => {}
        }
    }
    v
}

fn main() -> eframe::Result {
    // the copy that updates to this one asks first (install::answers)
    if std::env::args().nth(1).as_deref() == Some("--version") { println!("{}", own::VERSION); return Ok(()) }
    // an empty icon keeps the app's own in the Dock; without it eframe puts egui's there
    let vp = egui::ViewportBuilder::default().with_title("SpaceKidLabs").with_icon(egui::IconData::default()).with_inner_size([W, last_height(&Places::new())]).with_resizable(false).with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    // with the Mac: only the menu bar. When nobody wants it there any more, there is nothing to do.
    let quiet = std::env::args().any(|a| a == "--background");
    if quiet && !stay::wanted(&Places::new()) { return Ok(()) }
    let mut how = eframe::NativeOptions { viewport: vp, ..Default::default() };
    if quiet { use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS}; how.event_loop_builder = Some(Box::new(|b| { b.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false); })) }
    eframe::run_native("SpaceKidLabs", how, Box::new(move |cc| { let mut a = App::new(cc); if quiet { a.quiet = true; mac::unseen(true) } Ok(Box::new(a)) }))
}
