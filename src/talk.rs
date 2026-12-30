//! The Messages page: what was sent to SpaceKidLabs and the answers, a new message, and the report of a crash. What is sent
//! and kept is in `updater::messages`, the pictures in `updater::pictures`, what macOS wrote down about a crash in `updater::crash`.
use super::*;
use egui::text::{LayoutJob, TextWrapping};
use std::time::{Duration, Instant};
use updater::{crash::{self, Crash}, messages::{self, LONGEST, Post, Thread}, pictures::{self, MOST, Pic}};

const BUBBLE: Color32 = hex(0x2b2622);

type Say = Vec<serde_json::Value>;
/// What the site said: to this copy's own messages, and to the owner's key with what was to be said to it.
pub enum Got { Talk(Option<Vec<Thread>>, Option<String>, Option<(Result<Vec<Thread>, String>, Say)>), Pic(String, Option<Result<Pic, String>>, bool), Shown(String, bool, Option<egui::ColorImage>), Crash(Option<Crash>), Facts(String, Vec<(String, bool)>) }
/// A message that is being written. It stays while other pages are looked at.
#[derive(Default)]
struct Draft { tool: Option<&'static str>, wish: bool, text: String, program: Option<String> }
/// The new message on disk, for the next start.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Kept { tool: String, wish: bool, text: String, program: Option<String>, pics: Vec<Pic> }
fn kept(at: &Places) -> PathBuf { at.support().join("draft.json") }
/// Pictures that are being added belong to a conversation, or to this.
const NEW: &str = "new";
#[derive(Default)]
pub struct Talk {
    post: Post,
    pub show: bool,
    /// The plugin page the new message was started from.
    pub back: Option<usize>,
    open: Option<String>, writing: bool, draft: Draft, answers: HashMap<String, String>,
    busy: bool, again: bool, trouble: Option<String>, asked: Option<Instant>,
    crash: Option<Crash>, pub report: bool, doing: String,
    mac: String, programs: Vec<(String, bool)>,
    /// Everybody's messages, in the owner's copy, and what is still to be said to the site.
    inbox: Option<Post>, say: Say, fixes: HashMap<String, String>,
    /// Pictures to send, how many are being made, and what went wrong with one.
    pics: HashMap<String, Vec<Pic>>, adding: usize, remark: Option<String>, choosing: String,
    /// Files are held over the window.
    pub over: bool,
    shown: HashMap<(String, bool), Option<TextureHandle>>, zoom: Option<Pic>,
}
impl Talk {
    pub fn load(at: &Places) -> Self {
        let k: Kept = std::fs::read(kept(at)).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default();
        let mut t = Talk { post: Post::load(at), inbox: Post::inbox(at), writing: !k.text.is_empty() || !k.pics.is_empty(), ..Default::default() };
        t.draft = Draft { tool: tools().iter().map(|t| t.slug).chain([catalog::ME.slug]).find(|s| *s == k.tool), wish: k.wish, text: k.text, program: k.program };
        if !k.pics.is_empty() { t.pics.insert(NEW.into(), k.pics); }
        let used: Vec<&str> = [Some(&t.post), t.inbox.as_ref()].into_iter().flatten().flat_map(|p| &p.threads).flat_map(|t| &t.lines).flat_map(|l| &l.pictures).chain(t.pics.values().flatten()).map(|p| p.id.as_str()).collect();
        pictures::tidy(at, &used);
        t
    }
    /// A message that isn't finished outlives the app.
    pub fn keep_draft(&self, at: &Places) {
        let (d, pics) = (&self.draft, self.pics.get(NEW).cloned().unwrap_or_default());
        if d.text.trim().is_empty() && pics.is_empty() { let _ = std::fs::remove_file(kept(at)); return }
        let k = Kept { tool: d.tool.unwrap_or("").into(), wish: d.wish, text: d.text.clone(), program: d.program.clone(), pics };
        let _ = std::fs::create_dir_all(at.support()).and_then(|_| std::fs::write(kept(at), serde_json::to_vec(&k).unwrap_or_default()));
    }
    pub fn leave(&mut self) { (self.show, self.report, self.writing, self.back, self.zoom) = (false, false, false, None, None) }
    pub fn owner(&self) -> bool { self.inbox.is_some() }
    fn all(&self) -> &Post { self.inbox.as_ref().unwrap_or(&self.post) }
    pub fn seen(&self) -> u64 { self.post.crashes }
    /// The number beside "Messages": answers nobody has looked at, for the owner what waits for one.
    pub fn answers(&self) -> usize { match &self.inbox { Some(i) => i.threads.iter().filter(|t| t.waiting).count(), None => self.post.threads.iter().filter(|t| t.new_answer()).count() } }
}
fn by_slug(slug: &str) -> Option<usize> { tools().iter().position(|t| t.slug == slug) }

/// A text field in this window's look. `lines` = more than one; its edge is light while it is written in.
fn field(ui: &mut Ui, r: Rect, text: &mut String, hint: &str, size: f32, name: &str, enter_sends: bool) -> Response {
    let id = Id::unique(("field", name));
    let on = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_stroke(r, 10.0, Stroke::new(1.5, if on { INK } else { EDGE }), StrokeKind::Inside);
    let side = if r.height() > 60.0 && !enter_sends { 18.0 } else { 16.0 };
    let inner = r.shrink2(vec2(side, if r.height() > 60.0 { 13.0 } else { (r.height() - size * 1.35) / 2.0 }));
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    ui2.set_clip_rect(inner.expand(2.0));
    let v = ui2.visuals_mut();
    (v.text_cursor.stroke, v.selection.bg_fill, v.selection.stroke) = (Stroke::new(2.0, INK), hex(0x5b5147), Stroke::new(1.0, INK));
    let hit = egui::ScrollArea::vertical().id_salt(name).auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut ui2, |ui| {
        let mut e = egui::TextEdit::multiline(text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(font("g5", size)).text_color(INK).desired_width(inner.width()).desired_rows(1).char_limit(LONGEST)
            .hint_text(egui::RichText::new(hint).font(font("g5", size)).color(DIM));
        if enter_sends { e = e.return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)) }
        ui.add(e)
    }).inner;
    // the whole box is the field, not only its first line
    if ui.interact(r, Id::unique(("box", name)), Sense::click()).on_hover_cursor(CursorIcon::Text).clicked() && !hit.has_focus() { hit.request_focus() }
    hit
}
fn wrapped(p: &egui::Painter, s: &str, f: FontId, line: f32, c: Color32, w: f32, rows: usize) -> Arc<egui::Galley> {
    let mut j = LayoutJob::simple(s.into(), f, c, w);
    for s in &mut j.sections { s.format.line_height = Some(line) }
    // a long word without a space breaks anywhere rather than leaving the bubble
    j.wrap = TextWrapping { max_width: w, max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    p.layout_job(j)
}
/// One row of what goes with a crash. All of it is shown: the last row can be longer than its line, and has room below and
/// to the right.
fn fact(p: &egui::Painter, s: &str, last: bool) -> Arc<egui::Galley> { let (w, rows) = if last { (748.0, usize::MAX) } else { (416.0, 1) }; wrapped(p, s, font("g5", 14.5), 20.0, INK, w, rows) }

impl App {
    // ---- the site and this Mac ----
    /// Sends what waits and asks for answers. Somebody who never wrote is never asked about.
    pub fn talk(&mut self, ctx: &egui::Context) {
        if self.talk.post.key.is_empty() && !self.talk.owner() { return }
        if self.talk.busy { self.talk.again = true; return }
        (self.talk.busy, self.talk.asked) = (true, Some(Instant::now()));
        let (at, tx, ctx, key, v) = (self.at.clone(), self.tx.clone(), ctx.clone(), self.talk.post.key.clone(), self.talk.post.unsent());
        let own = self.talk.inbox.as_ref().map(|i| (i.key.clone(), i.unsent(), std::mem::take(&mut self.talk.say)));
        std::thread::spawn(move || {
            // the owner's own reports go the way everybody's do, and come back with the others
            let (t, e) = if own.is_some() && v.is_empty() { (None, None) } else { messages::talk(&at, &key, &v) };
            let own = own.map(|(k, v, say)| (messages::inbox(&at, &k, &v, &say), say));
            let _ = tx.send(Ev::Talk(Got::Talk(t, e, own)));
            ctx.request_repaint()
        });
    }
    /// A key from /dev was pasted: this copy shows everybody's messages from now on, if the site knows the key.
    fn become_owner(&mut self, ctx: &egui::Context, key: &str) {
        let old = self.talk.inbox.take().unwrap_or_default();
        self.talk.inbox = Some(Post { key: key.into(), owner: true, ..old });
        (self.talk.writing, self.talk.back, self.talk.trouble, self.talk.remark) = (false, None, None, None);
        self.talk(ctx);
    }
    pub fn no_owner(&mut self) {
        if let Some(i) = self.talk.inbox.take() { i.forget(&self.at) }
        (self.talk.open, self.talk.trouble) = (None, None);
        self.talk.say.clear();
        self.owner_left();
    }
    fn tell(&self, v: Vec<(String, String, String)>) {
        // what is on the screen needs no notification
        if v.is_empty() || (mac::front() && self.talk.show && self.page.is_none()) { return }
        for (id, tool, words) in v.iter().rev().take(5).rev() {
            let title = by_slug(tool).map_or("SpaceKidLabs app", |i| tools()[i].name);
            mac::notify(Some(id), title, words);
            self.note_down(title, words);
        }
    }
    /// From the menu bar, a notification, or a window for choosing files.
    pub fn told(&mut self, ctx: &egui::Context, c: mac::Cmd) {
        match c {
            mac::Cmd::Files(v) => { let to = self.talk.choosing.clone(); self.add_files(ctx, &to, v) }
            mac::Cmd::Open(id) => { (self.page, self.open, self.talk.report, self.talk.writing, self.talk.back, self.talk.show, self.talk.zoom) = (None, None, false, false, None, true, None); if id.is_some() { self.talk.open = id } self.talk(ctx) }
            _ => {}
        }
    }

    // ---- pictures ----
    /// Where a picture would go that is pasted or dropped now.
    pub fn slot(&self) -> Option<String> {
        if !self.talk.show || self.page.is_some() || self.open.is_some() || self.talk.report || self.talk.zoom.is_some() { return None }
        if self.composing() { Some(NEW.into()) } else { self.talk.open.clone() }
    }
    fn composing(&self) -> bool { self.talk.writing || !self.talk.owner() && self.talk.post.threads.is_empty() }
    fn room_for(&mut self, to: &str) -> bool {
        self.talk.remark = None;
        let ok = self.talk.pics.get(to).map_or(0, Vec::len) + self.talk.adding < MOST;
        if ok { self.talk.adding += 1 } else { self.talk.remark = Some(format!("At most {MOST} pictures in a message")) }
        ok
    }
    pub fn add_files(&mut self, ctx: &egui::Context, to: &str, v: Vec<PathBuf>) {
        for f in v { if !self.room_for(to) { break } self.make(ctx, to, move |at| pictures::from_file(at, &f)) }
    }
    pub fn add_pixels(&mut self, ctx: &egui::Context, to: &str, im: Arc<egui::ColorImage>) {
        if self.room_for(to) { self.make(ctx, to, move |at| pictures::from_pixels(at, im.size[0] as u32, im.size[1] as u32, im.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect())) }
    }
    fn make(&self, ctx: &egui::Context, to: &str, f: impl FnOnce(&Places) -> Result<Pic, String> + Send + 'static) {
        let (at, tx, ctx, to) = (self.at.clone(), self.tx.clone(), ctx.clone(), to.to_string());
        std::thread::spawn(move || { let _ = tx.send(Ev::Talk(Got::Pic(to, Some(f(&at)), false))); ctx.request_repaint() });
    }
    /// The window steps aside, a part of the screen or a window is picked, and it comes back with the picture.
    fn shoot(&mut self, ctx: &egui::Context, to: &str) {
        if !mac::may_shoot() {
            // macOS only lets the app do it after it was opened again
            self.talk.keep_draft(&self.at);
            self.talk.remark = Some("macOS asks first. Or press Ctrl Shift Cmd 4, mark something, and paste it here".into());
            return
        }
        if !self.room_for(to) { return }
        mac::hide();
        let (at, tx, ctx, to) = (self.at.clone(), self.tx.clone(), ctx.clone(), to.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let f = std::env::temp_dir().join(format!("skl-shot-{}.png", std::process::id()));
            let _ = std::process::Command::new("/usr/sbin/screencapture").args(["-i", "-x"]).arg(&f).status();
            let got = f.exists().then(|| pictures::from_file(&at, &f));
            let _ = std::fs::remove_file(&f);
            let _ = tx.send(Ev::Talk(Got::Pic(to, got, true)));
            ctx.request_repaint()
        });
    }
    /// A picture for the screen, once it is here. `full` = for the whole window.
    fn shown(&mut self, ctx: &egui::Context, id: &str, full: bool) -> Option<TextureHandle> {
        let k = (id.to_string(), full);
        if let Some(t) = self.talk.shown.get(&k) { return t.clone() }
        self.talk.shown.insert(k, None);
        let (at, tx, ctx, id, key) = (self.at.clone(), self.tx.clone(), ctx.clone(), id.to_string(), self.talk.all().key.clone());
        std::thread::spawn(move || {
            let im = pictures::load(&at, &key, &id, if full { 2000 } else { 900 }).map(|i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i));
            let _ = tx.send(Ev::Talk(Got::Shown(id, full, im)));
            ctx.request_repaint()
        });
        None
    }
    pub fn talk_got(&mut self, ctx: &egui::Context, g: Got) {
        match g {
            Got::Talk(t, e, own) => {
                self.talk.busy = false;
                if let Some(t) = t { self.talk.post.merge(t); self.talk.post.save(&self.at); }
                self.talk.trouble = e;
                if self.talk.trouble.is_none() { self.talk.shown.retain(|_, v| v.is_some()) }
                if let (Some((r, say)), Some(i)) = (own, self.talk.inbox.as_mut()) { match r {
                    Ok(v) => {
                        i.replace(v);
                        // the first look: what is there was there before
                        let first = i.told == 0;
                        let news = i.news();
                        i.told = i.told.max(1);
                        i.save(&self.at);
                        if !first { self.tell(news) }
                        if first && let Some(app) = own::bundle(&self.at) { mac::set_with_the_mac(&self.at.home, &app, true); mac::notifications(false) }
                    }
                    Err(e) if e == messages::NO_KEY && i.told == 0 => { self.talk.inbox = None; self.talk.writing = true; self.talk.remark = Some("That key doesn't work".into()) }
                    Err(e) => { self.talk.trouble = Some(e); self.talk.say.splice(0..0, say); }
                } }
                if std::mem::take(&mut self.talk.again) { self.talk(ctx) }
            }
            Got::Pic(to, r, shot) => {
                self.talk.adding = self.talk.adding.saturating_sub(1);
                if shot { mac::show() }
                match r { Some(Ok(p)) => self.talk.pics.entry(to).or_default().push(p), Some(Err(e)) => self.talk.remark = Some(e), None => {} }
            }
            Got::Shown(id, full, im) => if let Some(im) = im { let t = ctx.load_texture(format!("{id}{full}"), im, egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }); self.talk.shown.insert((id, full), Some(t)); },
            // the one that is being written about stays
            Got::Crash(c) => if !self.talk.report { self.talk.crash = c.filter(|c| c.at > self.talk.post.crashes) },
            Got::Facts(mac, v) => {
                if self.talk.draft.program.is_none() {
                    let open: Vec<&String> = v.iter().filter(|p| p.1).map(|p| &p.0).collect();
                    self.talk.draft.program = v.iter().map(|p| &p.0).find(|p| **p == self.talk.post.program).or(if open.len() == 1 { Some(open[0]) } else { None }).cloned();
                }
                (self.talk.mac, self.talk.programs) = (mac, v);
            }
        }
    }
    /// Every few minutes while the window is in front, every minute on the Messages page. The owner's copy always, every minute.
    pub fn talk_tick(&mut self, ctx: &egui::Context) {
        if self.talk.post.threads.is_empty() && !self.talk.owner() { return }
        let wait = Duration::from_secs(if self.talk.show || self.talk.owner() { 60 } else { 300 });
        if self.talk.asked.is_none_or(|a| a.elapsed() > wait) { self.talk(ctx) }
        ctx.request_repaint_after(wait);
    }
    /// A new message, about the plugin of the page it was started from.
    pub fn write_to(&mut self, ctx: &egui::Context, about: Option<usize>, wish: bool) {
        if let Some(i) = about { self.talk.draft.tool = Some(tools()[i].slug); self.talk.draft.wish = wish }
        (self.talk.show, self.talk.writing, self.talk.back, self.page) = (true, true, about, None);
        ctx.memory_mut(|m| m.request_focus(Id::unique(("field", "new"))));
        let (at, tx, ctx) = (self.at.clone(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let _ = tx.send(Ev::Talk(Got::Facts(messages::macos(), messages::programs(&at)))); ctx.request_repaint() });
    }
    pub fn open_talk(&mut self, ctx: &egui::Context) {
        if self.composing() { self.write_to(ctx, None, false) } else { self.talk.show = true; self.talk(ctx) }
    }
    fn post(&mut self, ctx: &egui::Context, thread: Option<&str>, tool: &str, kind: &str, text: &str, facts: String) {
        let pics = self.talk.pics.remove(thread.unwrap_or(NEW)).filter(|_| kind != "crash").unwrap_or_default();
        self.talk.remark = None;
        // an answer in the owner's copy is the owner's
        let id = match (&mut self.talk.inbox, thread) {
            (Some(i), Some(t)) => {
                let id = i.write(thread, tool, kind, text, facts, pics);
                if let Some(l) = i.threads.iter_mut().find(|x| x.id == t).and_then(|t| t.lines.last_mut()) { l.fix = self.talk.fixes.remove(t).unwrap_or_default() }
                i.save(&self.at);
                id
            }
            _ => { let id = self.talk.post.write(thread, tool, kind, text, facts, pics); self.talk.post.save(&self.at); id }
        };
        self.talk.keep_draft(&self.at);
        (self.talk.open, self.talk.writing, self.talk.show, self.talk.back, self.talk.trouble) = (Some(id), false, true, None, None);
        self.talk(ctx);
    }

    // ---- drawing ----
    pub fn letters(&mut self, ui: &mut Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        if let Some(i) = self.talk.back {
            chevron(ui.painter(), pos2(106.0, BAR), INK);
            if link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, tools()[i].name, font("g7", 13.0), INK, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { (self.page, self.talk.back, self.talk.show, self.talk.writing) = (Some(i), None, false, false); return }
        } else { self.tabs(ui) }
        if self.composing() { self.compose(ui, area) } else { self.threads(ui, area) }
    }

    fn bar_high(&self, slot: &str) -> f32 { 26.0 + if self.talk.remark.is_some() { 20.0 } else { 0.0 } + if self.talk.pics.get(slot).is_some_and(|v| !v.is_empty()) || self.talk.adding > 0 { 72.0 } else { 0.0 } }
    /// The pictures that go with a message, and how more get in. Its lower edge is `low`. Gives back where the row of links ends.
    fn bar(&mut self, ui: &mut Ui, slot: &str, x: f32, low: f32) -> f32 {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        let top = low - self.bar_high(slot);
        let v = self.talk.pics.get(slot).cloned().unwrap_or_default();
        let mut at = x;
        for (n, pic) in v.iter().enumerate() {
            let r = Rect::from_min_size(pos2(at, top), vec2((62.0 * pic.w as f32 / pic.h.max(1) as f32).clamp(40.0, 104.0), 62.0));
            self.draw(ui, pic, r, 6.0);
            let c = r.right_top() + vec2(-11.0, 11.0);
            let hit = ui.interact(Rect::from_center_size(c, vec2(22.0, 22.0)), Id::unique(("no", &pic.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Remove this picture"));
            p.circle(c, 8.5, if hit.hovered() { RED } else { ROOM }, Stroke::new(1.0, EDGE));
            for s in [1.0, -1.0] { p.line_segment([c + vec2(-3.0, -3.0 * s), c + vec2(3.0, 3.0 * s)], Stroke::new(1.6, if hit.hovered() { ROOM } else { INK })); }
            if hit.clicked() && let Some(v) = self.talk.pics.get_mut(slot) { v.remove(n); self.talk.remark = None }
            at = r.right() + 8.0;
        }
        for _ in 0..self.talk.adding { let r = Rect::from_min_size(pos2(at, top), vec2(62.0, 62.0)); p.rect_filled(r, 6.0, BUBBLE); p.text(r.center(), Align2::CENTER_CENTER, "…", font("g7", 18.0), DIM); at = r.right() + 8.0; }
        if let Some(s) = &self.talk.remark { p.galley(pos2(x, low - 44.0), elide(&p, s, font("g5", 13.0), RED, 540.0), RED); }
        let y = low - 13.0;
        let a = link(ui, pos2(x, y), Align2::LEFT_CENTER, "Add a picture", font("g5", 13.5), INK, true).on_hover_text("Or paste one, or drop it on this window");
        if a.clicked() { self.talk.choosing = slot.into(); mac::choose() }
        let b = link(ui, pos2(a.rect.right() + 14.0, y), Align2::LEFT_CENTER, "Take a screenshot", font("g5", 13.5), INK, true).on_hover_text("Mark a part of the screen, or press the space bar and click a window");
        if b.clicked() { self.shoot(&ctx, slot) }
        b.rect.right() - 6.0
    }
    /// One picture; a click shows it large.
    fn draw(&mut self, ui: &mut Ui, pic: &Pic, r: Rect, round: f32) {
        let p = ui.painter().clone();
        p.rect_filled(r, round, LINE);
        if !ui.is_rect_visible(r) { return }
        if let Some(t) = self.shown(ui.ctx(), &pic.id, false) {
            // filled; what doesn't fit is cut evenly
            let (s, k) = (t.size_vec2(), r.size());
            let part = if s.x * k.y > s.y * k.x { vec2(s.y * k.x / k.y / s.x, 1.0) } else { vec2(1.0, s.x * k.y / k.x / s.y) };
            p.add(egui::epaint::RectShape::filled(r, round, Color32::WHITE).with_texture(t.id(), Rect::from_center_size(pos2(0.5, 0.5), part)));
        }
        let hit = ui.interact(r, Id::unique(("pic", &pic.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Show this picture"));
        if hit.clicked() { self.talk.zoom = Some(pic.clone()) }
    }
    pub fn zoomed(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let Some(pic) = self.talk.zoom.clone() else { return false };
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        p.rect_filled(area, 0.0, ROOM);
        let room = Rect::from_min_max(pos2(28.0, 58.0), area.max - vec2(28.0, 28.0));
        let k = (room.width() / pic.w.max(1) as f32).min(room.height() / pic.h.max(1) as f32).min(1.0);
        let r = Rect::from_center_size(room.center(), vec2(pic.w as f32, pic.h as f32) * k);
        let out = ui.interact(area, Id::unique("zoom"), Sense::click());
        match self.shown(&ctx, &pic.id, true).or_else(|| self.shown(&ctx, &pic.id, false)) {
            Some(t) => { p.add(egui::epaint::RectShape::filled(r, 6.0, Color32::WHITE).with_texture(t.id(), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)))); }
            None => { p.text(room.center(), Align2::CENTER_CENTER, "Loading…", font("g5", 16.0), DIM); }
        }
        self.header(ui, INK);
        chevron(&p, pos2(106.0, BAR), INK);
        let back = link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, "Messages", font("g7", 13.0), INK, false).clicked();
        if link(ui, pos2(872.0, BAR), Align2::RIGHT_CENTER, "Open in Preview", font("g5", 13.0), DIM, true).clicked() { let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Preview"]).arg(pictures::file(&self.at, &pic.id)).spawn(); }
        else if back || out.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.talk.zoom = None }
        true
    }
    fn drop_here(&self, p: &egui::Painter, r: Rect) { if self.talk.over { p.rect(r, 10.0, BUBBLE, Stroke::new(2.0, INK), StrokeKind::Inside); p.text(r.center(), Align2::CENTER_CENTER, "Drop it here", font("g7", 16.0), INK); } }

    fn compose(&mut self, ui: &mut Ui, area: Rect) {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        let mut x = 28.0;
        for (s, wish) in [("Report a problem", false), ("Ask for something", true)] {
            let on = self.talk.draft.wish == wish;
            let g = p.layout_no_wrap(s.into(), font("g7", 27.0), Color32::PLACEHOLDER);
            let r = Rect::from_min_size(pos2(x, 88.0 - g.size().y / 2.0), g.size());
            let hit = ui.interact(r.expand(6.0), Id::unique(("kind", wish)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
            p.galley(r.min, g, if on { INK } else if hit.hovered() { DIM } else { hex(0x6d655d) });
            if hit.clicked() { self.talk.draft.wish = wish }
            x = r.right() + 26.0;
        }
        // what it is about: every plugin, and this app
        let n = tools().len() + 1;
        let w = ((844.0 + 8.0) / n as f32 - 8.0).min(72.0);
        let h = (w * 0.62).round();
        for k in 0..n {
            let r = Rect::from_min_size(pos2(28.0 + k as f32 * (w + 8.0), 124.0), vec2(w, h));
            let (slug, name, light) = tools().get(k).map_or((catalog::ME.slug, "This app", hex(catalog::ME.glow)), |t| (t.slug, t.name, hex(t.glow)));
            let hit = ui.interact(r.expand2(vec2(4.0, 6.0)), Id::unique(("about", k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            let on = self.talk.draft.tool == Some(slug);
            let lit = on || hit.hovered() || self.talk.draft.tool.is_none();
            if k < tools().len() { let t = self.picture_of(&ctx, k); window(&p, &t, r, 4.0, if lit { 1.0 } else { 0.0 }) }
            else {
                p.rect(r, 4.0, BUBBLE, Stroke::new(1.0, EDGE), StrokeKind::Inside);
                let k = (h - 10.0) / 52.0;
                p.add(Shape::closed_line(self.mark.iter().map(|q| r.center() + (vec2(q.x, q.y) - vec2(32.0, 32.0)) * k).collect(), Stroke::new(1.3, if lit { INK } else { DIM })));
            }
            if on { p.rect_stroke(r.expand(2.0), 6.0, Stroke::new(2.0, light), StrokeKind::Outside); }
            if hit.clicked() { self.talk.draft.tool = Some(slug) }
        }
        let y = 124.0 + h + 22.0;
        let about = self.talk.draft.tool.and_then(|s| if s == catalog::ME.slug { Some(("This app", hex(catalog::ME.glow), Some(own::VERSION.to_string()))) } else { by_slug(s).map(|i| (tools()[i].name, hex(tools()[i].glow), self.have(i).map(str::to_string))) });
        match &about {
            Some((n, c, v)) => { let t = p.text(pos2(28.0, y), Align2::LEFT_CENTER, n, font("g7", 16.0), *c); p.text(pos2(t.right() + 8.0, y), Align2::LEFT_CENTER, v.as_deref().unwrap_or("not installed"), font("g5", 14.0), DIM); }
            None => { p.text(pos2(28.0, y), Align2::LEFT_CENTER, "Click the one it is about", font("g5", 15.0), INK); }
        }
        let wish = self.talk.draft.wish;
        let low = area.bottom() - 28.0;
        let r = Rect::from_min_max(pos2(28.0, y + 20.0), pos2(872.0, low - if wish { 72.0 } else { 108.0 } - 10.0 - self.bar_high(NEW)));
        let hit = field(ui, r, &mut self.talk.draft.text, if wish { "What would you like?" } else { "What happens, and what were you doing just before?" }, 18.0, "new", false);
        self.drop_here(&p, r);
        let key = messages::owner_key(&self.talk.draft.text).map(str::to_string);
        if let Some(k) = key { self.talk.draft.text.clear(); self.become_owner(&ctx, &k); return }
        let low_bar = r.bottom() + 10.0 + self.bar_high(NEW);
        self.bar(ui, NEW, 28.0, low_bar);
        // a problem often belongs to one program
        if !wish && !self.talk.programs.is_empty() {
            let y = low_bar + 18.0;
            let mut x = p.text(pos2(28.0, y), Align2::LEFT_CENTER, "It happens in", font("g5", 14.0), DIM).right() + 14.0;
            for (name, _) in self.talk.programs.clone() {
                let on = self.talk.draft.program.as_ref() == Some(&name);
                let f = font(if on { "g7" } else { "g5" }, 14.0);
                let w = p.layout_no_wrap(name.clone(), f.clone(), INK).size().x;
                if x + w > 872.0 { break }
                if link(ui, pos2(x, y), Align2::LEFT_CENTER, &name, f, if on { INK } else { DIM }, on).clicked() { self.talk.draft.program = if on { None } else { Some(name) } }
                x += w + 20.0;
            }
        }
        let facts = about.as_ref().map(|(n, _, v)| [Some(v.as_ref().map_or(n.to_string(), |v| format!("{} {v}", if *n == "This app" { "App" } else { n }))), Some(self.talk.mac.clone()).filter(|m| !m.is_empty()), self.talk.draft.program.clone().filter(|_| !wish)].into_iter().flatten().collect::<Vec<_>>().join(" · ")).unwrap_or_default();
        let b = Rect::from_min_max(pos2(772.0, low - 46.0), pos2(872.0, low));
        if !facts.is_empty() { p.galley(pos2(28.0, b.top() + 3.0), elide(&p, &format!("Goes with it: {facts}"), font("g5", 13.5), INK, 620.0), INK); }
        p.text(pos2(28.0, b.bottom() - 10.0), Align2::LEFT_CENTER, "I answer here, under Messages. No name or email needed.", font("g5", 13.5), DIM);
        let ready = about.is_some() && self.talk.adding == 0 && (!self.talk.draft.text.trim().is_empty() || self.talk.pics.get(NEW).is_some_and(|v| !v.is_empty()));
        let quick = hit.has_focus() && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        if ready {
            if button(ui, b, "Send", true, 15.0, Id::unique("send")).clicked() || quick {
                let d = std::mem::take(&mut self.talk.draft);
                if !wish && let Some(q) = &d.program { self.talk.post.program = q.clone() }
                self.post(&ctx, None, d.tool.unwrap_or(""), if wish { "request" } else { "problem" }, &d.text, facts);
            }
        } else { p.rect_filled(b, 10.0, LINE); p.text(b.center(), Align2::CENTER_CENTER, "Send", font("g7", 15.0), hex(0x7d756c)); }
        if self.talk.back.is_none() && (self.talk.owner() || !self.talk.post.threads.is_empty()) && (link(ui, pos2(748.0, b.center().y), Align2::RIGHT_CENTER, "Cancel", font("g5", 14.0), DIM, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape))) { self.talk.writing = false }
    }

    /// The words under a conversation's title, and whether they are about something new.
    fn state(&self, t: &Thread) -> (String, bool) {
        let last = t.lines.last();
        if t.lines.iter().any(|l| l.unsent.is_some()) { return (if self.talk.busy { "Sending…" } else { "Not sent yet" }.into(), false) }
        if self.talk.owner() { return match last {
            Some(l) if t.waiting && t.lines.iter().any(|l| !l.lab && !l.seen) => (format!("New, {}", messages::when(l.created)), true),
            Some(l) if t.waiting => (format!("Waiting since {}", messages::when(l.created)), false),
            Some(l) if l.lab => ("Answered".into(), false),
            _ => ("Done".into(), false),
        } }
        if t.new_answer() { return ("New answer".into(), true) }
        if let Some(f) = t.fix() && last.is_some_and(|l| l.lab) { return (format!("Fixed in {f}"), true) }
        match last { Some(l) if l.lab => ("Answered".into(), false), Some(l) if l.seen => ("Read".into(), false), Some(l) => (format!("Sent {}", messages::when(l.created)), false), None => (String::new(), false) }
    }
    fn threads(&mut self, ui: &mut Ui, area: Rect) {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        let v: Vec<Thread> = self.talk.all().sorted().into_iter().cloned().collect();
        let own = self.talk.owner();
        if own {
            let y = area.bottom() - 28.0 - 23.0;
            if let Some(e) = &self.talk.trouble { p.galley(pos2(28.0, y - 40.0), elide(&p, e, font("g5", 13.0), RED, 270.0), RED); }
            if link(ui, pos2(28.0, y), Align2::LEFT_CENTER, "Remove the key", font("g5", 13.0), DIM, true).on_hover_text("This copy then shows only what was written here").clicked() { self.no_owner(); return }
            if v.is_empty() { p.text(area.center(), Align2::CENTER_CENTER, if self.talk.busy { "Checking…" } else { "No messages yet" }, font("g7", 24.0), DIM); return }
        }
        if !self.talk.open.as_ref().is_some_and(|o| v.iter().any(|t| t.id == *o)) { self.talk.open = Some(v[0].id.clone()) }
        let low = area.bottom() - 28.0;
        // the list ends after a whole row
        let fits = (((low - 46.0 - 14.0) - 64.0) / 82.0).floor().max(1.0);
        let view = Rect::from_min_size(pos2(16.0, 64.0), vec2(290.0, fits.min(v.len() as f32) * 82.0));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(view));
        ui2.set_clip_rect(view);
        egui::ScrollArea::vertical().id_salt("letters").auto_shrink(false).show(&mut ui2, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(284.0, v.len() as f32 * 82.0), Sense::hover());
            let p = ui.painter().clone();
            for (n, t) in v.iter().enumerate() {
                let r = Rect::from_min_size(space.min + vec2(0.0, n as f32 * 82.0), vec2(282.0, 74.0));
                let hit = ui.interact(r, Id::unique(("letter", &t.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t.title()));
                if self.talk.open.as_ref() == Some(&t.id) { p.rect_filled(r, 11.0, hex(0x26211d)); } else if hit.hovered() { p.rect_filled(r, 11.0, hex(0x1d1a17)); }
                let pic = Rect::from_min_size(r.min + vec2(12.0, 8.0), vec2(88.0, 58.0));
                let light = match by_slug(&t.tool) {
                    Some(i) => { let tex = self.picture_of(ui.ctx(), i); window(&p, &tex, pic, 5.0, 1.0); hex(tools()[i].glow) }
                    None => { p.rect(pic, 5.0, BUBBLE, Stroke::new(1.0, EDGE), StrokeKind::Inside); p.add(Shape::closed_line(self.mark.iter().map(|q| pic.center() + (vec2(q.x, q.y) - vec2(32.0, 32.0)) * 0.8).collect(), Stroke::new(1.5, INK))); hex(catalog::ME.glow) }
                };
                let g = wrapped(&p, t.title(), font("g7", 14.0), 18.5, INK, 160.0, 2);
                let (s, new) = self.state(t);
                let y = r.center().y - (g.size().y + 19.0) / 2.0;
                p.galley(pos2(r.left() + 112.0, y), g.clone(), INK);
                p.text(pos2(r.left() + 112.0, y + g.size().y + 10.0), Align2::LEFT_CENTER, s, font("g5", 13.0), if new { light } else { DIM });
                if hit.clicked() { self.talk.open = Some(t.id.clone()) }
            }
        });
        if !own && button(ui, Rect::from_min_size(pos2(28.0, view.bottom() + 12.0), vec2(150.0, 46.0)), "New message", false, 15.0, Id::unique("new")).clicked() { self.write_to(&ctx, None, false) }
        p.vline(312.0, 72.0..=low, Stroke::new(1.0, LINE));
        let Some(t) = v.iter().find(|t| self.talk.open.as_ref() == Some(&t.id)) else { return };

        // the field grows with what is written, up to five lines
        let mut text = self.talk.answers.remove(&t.id).unwrap_or_default();
        let lines = if text.is_empty() { 1 } else { p.layout(text.clone(), font("g5", 15.0), INK, 416.0).rows.len().clamp(1, 5) };
        let r = Rect::from_min_max(pos2(326.0, low - 46.0 - if lines > 1 { lines as f32 * 20.0 - 12.0 } else { 0.0 }), pos2(774.0, low));
        let hit = field(ui, r, &mut text, "Answer", 15.0, "answer", true);
        self.drop_here(&p, r);
        let key = messages::owner_key(&text).map(str::to_string);
        if let Some(k) = key { self.become_owner(&ctx, &k); return }
        let end = self.bar(ui, &t.id, 326.0, r.top() - 8.0);
        if own {
            let y = r.top() - 8.0 - 13.0;
            let mut fix = self.talk.fixes.remove(&t.id).unwrap_or_default();
            let l = p.text(pos2(end + 22.0, y), Align2::LEFT_CENTER, "Fixed in", font("g5", 13.5), DIM);
            field(ui, Rect::from_min_size(pos2(l.right() + 8.0, y - 13.0), vec2(86.0, 26.0)), &mut fix, "version", 13.0, "fix", true);
            fix.retain(|c| c.is_ascii_digit() || c == '.');
            if !fix.is_empty() { self.talk.fixes.insert(t.id.clone(), fix); }
            if t.waiting && link(ui, pos2(872.0, y), Align2::RIGHT_CENTER, "No answer needed", font("g5", 13.5), INK, true).clicked() {
                self.talk.say.push(serde_json::json!({ "done": t.id }));
                if let Some(x) = self.talk.inbox.as_mut().and_then(|i| i.threads.iter_mut().find(|x| x.id == t.id)) { x.waiting = false }
                self.talk(&ctx);
            }
        }
        let b = Rect::from_min_max(pos2(784.0, low - 46.0), pos2(872.0, low));
        let enter = hit.has_focus() && ctx.input(|i| !i.modifiers.shift && i.key_pressed(egui::Key::Enter));
        let ready = self.talk.adding == 0 && (!text.trim().is_empty() || self.talk.pics.get(&t.id).is_some_and(|v| !v.is_empty()));
        if ready { if button(ui, b, "Send", true, 15.0, Id::unique("send")).clicked() || enter { let s = std::mem::take(&mut text); self.post(&ctx, Some(&t.id), &t.tool, "answer", &s, String::new()) } }
        else { p.rect_filled(b, 10.0, LINE); p.text(b.center(), Align2::CENTER_CENTER, "Send", font("g7", 15.0), hex(0x7d756c)); }
        if !text.is_empty() { self.talk.answers.insert(t.id.clone(), text); }

        let view = Rect::from_min_max(pos2(320.0, 64.0), pos2(880.0, r.top() - 8.0 - self.bar_high(&t.id) - 10.0));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(view));
        ui2.set_clip_rect(view);
        egui::ScrollArea::vertical().id_salt(("talk", &t.id)).auto_shrink(false).stick_to_bottom(true).show(&mut ui2, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(8.0);
            for l in &t.lines { self.bubble(ui, t, l) }
        });
        // looked at, once it is on the screen
        if own {
            if t.lines.iter().any(|l| !l.lab && !l.seen) && ctx.input(|i| i.focused) {
                self.talk.say.push(serde_json::json!({ "seen": t.id }));
                if let Some(x) = self.talk.inbox.as_mut().and_then(|i| i.threads.iter_mut().find(|x| x.id == t.id)) { for l in &mut x.lines { l.seen = true } }
                self.talk(&ctx);
            }
            return
        }
        let last = t.lines.iter().filter(|l| l.lab).map(|l| l.created).max().unwrap_or(0);
        if last > t.looked && ctx.input(|i| i.focused) && let Some(t) = self.talk.post.threads.iter_mut().find(|x| x.id == t.id) { t.looked = last; self.talk.post.save(&self.at); }
    }
    fn bubble(&mut self, ui: &mut Ui, t: &Thread, l: &messages::Line) {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        let own = self.talk.owner();
        // whoever sits here is on the right
        let theirs = l.lab != own;
        let words = if l.text == messages::PICTURE && !l.pictures.is_empty() { "" } else { &l.text };
        let (fill, ink, dim) = if theirs { (BUBBLE, INK, DIM) } else { (INK, ROOM, hex(0x6b645c)) };
        let g = wrapped(&p, words, font("g5", 15.5), 23.0, ink, 404.0, usize::MAX);
        let g_high = if words.is_empty() { 0.0 } else { g.size().y };
        let (pics, pics_size) = laid(&l.pictures);
        let pics_high = if pics.is_empty() { 0.0 } else { pics_size.y + if words.is_empty() { 0.0 } else { 10.0 } };
        let f = (!l.facts.is_empty()).then(|| wrapped(&p, &l.facts, font("g5", 13.0), 18.0, dim, 404.0, usize::MAX));
        // a fix comes with its update
        let i = by_slug(&t.tool);
        enum Fix { Go(String), Say(String) }
        let fix = if own { (l.lab && !l.fix.is_empty()).then(|| Fix::Say(format!("Fixed in {}", l.fix))) } else if l.lab && !l.fix.is_empty() && let Some(i) = i {
            let (name, have, out) = (tools()[i].name, self.have(i), self.newest(i).is_some_and(|n| cmp(&n.version, &l.fix).is_ge()));
            Some(match have {
                Some(h) if cmp(h, &l.fix).is_ge() => Fix::Say(format!("You have {h}")),
                _ if !out => Fix::Say(format!("{} isn't out yet. It will be under Plugins", l.fix)),
                _ if self.running => Fix::Say("An update is running".into()),
                Some(_) => Fix::Go(format!("Update {name}")),
                None => Fix::Go(format!("Get {name}")),
            })
        } else { None };
        let label = fix.as_ref().map(|f| match f { Fix::Go(s) => p.layout_no_wrap(s.clone(), font("g7", 14.5), ROOM), Fix::Say(s) => p.layout_no_wrap(s.clone(), font("g5", 13.5), dim) });
        let more = match &fix { Some(Fix::Go(_)) => 12.0 + 40.0, Some(Fix::Say(_)) => 6.0 + 18.0, None => 0.0 };
        let wide = [Some(g.size().x), Some(pics_size.x), f.as_ref().map(|f| f.size().x), label.as_ref().map(|g| g.size().x + 36.0)].into_iter().flatten().fold(0.0, f32::max).min(404.0) + 36.0;
        let high = 28.0 + g_high + pics_high + f.as_ref().map_or(0.0, |f| f.size().y + 4.0) + more;
        let (space, _) = ui.allocate_exact_size(vec2(552.0, high + 42.0), Sense::hover());
        let r = Rect::from_min_size(pos2(if theirs { 326.0 } else { 872.0 - wide }, space.top()), vec2(wide, high));
        p.rect_filled(r, 14.0, fill);
        let mut y = r.top() + 14.0;
        p.galley(pos2(r.left() + 18.0, y), g.clone(), ink);
        y += g_high + pics_high;
        for (x, q) in l.pictures.iter().zip(pics) { self.draw(ui, x, q.translate(vec2(r.left() + 18.0, y - pics_size.y)), 7.0) }
        if let Some(f) = f { p.galley(pos2(r.left() + 18.0, y + 4.0), f, dim) }
        if let (Some(fix), Some(g)) = (fix, label) { match fix {
            Fix::Say(_) => { p.galley(pos2(r.left() + 18.0, y + 6.0), g, dim); }
            Fix::Go(s) => if let Some(i) = i {
                let b = Rect::from_min_size(pos2(r.left() + 18.0, y + 12.0), vec2(g.size().x + 36.0, 40.0));
                let hit = ui.interact(b, Id::unique(("fix", &l.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &s));
                p.rect_filled(b, 9.0, if hit.hovered() { INK } else { hex(tools()[i].glow) });
                p.galley(b.center() - g.size() / 2.0, g, ROOM);
                if hit.clicked() { self.update(vec![i], &ctx); self.page = Some(i) }
            }
        } }
        let y = r.bottom() + 14.0;
        if l.unsent.is_some() {
            if self.talk.busy { p.text(pos2(r.right() - 4.0, y), Align2::RIGHT_CENTER, "Sending…", font("g5", 13.0), DIM); }
            else {
                let again = link(ui, pos2(r.right() - 4.0, y), Align2::RIGHT_CENTER, "Try again", font("g5", 13.0), INK, true);
                p.text(pos2(again.rect.left() - 4.0, y), Align2::RIGHT_CENTER, format!("{}. It is kept here", self.talk.trouble.as_deref().unwrap_or("Not sent yet")), font("g5", 13.0), RED);
                if again.clicked() { self.talk(&ctx) }
            }
        } else if theirs { p.text(pos2(r.left() + 4.0, y), Align2::LEFT_CENTER, if own { messages::when(l.created) } else { format!("SpaceKidLabs, {}", messages::when(l.created)) }, font("g5", 13.0), DIM); }
        else { p.text(pos2(r.right() - 4.0, y), Align2::RIGHT_CENTER, messages::when(l.created), font("g5", 13.0), DIM); }
    }

    // ---- a crash ----
    /// Over the list, in the plugin's colour. Gives back how high it is.
    pub fn crash_note(&mut self, ui: &mut Ui, y: f32) -> f32 {
        let Some((c, i)) = self.talk.crash.clone().and_then(|c| by_slug(c.slug).map(|i| (c, i))) else { return 0.0 };
        let (p, light) = (ui.painter().clone(), hex(tools()[i].glow));
        let r = Rect::from_min_size(pos2(28.0, y), vec2(844.0, 80.0));
        p.rect_filled(r, 12.0, light);
        let b = Rect::from_min_size(pos2(r.right() - 20.0 - 150.0, r.center().y - 21.0), vec2(150.0, 42.0));
        let day = messages::when(c.at * 1000);
        let when = if day == "today" { format!("at {}", c.clock) } else { format!("on {day}") };
        let s = if tools()[i].app { format!("{} crashed {when}", c.program) } else { format!("{} crashed {when}, in {}", c.program, tools()[i].name) };
        p.galley(pos2(r.left() + 20.0, r.top() + 15.0), elide(&p, &s, font("g7", 20.0), DARKEST, b.left() - 100.0 - r.left() - 20.0), DARKEST);
        p.text(pos2(r.left() + 20.0, r.top() + 55.0), Align2::LEFT_CENTER, "macOS wrote down what happened. That helps to fix it.", font("g5", 14.0), DARKEST);
        if button(ui, b, "Send the report", false, 14.0, Id::unique("crash")).clicked() { self.talk.report = true }
        if link(ui, pos2(b.left() - 20.0, b.center().y), Align2::RIGHT_CENTER, "Not now", font("g7", 14.0), DARKEST, false).clicked() { self.crash_done(c.at) }
        88.0
    }
    fn crash_done(&mut self, at: u64) {
        (self.talk.post.crashes, self.talk.crash, self.talk.report) = (at, None, false);
        self.talk.doing.clear();
        self.talk.post.save(&self.at);
    }
    pub fn crash_page(&mut self, ui: &mut Ui, area: Rect) {
        let (ctx, p) = (ui.ctx().clone(), ui.painter().clone());
        let Some((c, i)) = self.talk.crash.clone().and_then(|c| by_slug(c.slug).map(|i| (c, i))) else { self.talk.report = false; return };
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        chevron(&p, pos2(106.0, BAR), INK);
        if link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, "All plugins", font("g7", 13.0), INK, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.talk.report = false; return }
        let name = tools()[i].name;
        let title = if tools()[i].app { format!("{name} crashed") } else { format!("{} crashed in {name}", c.program) };
        p.galley(pos2(28.0, 72.0), elide(&p, &title, font("g7", 30.0), INK, 844.0), INK);
        p.text(pos2(28.0, 126.0), Align2::LEFT_CENTER, "What were you doing? You can leave this empty.", font("g5", 16.0), DIM);
        let r = Rect::from_min_size(pos2(28.0, 150.0), vec2(844.0, 110.0));
        field(ui, r, &mut self.talk.doing, "", 18.0, "doing", false);
        p.text(pos2(28.0, 300.0), Align2::LEFT_CENTER, "This is what goes with it", font("g7", 16.0), INK);
        for (n, (k, v)) in c.facts.iter().enumerate() {
            let y = 338.0 + n as f32 * 32.0;
            p.text(pos2(28.0, y), Align2::LEFT_CENTER, *k, font("g5", 14.5), DIM);
            p.galley(pos2(124.0, y - 10.0), fact(&p, v, n + 1 == c.facts.len()), INK);
            if n + 1 < c.facts.len() { p.hline(28.0..=540.0, y + 16.0, Stroke::new(1.0, LINE)); }
        }
        p.text(pos2(588.0, 300.0), Align2::LEFT_CENTER, "Not in it", font("g7", 16.0), INK);
        for (n, s) in ["Your project and its sounds", "File names and folders", "Your name"].iter().enumerate() { p.text(pos2(588.0, 338.0 + n as f32 * 32.0), Align2::LEFT_CENTER, *s, font("g5", 14.5), INK); }
        let low = area.bottom() - 28.0;
        p.text(pos2(28.0, low - 23.0), Align2::LEFT_CENTER, "I answer here, under Messages.", font("g5", 14.0), DIM);
        let b = Rect::from_min_max(pos2(714.0, low - 46.0), pos2(872.0, low));
        if button(ui, b, "Send the report", true, 15.0, Id::unique("send")).clicked() {
            let text = if self.talk.doing.trim().is_empty() { title } else { self.talk.doing.clone() };
            let facts = c.facts.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
            self.crash_done(c.at);
            self.post(&ctx, None, c.slug, "crash", &text, facts);
        }
        if link(ui, pos2(b.left() - 24.0, b.center().y), Align2::RIGHT_CENTER, "Don't send it", font("g5", 14.0), DIM, false).clicked() { self.crash_done(c.at) }
    }
    pub fn find_crash(&self, ctx: &egui::Context) {
        let (at, tx, ctx, seen) = (self.at.clone(), self.tx.clone(), ctx.clone(), self.talk.seen());
        std::thread::spawn(move || { let _ = tx.send(Ev::Talk(Got::Crash(crash::newest(&at, seen)))); ctx.request_repaint() });
    }
}
const DARKEST: Color32 = hex(0x14110f);
/// Where the pictures of a message stand: one as large as fits, more in rows.
fn laid(v: &[Pic]) -> (Vec<Rect>, egui::Vec2) {
    let one = v.len() == 1;
    let (mut at, mut out, mut row) = (vec2(0.0, 0.0), vec![], 0.0f32);
    for x in v {
        let (w, h) = (x.w.max(1) as f32, x.h.max(1) as f32);
        let k = if one { (404.0 / w).min(260.0 / h).min(1.0) } else { 124.0 / h };
        let s = vec2((w * k).clamp(40.0, 404.0), (h * k).max(if one { 40.0 } else { 0.0 }));
        if at.x > 0.0 && at.x + s.x > 404.0 { at = vec2(0.0, at.y + row + 8.0); row = 0.0 }
        out.push(Rect::from_min_size(at.to_pos2(), s));
        at.x += s.x + 8.0;
        row = row.max(s.y);
    }
    let size = out.iter().fold(egui::Vec2::ZERO, |a, r| a.max(r.max.to_vec2()));
    (out, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The longest list of places a crash can have is shown whole, and ends above the button, also in the lowest window.
    #[test]
    fn the_whole_report_is_shown() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts());
        let _ = ctx.run_ui(Default::default(), |_| {});
        let _ = ctx.run_ui(Default::default(), |ui| {
            let code = format!("SIGABRT at {}, build 8956b5d4", ["dddddddd"; 32].join(" "));
            let g = fact(ui.painter(), &code, true);
            assert!(!g.elided && g.size().x <= 748.0, "{:?}", g.size());
            // the sixth row starts at 488, the button at 46 above the window's lower margin
            assert!(488.0 + g.size().y < crate::LOW - 28.0 - 46.0, "{:?}", g.size());
            println!("{} lines, {:?}", g.rows.len(), g.size());
        });
    }
}
