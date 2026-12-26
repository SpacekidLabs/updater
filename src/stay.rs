//! The app in the menu bar, for people who want to hear about updates while its window is closed: the question at the first
//! close, a look for updates once a day, the number beside the logo, and notifications for those who switch them on. The
//! owner's copy (talk.rs) stays there too, for the messages.
use super::*;
use std::time::Duration;

const DAY: u64 = 24 * 3600;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Kept { #[serde(default)] asked: bool, #[serde(default)] on: bool, #[serde(default)] notify: bool, /// The newest version of each that was there at the last look, so nobody hears of one twice.
    #[serde(default)] told: BTreeMap<String, String> }
#[derive(Default)]
pub struct Stay {
    kept: Kept,
    /// The question is on the screen, and its box is ticked.
    pub asking: bool, tick: bool,
    bar: Option<mac::Bar>, running: bool, awake: bool,
}
fn file(at: &Places) -> PathBuf { at.support().join("menubar.json") }
impl Stay { pub fn load(at: &Places) -> Self { Stay { kept: std::fs::read(file(at)).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default(), ..Default::default() } } }
/// Whether a start with the Mac has anything to do.
pub fn wanted(at: &Places) -> bool { Stay::load(at).kept.on || updater::messages::Post::inbox(at).is_some() }

impl App {
    fn keep_stay(&self) { let _ = std::fs::create_dir_all(self.at.support()).and_then(|_| std::fs::write(file(&self.at), serde_json::to_vec(&self.stay.kept).unwrap_or_default())); }
    pub fn stays(&self) -> bool { self.stay.kept.on || self.talk.owner() }
    /// Nothing to tell somebody who has no plugin yet.
    fn has_any(&self) -> bool { self.copies.iter().any(|c| !c.is_empty()) }

    /// The window's close button. Gives back whether the window may go, and the app with it.
    pub fn may_close(&mut self) -> bool {
        if self.quitting { return true }
        if self.stays() { self.stay.asking = false; mac::away(); return false }
        if !self.would_ask() { return true }
        self.ask_stay();
        false
    }
    pub fn would_ask(&self) -> bool { !self.quitting && !self.stays() && !self.stay.asking && !self.stay.kept.asked && self.has_any() }
    pub fn ask_stay(&mut self) { self.stay.asking = true; self.stay.kept.asked = true; self.keep_stay() }
    fn stay_on(&mut self) {
        (self.stay.kept.on, self.stay.kept.notify, self.stay.asking) = (true, self.stay.tick, false);
        self.keep_stay();
        if let Some(app) = own::bundle(&self.at) { mac::set_with_the_mac(&self.at.home, &app, true); if self.stay.kept.notify { mac::notifications(true) } }
    }
    fn stay_off(&mut self) {
        (self.stay.kept.on, self.stay.kept.notify, self.stay.bar) = (false, false, None);
        self.keep_stay();
        if self.talk.owner() { return }
        mac::set_with_the_mac(&self.at.home, std::path::Path::new(""), false);
        mac::menu_bar_gone();
    }
    /// The owner's key went; the menu bar may still be wanted for updates.
    pub fn owner_left(&mut self) { if self.stay.kept.on { self.stay.bar = None } else { self.stay_off() } }

    /// At the start, for a copy that was in the menu bar before.
    pub fn stay_start(&mut self) {
        if !self.stays() { return }
        if let Some(app) = own::bundle(&self.at) {
            // it may have been moved since
            if mac::with_the_mac(&self.at.home) { mac::set_with_the_mac(&self.at.home, &app, true) }
            if self.stay.kept.notify || self.talk.owner() { mac::notifications(false) }
        }
    }
    /// With every event, also while the window is hidden: the daily look, what to tell, and the menu bar.
    pub fn stay_tick(&mut self, ctx: &egui::Context) {
        if !self.stays() { return }
        mac::back();
        if !self.stay.running {
            self.stay.running = true;
            let (ctx, wait) = (ctx.clone(), if self.at.test { 1 } else { 20 });
            std::thread::spawn(move || loop { std::thread::sleep(Duration::from_secs(wait)); ctx.request_repaint() });
        }
        if self.talk.owner() && !self.stay.awake { self.stay.awake = true; mac::stay_awake() }
        let idle = self.asking == 0 && !self.running && !self.busy();
        let day = std::env::var("UPDATER_DAY").ok().filter(|_| self.at.test).and_then(|s| s.parse().ok()).unwrap_or(DAY);
        // without a connection sooner again
        let wait = if self.trouble.is_some() { day / 24 } else { day };
        if idle && self.tried.is_some_and(|t| t.elapsed().map_or(true, |e| e.as_secs() >= wait.max(1))) { self.check(ctx, false); return }
        if idle && self.scanned { self.tell_updates() }

        let v = self.todo();
        let mut names: Vec<&str> = v.iter().map(|i| tools()[*i].name).collect();
        if self.own.is_some() { names.push("this app") }
        let words = match names.len() {
            0 if self.trouble.is_some() => "Couldn't check for updates".into(),
            0 => "Everything is up to date".into(),
            1 if self.own.is_none() => format!("{} {} is out", names[0], self.newest(v[0]).map_or("", |r| &r.version)),
            1 => "An update for this app".into(),
            n => format!("{n} updates: {}{}", names[..n.min(4)].join(", "), if n > 4 { "…" } else { "" }),
        };
        let app = own::bundle(&self.at);
        let bar = mac::Bar { words, updates: names.len(), messages: self.talk.owner().then(|| self.talk.answers()), notify: self.stay.kept.notify, no_login: app.is_none() };
        if self.stay.bar.as_ref() == Some(&bar) { return }
        mac::menu_bar(&self.mark, &bar, &self.at.home, app.as_deref());
        self.stay.bar = Some(bar);
    }
    /// One notification for everything that is new since the last look.
    fn tell_updates(&mut self) {
        let mut new: Vec<(String, String, String, String)> = self.todo().into_iter().filter_map(|i| { let (t, r) = (&tools()[i], self.newest(i)?); Some((t.slug.into(), t.name.into(), r.version.clone(), first_line(&r.notes))) }).collect();
        if let Some(r) = &self.own { new.push((catalog::ME.slug.into(), "SpaceKidLabs".into(), r.version.clone(), first_line(&r.notes))) }
        new.retain(|n| self.stay.kept.told.get(&n.0) != Some(&n.2));
        if new.is_empty() { return }
        for n in &new { self.stay.kept.told.insert(n.0.clone(), n.2.clone()); }
        self.keep_stay();
        // whoever has the window in front sees them there
        if !self.stay.kept.notify || mac::front() { return }
        let (title, words) = if let [n] = &new[..] { (format!("{} {} is out", n.1, n.2), n.3.clone()) } else { (format!("{} updates", new.len()), new.iter().map(|n| format!("{} {}", n.1, n.2)).collect::<Vec<_>>().join(", ")) };
        mac::notify(None, &title, &words);
        self.note_down(&title, &words);
    }
    /// For tests, where macOS shows nothing.
    pub fn note_down(&self, title: &str, words: &str) { if self.at.test { use std::io::Write; let _ = std::fs::File::options().append(true).create(true).open(self.at.support().join("notified.txt")).and_then(|mut f| writeln!(f, "{title}: {words}")); } }

    /// Picked in the menu bar.
    pub fn picked(&mut self, ctx: &egui::Context, c: mac::Cmd) {
        match c {
            mac::Cmd::Plugins | mac::Cmd::UpdateAll => {
                self.plugins();
                if matches!(c, mac::Cmd::UpdateAll) { let v = self.todo(); if v.is_empty() { self.update_own(ctx) } else { self.update(v, ctx) } }
            }
            mac::Cmd::Notify => {
                self.stay.kept.notify ^= true;
                self.keep_stay();
                if self.stay.kept.notify && own::bundle(&self.at).is_some() { mac::notifications(true) }
            }
            mac::Cmd::Denied => {
                self.stay.kept.notify = false;
                self.keep_stay();
                self.plugins();
                self.note = Some("macOS doesn't let this app notify you. You can allow it in System Settings, under Notifications.".into());
                mac::show();
            }
            mac::Cmd::Leave => { self.stay_off(); if !mac::front() { self.quit(ctx) } }
            mac::Cmd::Quit => self.quit(ctx),
            mac::Cmd::Ask => { self.ask_stay(); ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false)); mac::show() }
            c => self.told(ctx, c),
        }
    }
    fn plugins(&mut self) { (self.page, self.open, self.manuals) = (None, None, false); self.stay.asking = false; self.talk.leave() }
    fn quit(&mut self, ctx: &egui::Context) { self.quitting = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close) }

    // ---- drawing ----
    pub fn stay_page(&mut self, ui: &mut Ui, area: Rect) {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        chevron(&p, pos2(106.0, BAR), INK);
        if link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, "All plugins", font("g7", 13.0), INK, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.stay.asking = false; return }
        p.text(pos2(28.0, 210.0), Align2::LEFT_CENTER, "Hear about updates?", font("g7", 34.0), INK);
        for (n, s) in ["The logo can stay in the menu bar when this app is closed. It looks for updates once a day", "and shows a number when there are some. It starts with the Mac, and its menu switches it off."].iter().enumerate() { p.text(pos2(28.0, 262.0 + n as f32 * 26.0), Align2::LEFT_CENTER, *s, font("g5", 17.0), INK); }
        // off unless it is ticked
        let b = Rect::from_min_size(pos2(28.0, 326.0), vec2(22.0, 22.0));
        let g = p.layout_no_wrap("Notify me too".into(), font("g5", 17.0), INK);
        let hit = ui.interact(Rect::from_min_max(b.min - vec2(6.0, 8.0), pos2(b.right() + 12.0 + g.size().x + 6.0, b.bottom() + 8.0)), Id::unique("notify"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.stay.tick, "Notify me too"));
        if self.stay.tick { p.rect_filled(b, 5.0, INK); tick(&p, b.center(), 1.2, ROOM) } else { p.rect_stroke(b, 5.0, Stroke::new(1.5, if hit.hovered() { INK } else { DIM }), StrokeKind::Inside); }
        p.galley(pos2(b.right() + 12.0, b.center().y - g.size().y / 2.0), g, INK);
        if hit.clicked() { self.stay.tick ^= true }
        if button(ui, Rect::from_min_size(pos2(28.0, 382.0), vec2(214.0, 48.0)), "Stay in the menu bar", true, 16.0, Id::unique("stay")).clicked() { self.stay_on(); mac::away() }
        if button(ui, Rect::from_min_size(pos2(256.0, 382.0), vec2(110.0, 48.0)), "No, quit", false, 16.0, Id::unique("leave")).clicked() { self.quit(&ctx) }
    }
}
fn first_line(s: &str) -> String { notes::lines(s).into_iter().next().map(|l| l.text).unwrap_or_default() }
