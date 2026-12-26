//! The Manuals page, and a manual as a booklet: one chapter to a spread, or more when it is long. The words and pictures are in
//! `updater::book`; here they are laid out over two pages and drawn.
use super::*;
use egui::text::{LayoutJob, TextFormat};
use super::flip::{self, Turn};
use updater::book::{Block, Book, Item, Pic};

const PAPER: Color32 = hex(0xf4f1ea);
const DARK: Color32 = hex(0x14110f);
const GREY: Color32 = hex(0x6b6b66);
/// The sheet, its two columns and its margins.
const X: f32 = 28.0;
const Y: f32 = 64.0;
const SHEET: f32 = 844.0;
const LEFT: f32 = 36.0;
const RIGHT: f32 = 456.0;
const COL: f32 = 352.0;
const WIDE: f32 = RIGHT + COL - LEFT;
const TOP: f32 = 30.0;
const FOOT: f32 = 28.0;

pub enum What { Words(LayoutJob), Item(Item, LayoutJob, f32), Pic(Pic, f32), Link(usize) }
/// Something on a spread; `group` ties the dots of a picture to the words that explain them.
pub struct Placed { at: Pos2, size: egui::Vec2, group: usize, what: What }
pub struct Spread { chapter: usize, things: Vec<Placed> }
pub enum Pdf { No, Busy, Saved, Failed(String) }
pub struct Open { pub slug: &'static str, book: Arc<Book>, spreads: Vec<Spread>, tall: f32, at: usize, pub pics: HashMap<String, Option<TextureHandle>>, pub pdf: Pdf, wanted: Arc<AtomicBool>, turn: Option<Turn>, swipe: Swipe }
/// Two fingers across the trackpad turn one page, however long they go on.
#[derive(Default)]
struct Swipe { sum: f32, done: bool, last: f64 }
impl Drop for Open { fn drop(&mut self) { self.wanted.store(false, Relaxed) } }

fn words(j: &mut LayoutJob, s: &str, size: f32, line: f32, c: Color32) {
    for (n, s) in s.split("**").enumerate() { if !s.is_empty() { j.append(s, 0.0, TextFormat { font_id: font(if n % 2 == 1 { "g7" } else { "g5" }, size), color: c, line_height: Some(line), ..Default::default() }) } }
}
fn job(s: &str, fam: &str, size: f32, line: f32, c: Color32, w: f32) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.wrap.max_width = w;
    if fam == "g7" { j.append(s, 0.0, TextFormat { font_id: font(fam, size), color: c, line_height: Some(line), ..Default::default() }) } else { words(&mut j, s, size, line, c) }
    j
}
fn entry(i: &Item, w: f32) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.wrap.max_width = w;
    let f = |fam: &str, size: f32, c: Color32| TextFormat { font_id: font(fam, size), color: c, line_height: Some(21.0), valign: egui::Align::Center, ..Default::default() };
    if !i.n.is_empty() { j.append(&i.n, 0.0, f("g7", 16.0, DARK)) }
    if !i.r.is_empty() { j.append(&i.r, if i.n.is_empty() { 0.0 } else { 10.0 }, f("g5", 12.5, GREY)) }
    if !i.t.is_empty() { if !j.text.is_empty() { j.append("\n", 0.0, f("g5", 14.5, DARK)) } words(&mut j, &i.t, 14.5, 20.0, DARK) }
    if !i.k.is_empty() { j.append(&format!("\n{}", i.k), 0.0, TextFormat { line_height: Some(18.0), ..f("g5", 12.5, GREY) }) }
    j
}

/// Words waiting for a place: how high they are, the room after them, whether they stay with what follows, and which list they are from.
struct Bit { what: What, high: f32, gap: f32, stay: bool, list: usize }
/// A page may be set this much tighter before another one is started.
const TIGHT: [f32; 4] = [1.0, 0.8, 0.6, 0.45];
type Start = (f32, f32);

/// How many of `v` are in after each column, when the columns start at `at` and end at `end`.
fn fill(v: &[Bit], at: &[Start], end: f32, tight: f32) -> Vec<usize> {
    let mut n = 0;
    at.iter().map(|(_, y0)| {
        let (mut y, a) = (*y0, n);
        while n < v.len() && y + v[n].high <= end { y += v[n].high + v[n].gap * tight; n += 1 }
        if n < v.len() { while n > a && v[n - 1].stay { n -= 1 } }
        n
    }).collect()
}
fn height(v: &[Bit], tight: f32) -> f32 { v.iter().map(|b| b.high + b.gap * tight).sum::<f32>() - v.last().map_or(0.0, |b| b.gap * tight) }

/// Lays a manual out on spreads `tall` high.
struct Setter<'a> { p: &'a egui::Painter, book: &'a Book, bottom: f32, spreads: Vec<Spread>, chapter: usize, band: f32, group: usize }
impl Setter<'_> {
    fn high(&self, j: &LayoutJob) -> f32 { self.p.layout_job(j.clone()).size().y }
    fn put(&mut self, at: Pos2, size: egui::Vec2, what: What) { let group = self.group; if let Some(s) = self.spreads.last_mut() { s.things.push(Placed { at, size, group, what }) } }
    fn words(&mut self, at: Pos2, j: LayoutJob) -> f32 { let size = vec2(j.wrap.max_width, self.high(&j)); self.put(at, size, What::Words(j)); size.y }
    /// A new spread of the same chapter, with the chapter's name small on top.
    fn turn(&mut self) -> [Start; 2] {
        self.spreads.push(Spread { chapter: self.chapter, things: vec![] });
        let j = job(&self.book.chapters[self.chapter].title, "g7", 13.0, 17.0, GREY, COL);
        self.words(pos2(LEFT, 22.0), j);
        self.band = 54.0;
        [(LEFT, 54.0), (RIGHT, 54.0)]
    }
    fn chapter(&mut self, n: usize) {
        let c = &self.book.chapters[n];
        (self.chapter, self.group) = (n, 0);
        self.spreads.push(Spread { chapter: n, things: vec![] });
        let big = |p: &Pic| p.w > 620.0;
        // a picture as wide as the sheet has its title across, too
        let first = c.blocks.iter().position(|b| b.pic.is_some());
        let across = first.is_some_and(|f| c.blocks[f].pic.as_ref().is_some_and(big) && c.blocks[..f].iter().all(|b| b.text.is_some()));
        let w = if across { WIDE } else { COL };
        let mut y = TOP - 4.0;
        y += self.words(pos2(LEFT, y), job(&c.title, "g7", 34.0, 40.0, DARK, w)) + 4.0;
        // the words under the title belong to it
        let mut k = 0;
        while let Some(s) = c.blocks.get(k).and_then(|b| b.text.as_ref()) { y += self.words(pos2(LEFT, y), job(s, "g5", 15.0, 21.0, DARK, w)) + 6.0; k += 1 }
        self.band = y + 12.0;
        if k == c.blocks.len() { self.links(n) }
        let mut fresh = true; // nothing but the title is on the spread
        while k < c.blocks.len() {
            let mut run: Vec<&Pic> = vec![];
            while let Some(p) = c.blocks.get(k).and_then(|b| b.pic.as_ref()) { run.push(p); k += 1 }
            if !run.is_empty() { self.group += 1 }
            let v = self.gather(&c.blocks, &mut k);
            // the last picture and its words go together; what comes before stands above
            let last = if v.is_empty() || run.len() > 1 && run[run.len() - 2..].iter().all(|p| !big(p)) { None } else { run.pop() };
            let mut n = 0;
            while n < run.len() {
                let two = !big(run[n]) && run.get(n + 1).is_some_and(|p| !big(p));
                let need = if two { run[n].h.min(run[n + 1].h) * 0.5 } else { run[n].h * (WIDE / run[n].w).min(1.0) * 0.6 };
                if self.bottom - self.band < need.min(300.0) && !fresh { self.turn(); }
                self.band = if two { self.picture(run[n], LEFT, 1.0).max(self.picture(run[n + 1], RIGHT, 1.0)) } else { self.picture(run[n], LEFT, 1.0) } + 22.0;
                n += if two { 2 } else { 1 };
                fresh = false;
            }
            match last {
                Some(p) if !big(p) => { if !fresh { self.turn(); } self.beside(p, v) }
                Some(p) => {
                    if self.bottom - self.band < (p.h * (WIDE / p.w).min(1.0) * 0.6).min(300.0) && !fresh { self.turn(); }
                    // a smaller picture is better than a spread more
                    let whole = self.size(p, 1.0);
                    let fits = |s: f32, t: f32| { let y = self.band + whole.y * s + 22.0; fill(&v, &[(LEFT, y), (RIGHT, y)], self.bottom, t).last() == Some(&v.len()) };
                    let s = [1.0, 0.9, 0.8, 0.7, 0.6].into_iter().filter(|s| *s == 1.0 || whole.x * s / p.w >= 0.48).find(|s| TIGHT.iter().any(|t| fits(*s, *t))).unwrap_or(1.0);
                    self.band = self.picture(p, LEFT, s) + 22.0;
                    let y = self.band;
                    self.flow(v, vec![(LEFT, y), (RIGHT, y)]);
                }
                None if v.is_empty() => {}
                None => {
                    // with nothing on the right page yet, it starts at the top
                    let y = if fresh { TOP + 4.0 } else { self.band };
                    let b = self.band;
                    self.flow(v, vec![(LEFT, b), (RIGHT, y)]);
                }
            }
            fresh = false;
        }
    }
    /// A chapter that only introduces the ones after it ("Detail page": "Detail · 01 / Walk"…) leads to them.
    fn links(&mut self, n: usize) {
        let Some(w) = self.book.chapters[n].title.split_whitespace().next() else { return };
        let v: Vec<usize> = (n + 1..self.book.chapters.len()).take_while(|c| self.book.chapters[*c].title.starts_with(&format!("{w} ·"))).collect();
        for (k, c) in v.into_iter().enumerate() { self.put(pos2(RIGHT, TOP - 2.0 + k as f32 * 31.0), vec2(COL, 31.0), What::Link(c)) }
    }
    /// As big as fits between here and the bottom, times `s`.
    fn size(&self, p: &Pic, s: f32) -> egui::Vec2 { vec2(p.w, p.h) * (if p.w > 620.0 { WIDE } else { COL } / p.w).min((self.bottom - self.band) / p.h).min(1.0) * s }
    /// Gives back where the picture ends.
    fn picture(&mut self, p: &Pic, x: f32, s: f32) -> f32 {
        let size = self.size(p, s);
        // a big one stands in the middle of the sheet
        let x = if p.w > 620.0 { x + (WIDE - size.x) / 2.0 } else { x };
        self.put(pos2(x, self.band), size, What::Pic(p.clone(), size.x / p.w));
        self.band + size.y
    }
    /// Words and lists up to the next picture.
    fn gather(&self, blocks: &[Block], k: &mut usize) -> Vec<Bit> {
        let mut v: Vec<Bit> = vec![];
        let plain = |j: LayoutJob, gap: f32, stay: bool, list: usize| Bit { high: self.high(&j), what: What::Words(j), gap, stay, list };
        while let Some(b) = blocks.get(*k).filter(|b| b.pic.is_none()) {
            if let Some(s) = &b.head { v.push(plain(job(s, "g7", 19.0, 26.0, DARK, COL), 8.0, true, *k)) }
            if let Some(s) = &b.text { v.push(plain(job(s, "g5", 14.5, 20.0, DARK, COL), 20.0, false, *k)) }
            if let Some(l) = &b.items {
                let inset = if l.iter().any(|i| !i.d.is_empty()) { 37.0 } else { 0.0 };
                for i in l { let j = entry(i, COL - inset); v.push(Bit { high: self.high(&j), what: What::Item(i.clone(), j, inset), gap: 14.0, stay: false, list: *k }) }
                if let Some(l) = v.last_mut() { l.gap = 20.0 }
            }
            *k += 1;
        }
        v
    }
    fn set(&mut self, v: impl Iterator<Item = Bit>, x: f32, mut y: f32, tight: f32) -> f32 {
        for b in v { self.put(pos2(x, y), vec2(COL, b.high), b.what); y += b.high + b.gap * tight }
        y
    }
    /// A picture on the left page with its words on the right one. Lists after the first may stand under the picture.
    fn beside(&mut self, p: &Pic, v: Vec<Bit>) {
        let under = self.picture(p, LEFT, 1.0) + 24.0;
        let mut lists: Vec<Vec<Bit>> = vec![];
        for b in v { match lists.last_mut() { Some(l) if l[0].list == b.list || l[l.len() - 1].stay => l.push(b), _ => lists.push(vec![b]) } }
        let place = |tight: f32| -> Option<Vec<bool>> {
            let (mut l, mut r) = (under, TOP + 4.0);
            lists.iter().enumerate().map(|(n, v)| {
                let (h, gap) = (height(v, tight), 20.0 * tight);
                if r + h <= self.bottom { r += h + gap; Some(true) } else if n > 0 && l + h <= self.bottom { l += h + gap; Some(false) } else { None }
            }).collect()
        };
        let Some((tight, sides)) = TIGHT.iter().find_map(|t| Some((*t, place(*t)?))) else { return self.flow(lists.into_iter().flatten().collect(), vec![(RIGHT, TOP + 4.0)]) };
        let (mut l, mut r) = (under, TOP + 4.0);
        for (v, right) in lists.into_iter().zip(sides) { if right { r = self.set(v.into_iter(), RIGHT, r, tight) } else { l = self.set(v.into_iter(), LEFT, l, tight) } }
        self.band = l.max(r) + 8.0;
    }
    /// Fills columns, evenly on the last spread.
    fn flow(&mut self, v: Vec<Bit>, mut at: Vec<Start>) {
        let mut v = std::collections::VecDeque::from(v);
        while !v.is_empty() {
            let bits = v.make_contiguous();
            let all = |t: f32, end: f32| fill(bits, &at, end, t).last() == Some(&bits.len());
            let (tight, cut) = match TIGHT.iter().find(|t| all(**t, self.bottom)) {
                Some(t) => {
                    let mut end = at.iter().map(|a| a.1).fold(f32::MAX, f32::min);
                    while !all(*t, end) { end += 6.0 }
                    (*t, fill(bits, &at, end.min(self.bottom), *t))
                }
                None => (1.0, fill(bits, &at, self.bottom, 1.0)),
            };
            let cut = if cut.last() == Some(&0) {
                // no room left here; and something taller than a page is cut at its end
                if at.iter().any(|a| a.1 > 54.0) || at.len() == 1 { at = self.turn().to_vec(); continue }
                vec![1; at.len()]
            } else { cut };
            let (mut n, mut low) = (0, 0.0f32);
            for ((x, y), to) in at.clone().into_iter().zip(cut) { let part: Vec<Bit> = v.drain(..to - n).collect(); n = to; low = low.max(self.set(part.into_iter(), x, y, tight)) }
            self.band = low + 8.0;
            if !v.is_empty() { at = self.turn().to_vec() }
        }
    }
}
fn lay(p: &egui::Painter, b: &Book, tall: f32) -> Vec<Spread> {
    let mut s = Setter { p, book: b, bottom: tall - 26.0, spreads: vec![], chapter: 0, band: 0.0, group: 0 };
    for n in 0..b.chapters.len() { s.chapter(n) }
    s.spreads
}

/// "Plugins | Manuals", beside the window buttons.
fn tab(ui: &mut Ui, x: f32, s: &str, on: bool) -> (Response, f32) {
    let g = ui.painter().layout_no_wrap(s.into(), font(if on { "g7" } else { "g5" }, 13.0), Color32::PLACEHOLDER);
    let r = Rect::from_min_size(pos2(x, BAR - g.size().y / 2.0), g.size());
    let hit = ui.interact(r.expand2(vec2(8.0, 9.0)), Id::unique(("tab", s)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
    if on { ui.painter().hline(r.x_range(), r.bottom() + 4.0, Stroke::new(2.0, INK)); }
    ui.painter().galley(r.min, g, if on || hit.hovered() { INK } else { DIM });
    (hit, r.right() + 18.0)
}
fn dot(p: &egui::Painter, c: Pos2, r: f32, s: &str, size: f32, fill: Color32, ink: Color32) {
    p.circle_filled(c, r, fill);
    p.text(c, Align2::CENTER_CENTER, s, font("g7", size), ink);
}

impl App {
    pub fn tabs(&mut self, ui: &mut Ui) {
        let on = self.talk.show;
        let (a, mut x) = tab(ui, 102.0, "Plugins", !self.manuals && !on);
        if a.clicked() { (self.manuals, self.talk.show) = (false, false) }
        if !self.books.is_empty() { let b; (b, x) = tab(ui, x, "Manuals", self.manuals && !on); if b.clicked() { (self.manuals, self.talk.show) = (true, false) } }
        let (c, x) = tab(ui, x, "Messages", on);
        // how many have an answer nobody has looked at
        let n = self.talk.answers();
        if n > 0 { ui.painter().text(pos2(x - 12.0, BAR), Align2::LEFT_CENTER, n.to_string(), font("g7", 13.0), hex(catalog::ME.glow)); }
        if c.clicked() && !on { let ctx = ui.ctx().clone(); self.open_talk(&ctx) }
    }
    /// Every manual in its plugin's colour, also of plugins that aren't installed.
    pub fn covers(&mut self, ui: &mut Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        self.tabs(ui);
        self.again(ui);
        let v: Vec<usize> = (0..tools().len()).filter(|i| self.books.contains_key(tools()[*i].slug)).collect();
        let (top, size, step) = (72.0, vec2(196.0, 178.0), vec2(216.0, 198.0));
        let all = v.len().div_ceil(4) as f32 * step.y;
        let end = self.fit(&ctx, top + all, top, step.y);
        let view = Rect::from_min_max(pos2(0.0, top - 18.0), pos2(area.right(), end.min(area.bottom())));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(view));
        ui2.set_clip_rect(view);
        let bar = &mut ui2.spacing_mut().scroll;
        (bar.dormant_handle_opacity, bar.active_handle_opacity, bar.floating_width) = (0.35, 0.5, 6.0);
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("covers").auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(&mut ui2, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(W, all + 18.0), Sense::hover());
            let (p, o) = (ui.painter().clone(), space.min + vec2(28.0, 18.0));
            let hits: Vec<(usize, Rect, Response)> = v.iter().enumerate().map(|(n, &i)| {
                let r = Rect::from_min_size(o + vec2((n % 4) as f32, (n / 4) as f32) * step, size);
                let hit = ui.interact(r, Id::unique(("cover", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} manual", tools()[i].name)));
                if hit.hovered() { glow(&p, r, hex(tools()[i].glow), 150) }
                (i, r, hit)
            }).collect();
            for (i, r, hit) in hits {
                let t = &tools()[i];
                p.rect_filled(r, 9.0, hex(t.glow));
                let g = p.layout_no_wrap(t.name.into(), font("g7", 21.0), DARK);
                let g = if g.size().x > 172.0 { p.layout_no_wrap(t.name.into(), font("g7", 21.0 * 172.0 / g.size().x), DARK) } else { g };
                p.galley(pos2(r.left() + 13.0, r.top() + 23.0 - g.size().y / 2.0), g, DARK);
                let n = self.books[t.slug].chapters.len();
                p.text(r.min + vec2(13.0, 45.0), Align2::LEFT_CENTER, format!("{n} chapter{}", if n == 1 { "" } else { "s" }), font("g5", 12.5), DARK);
                self.corner(&ctx, &p, i, Rect::from_min_max(r.min + vec2(13.0, 68.0), r.max), 200.0, 9);
                if hit.clicked() { open = Some(i) }
            }
        });
        if let Some(i) = open { self.open_book(&ctx, i) }
    }
    /// The plugin's window as it runs out of a cover at the bottom right: `w` wide, but only `r` of it shows.
    fn corner(&mut self, ctx: &egui::Context, p: &egui::Painter, i: usize, r: Rect, w: f32, round: u8) {
        let t = self.picture_of(ctx, i);
        let s = t.size_vec2();
        let uv = Rect::from_min_max(Pos2::ZERO, pos2((r.width() / w).min(1.0), (r.height() / (w * s.y / s.x)).min(1.0)));
        p.add(egui::epaint::RectShape::filled(r, egui::CornerRadius { nw: 6, ne: 0, sw: 0, se: round }, Color32::WHITE).with_texture(t.id(), uv));
    }
    pub fn open_book(&mut self, ctx: &egui::Context, i: usize) {
        let slug = tools()[i].slug;
        let Some(b) = self.books.get(slug).cloned() else { return };
        let wanted = Arc::new(AtomicBool::new(true));
        let (at, tx, ctx, b2, w2) = (self.at.clone(), self.tx.clone(), ctx.clone(), b.clone(), wanted.clone());
        std::thread::spawn(move || updater::book::pictures(&at, slug, &b2, |n, im| {
            let im = im.map(|im| egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], &im));
            let _ = tx.send(Ev::Plate(slug, n.into(), im));
            ctx.request_repaint();
            w2.load(Relaxed)
        }));
        self.open = Some(Open { slug, book: b, spreads: vec![], tall: 0.0, at: 0, pics: HashMap::new(), pdf: Pdf::No, wanted, turn: None, swipe: Default::default() });
    }
    pub fn plate(&mut self, ctx: &egui::Context, slug: &str, name: String, im: Option<egui::ColorImage>) {
        let Some(o) = self.open.as_mut().filter(|o| o.slug == slug) else { return };
        let t = im.map(|im| ctx.load_texture(format!("{slug}/{name}"), im, egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }));
        o.pics.insert(name, t);
    }

    pub fn booklet(&mut self, ui: &mut Ui, area: Rect, mut o: Open) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        p.rect_filled(area, 0.0, ROOM);
        self.header(ui, INK);
        let Some(i) = tools().iter().position(|t| t.slug == o.slug) else { return };
        let light = hex(tools()[i].glow);
        let tall = (area.height() - Y - 90.0).round();
        if tall != o.tall {
            // the same chapter stays open
            let c = (o.at > 0).then(|| o.spreads.get(o.at - 1).map(|s| s.chapter)).flatten();
            (o.spreads, o.tall, o.turn) = (lay(&p, &o.book, tall), tall, None);
            o.at = c.and_then(|c| o.spreads.iter().position(|s| s.chapter == c)).map_or(0, |n| n + 1);
        }
        chevron(&p, pos2(106.0, BAR), INK);
        // back to where it was opened: the plugin's page or the covers
        let from = if self.page.is_some() { tools()[i].name } else { "Manuals" };
        let stay = !(link(ui, pos2(116.0, BAR), Align2::LEFT_CENTER, from, font("g7", 13.0), INK, false).clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        match &o.pdf {
            Pdf::No => if link(ui, pos2(872.0, BAR), Align2::RIGHT_CENTER, "Save as PDF", font("g5", 13.0), DIM, true).clicked() {
                o.pdf = Pdf::Busy;
                let (at, tx, ctx, slug, title) = (self.at.clone(), self.tx.clone(), ctx.clone(), o.slug, tools()[i].name);
                std::thread::spawn(move || {
                    let r = updater::book::pdf(&at, slug, title);
                    if let Ok(f) = &r && !at.test { let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(f).status(); }
                    let _ = tx.send(Ev::Pdf(slug, r.err()));
                    ctx.request_repaint()
                });
            },
            Pdf::Busy => { p.text(pos2(872.0, BAR), Align2::RIGHT_CENTER, "Saving…", font("g5", 13.0), DIM); }
            Pdf::Saved => { p.text(pos2(872.0, BAR), Align2::RIGHT_CENTER, "Saved in Downloads", font("g5", 13.0), DIM); }
            Pdf::Failed(e) => if link(ui, pos2(872.0, BAR), Align2::RIGHT_CENTER, &format!("{e}. Try again"), font("g5", 13.0), RED, false).clicked() { o.pdf = Pdf::No },
        }

        let sheet = Rect::from_min_size(pos2(X, Y), vec2(SHEET, tall));
        glow(&p, sheet, light, 80);
        let (mid, half, now) = (sheet.center().x, SHEET / 2.0, ctx.input(|i| i.time));
        let mut go = o.at;
        // a page can be taken anywhere and pulled over; a click near its edge turns it
        let hit = ui.interact(sheet, Id::unique("leaf"), Sense::click_and_drag());
        let mouse = ctx.input(|i| i.pointer.latest_pos());
        let (at, last) = (o.at, o.spreads.len());
        let can = |x: f32| if x > mid { at < last } else { at > 0 };
        if hit.drag_started_by(egui::PointerButton::Primary) && let Some(x) = ctx.input(|i| i.pointer.press_origin()).map(|q| q.x) && can(x) {
            o.turn = Some(Turn::hold(if x > mid { o.at } else { o.at - 1 }, x > mid, x, mid, half, now))
        }
        if let Some(t) = o.turn.as_mut().filter(|t| t.held()) && !ctx.input(|i| i.pointer.primary_down()) { o.at = t.release(now); go = o.at }
        if let Some(x) = hit.hover_pos().map(|q| q.x) {
            let edge = (x - mid).abs() > half - 34.0;
            if o.turn.as_ref().is_some_and(|t| t.held()) { ctx.set_cursor_icon(CursorIcon::Grabbing) } else if can(x) { ctx.set_cursor_icon(if edge { CursorIcon::PointingHand } else { CursorIcon::Grab }) }
            if hit.clicked() && edge && can(x) { go = if x > mid { at + 1 } else { at - 1 } }
        }
        let across = ctx.input(|i| i.smooth_scroll_delta().x);
        if across != 0.0 {
            o.swipe.sum += across; o.swipe.last = now;
            if !o.swipe.done && o.swipe.sum.abs() > 40.0 { o.swipe.done = true; go = (o.at as i32 - o.swipe.sum.signum() as i32).clamp(0, o.spreads.len() as i32) as usize }
        } else if now - o.swipe.last > 0.15 { o.swipe = Swipe::default() }

        if let Some(t) = &mut o.turn { if t.step(now, mouse.map(|m| m.x), mid, half) { o.turn = None } ctx.request_repaint() }
        match &o.turn {
            None => self.leaf(ui, &o, i, sheet, o.at, light, true, &mut go),
            Some(t) => {
                // the pages that lie still, then the two sides of the one that turns
                let (l, r) = (Rect::from_min_max(sheet.min, pos2(mid, sheet.bottom())), Rect::from_min_max(pos2(mid, sheet.top()), sheet.max));
                let mut side = |ui: &mut Ui, n: usize, clip: Rect| { let mut c = ui.new_child(egui::UiBuilder::new().max_rect(sheet)); c.set_clip_rect(clip); self.leaf(&mut c, &o, i, sheet, n, light, false, &mut 0) };
                side(ui, t.a, l);
                side(ui, t.b, r);
                let layer = ui.layer_id();
                let m = flip::mark(&ctx, layer);
                side(ui, t.a, r);
                let front = flip::lift(&ctx, layer, m);
                let m = flip::mark(&ctx, layer);
                side(ui, t.b, l);
                let back = flip::lift(&ctx, layer, m);
                flip::draw(&p, t.t, sheet, &front, &back);
            }
        }

        // turning the pages
        let y = sheet.bottom() + FOOT + 4.0;
        let chapter = |n: usize| if n == 0 { None } else { o.spreads.get(n - 1).map(|s| s.chapter) };
        let name = |n: usize| match chapter(n) { None => "Contents".to_string(), Some(c) if Some(c) == chapter(o.at) => if n < o.at { "Page back".into() } else { "Next page".into() }, Some(c) => o.book.chapters[c].title.clone() };
        if o.at > 0 {
            chevron(&p, pos2(X + 4.0, y), INK);
            if link(ui, pos2(X + 14.0, y), Align2::LEFT_CENTER, &name(o.at - 1), font("g7", 15.0), INK, false).clicked() { go = o.at - 1 }
        }
        if o.at < o.spreads.len() {
            p.add(Shape::line(vec![pos2(X + SHEET - 6.5, y - 4.5), pos2(X + SHEET - 2.0, y), pos2(X + SHEET - 6.5, y + 4.5)], Stroke::new(1.8, INK)));
            if link(ui, pos2(X + SHEET - 14.0, y), Align2::RIGHT_CENTER, &name(o.at + 1), font("g7", 15.0), INK, false).clicked() { go = o.at + 1 }
        }
        for (k, d) in [(egui::Key::ArrowRight, 1i32), (egui::Key::ArrowLeft, -1)] { if ctx.input(|i| i.key_pressed(k)) { go = (o.at as i32 + d).clamp(0, o.spreads.len() as i32) as usize } }
        let n = o.book.chapters.len() + 1;
        let step = 17.0f32.min(380.0 / n as f32);
        let mut x = mid - (step * (n - 1) as f32 + 34.0) / 2.0;
        for c in 0..n {
            let on = chapter(o.at).map_or(0, |c| c + 1) == c;
            let r = Rect::from_center_size(pos2(x + if on { 13.0 } else { 4.5 }, y), vec2(if on { 26.0 } else { 9.0f32.min(step - 4.0) }, 9.0f32.min(step - 4.0)));
            let title = if c == 0 { "Contents" } else { &o.book.chapters[c - 1].title };
            let hit = ui.interact(r.expand2(vec2(4.0, 9.0)), Id::unique(("chapter", c)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
            p.rect_filled(r, r.height() / 2.0, if on { light } else if hit.hovered() { INK } else { EDGE });
            if hit.hovered() { p.text(pos2(r.center().x, y + 21.0), Align2::CENTER_CENTER, title, font("g5", 13.0), INK); }
            if hit.clicked() { go = if c == 0 { 0 } else { o.spreads.iter().position(|s| s.chapter == c - 1).map_or(0, |n| n + 1) } }
            x += step + if on { 17.0 } else { 0.0 };
        }
        if go != o.at && !o.turn.as_ref().is_some_and(|t| t.held()) { o.turn = Some(Turn::go(o.at, go, now)); o.at = go; ctx.request_repaint() }
        if stay { self.open = Some(o) }
    }
    /// One spread, flat. `live` = it can be pointed at.
    #[allow(clippy::too_many_arguments)]
    fn leaf(&mut self, ui: &mut Ui, o: &Open, i: usize, sheet: Rect, n: usize, light: Color32, live: bool, go: &mut usize) {
        let (p, mid) = (ui.painter().clone(), sheet.center().x);
        p.rect_filled(sheet, 9.0, PAPER);
        if n == 0 { self.first(ui, o, i, sheet, go) }
        // the fold
        for (a, b) in [(mid - 24.0, mid), (mid + 24.0, mid)] {
            let (mut m, c) = (egui::Mesh::default(), Color32::from_black_alpha(34));
            for (x, y, c) in [(a, sheet.top(), Color32::TRANSPARENT), (b, sheet.top(), c), (b, sheet.bottom(), c), (a, sheet.bottom(), Color32::TRANSPARENT)] { m.colored_vertex(pos2(x, y), c) }
            m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3);
            p.add(m);
        }
        if n > 0 { self.spread(ui, o, n, sheet, light, live, go) }
    }
    /// The first spread: the cover, and what is in it.
    fn first(&mut self, ui: &mut Ui, o: &Open, i: usize, sheet: Rect, go: &mut usize) {
        let (ctx, p, t) = (ui.ctx().clone(), ui.painter().clone(), &tools()[i]);
        let half = Rect::from_min_max(sheet.min, pos2(sheet.center().x, sheet.bottom()));
        p.rect_filled(half, egui::CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, hex(t.glow));
        let g = p.layout_no_wrap(t.name.into(), font("g7", 54.0), DARK);
        let g = if g.size().x > COL { p.layout_no_wrap(t.name.into(), font("g7", 54.0 * COL / g.size().x), DARK) } else { g };
        p.galley(pos2(half.left() + LEFT - 2.0, half.top() + 56.0 - g.size().y / 2.0), g, DARK);
        let g = p.layout_job(job(&o.book.about, "g5", 16.0, 23.0, DARK, COL - 10.0));
        let low = half.top() + 96.0 + g.size().y;
        p.galley(pos2(half.left() + LEFT, half.top() + 96.0), g, DARK);
        let r = Rect::from_min_max(pos2(half.left() + LEFT, low + 28.0), half.max);
        // the whole width of the window when there is room for it, otherwise it runs out at the edge
        let s = self.picture_of(&ctx, i).size_vec2();
        let w = (r.height() * s.x / s.y).max(r.width());
        self.corner(&ctx, &p, i, r, w, 0);
        let n = o.book.chapters.len();
        let (cols, step) = if n > 14 { (2, 34.0) } else { (1, 31.0f32.min((sheet.height() - 2.0 * TOP) / n as f32)) };
        let rows = n.div_ceil(cols);
        for (c, ch) in o.book.chapters.iter().enumerate() {
            let w = COL / cols as f32;
            let at = sheet.min + vec2(RIGHT + (c / rows) as f32 * (w + 8.0), TOP + 14.0 + (c % rows) as f32 * step);
            let hit = ui.interact(Rect::from_min_size(at - vec2(8.0, step / 2.0), vec2(w, step)), Id::unique(("content", c)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &ch.title));
            let g = elide(&p, &ch.title, font("g7", if cols == 1 { 17.0 } else { 14.0 }), DARK, w - 6.0);
            let r = Align2::LEFT_CENTER.anchor_size(at, g.size());
            if hit.hovered() { p.hline(r.x_range(), r.bottom() + 0.5, Stroke::new(1.5, DARK)); }
            p.galley(r.min, g, DARK);
            if hit.clicked() { *go = o.spreads.iter().position(|s| s.chapter == c).map_or(0, |n| n + 1) }
        }
    }
    /// Pointing at a dot shows its words, pointing at words lights their dot.
    #[allow(clippy::too_many_arguments)]
    fn spread(&mut self, ui: &mut Ui, o: &Open, n: usize, sheet: Rect, light: Color32, live: bool, go: &mut usize) {
        let p = ui.painter_at(sheet);
        let s = &o.spreads[n - 1];
        let mouse = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|_| live);
        let over = |r: Rect| mouse.is_some_and(|m| r.contains(m));
        let mut lit: Option<(usize, &str)> = None;
        for t in &s.things { if let What::Item(i, ..) = &t.what && !i.d.is_empty() && over(Rect::from_min_size(sheet.min + t.at.to_vec2(), t.size).expand(5.0)) { lit = Some((t.group, &i.d)) } }
        let dots = |t: &Placed, pic: &Pic, k: f32| -> Vec<(String, Pos2, f32)> { pic.dots.iter().map(|(d, x, y)| (d.clone(), sheet.min + t.at.to_vec2() + vec2(*x, *y) * t.size, (12.0 * k).clamp(8.0, 11.0))).collect() };
        let mut note = None;
        for t in &s.things { if let What::Pic(pic, k) = &t.what { for (d, c, r) in dots(t, pic, *k) { if mouse.is_some_and(|m| m.distance(c) < r + 4.0) { note = Some((t.group, d, c, r)) } } } }
        for t in &s.things {
            let at = sheet.min + t.at.to_vec2();
            match &t.what {
                What::Link(c) => if link(ui, at + vec2(0.0, 16.0), Align2::LEFT_CENTER, &o.book.chapters[*c].title, font("g7", 17.0), DARK, false).clicked() { *go = o.spreads.iter().position(|s| s.chapter == *c).map_or(0, |n| n + 1) },
                What::Words(j) => { let g = p.layout_job(j.clone()); p.galley(at, g, DARK); }
                What::Item(i, j, inset) => {
                    let on = lit == Some((t.group, &i.d)) && !i.d.is_empty() || note.as_ref().is_some_and(|n| n.0 == t.group && n.1 == i.d);
                    if !i.d.is_empty() { dot(&p, at + vec2(12.0, 11.0), 12.0, &i.d, 12.0, if on { light } else { DARK }, if on { DARK } else { Color32::WHITE }) }
                    let g = p.layout_job(j.clone());
                    p.galley(at + vec2(*inset, 0.0), g, DARK);
                }
                What::Pic(pic, k) => {
                    let r = Rect::from_min_size(at, t.size);
                    match o.pics.get(&pic.file) {
                        Some(Some(tex)) => {
                            let [x, y, w, h] = pic.src;
                            // a crop may reach past the picture's edge; there the paper shows
                            let (a, b) = (pos2(x.max(0.0), y.max(0.0)), pos2((x + w).min(1.0), (y + h).min(1.0)));
                            let on = |q: Pos2| r.min + vec2((q.x - x) / w, (q.y - y) / h) * r.size();
                            p.image(tex.id(), Rect::from_min_max(on(a), on(b)), Rect::from_min_max(a, b), Color32::WHITE);
                        }
                        got => {
                            p.rect_filled(r, 0.0, hex(0xe6e2d8));
                            if got.is_some() { p.text(r.center(), Align2::CENTER_CENTER, "This picture needs a connection", font("g5", 14.0), GREY); }
                        }
                    }
                    p.rect_stroke(r, 0.0, Stroke::new(2.0, DARK), StrokeKind::Outside);
                    for (d, c, r) in dots(t, pic, *k) {
                        let on = lit == Some((t.group, d.as_str())) || note.as_ref().is_some_and(|n| n.0 == t.group && n.1 == d);
                        let r = if on { r + 2.5 } else { r };
                        // the ring keeps it visible on a dark plugin
                        p.circle_filled(c, r + if on { 2.5 } else { 1.3 }, if on { Color32::WHITE } else { PAPER });
                        dot(&p, c, r, &d, r * 1.05, if on { light } else { DARK }, if on { DARK } else { Color32::WHITE });
                    }
                }
            }
        }
        // the words of a dot whose own entry is on another spread
        if let Some((g, d, c, r)) = note && !s.things.iter().any(|t| t.group == g && matches!(&t.what, What::Item(i, ..) if i.d == d)) {
            let Some(i) = o.spreads.iter().filter(|q| q.chapter == s.chapter).flat_map(|q| &q.things).find_map(|t| match &t.what { What::Item(i, ..) if t.group == g && i.d == d => Some(i), _ => None }) else { return };
            let g = p.layout_job(entry(i, 270.0));
            let size = g.size() + vec2(28.0, 22.0);
            let x = (c.x - size.x / 2.0).clamp(sheet.left() + 8.0, sheet.right() - size.x - 8.0);
            let y = if c.y + r + 10.0 + size.y < sheet.bottom() - 6.0 { c.y + r + 10.0 } else { c.y - r - 10.0 - size.y };
            let b = Rect::from_min_size(pos2(x, y), size);
            p.rect(b, 8.0, Color32::WHITE, Stroke::new(2.0, DARK), StrokeKind::Inside);
            p.galley(b.min + vec2(14.0, 11.0), g, DARK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every manual fits its spreads: nothing outside the sheet, nothing on top of something else, every word and dot there.
    /// `BOOKS=<books.json>` looks at the site's own instead of the small one here.
    #[test]
    fn everything_has_its_place() {
        let json = std::env::var("BOOKS").map(|f| std::fs::read(f).unwrap()).unwrap_or_else(|_| include_bytes!("../tests/books.json").to_vec());
        let books = updater::book::parse(&json).unwrap();
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        let _ = ctx.run_ui(Default::default(), |_| {});
        let _ = ctx.run_ui(Default::default(), |ui| for tall in [520.0, 700.0, 860.0] {
            let mut names: Vec<_> = books.keys().collect();
            names.sort();
            for s in names {
                let b = &books[s];
                let v = lay(ui.painter(), b, tall);
                let mut thin = vec![];
                for (n, s2) in v.iter().enumerate() {
                    let r: Vec<Rect> = s2.things.iter().map(|t| Rect::from_min_size(t.at, t.size)).collect();
                    for (a, x) in r.iter().enumerate() {
                        assert!(x.left() >= LEFT - 0.5 && x.right() <= LEFT + WIDE + 0.5 && x.top() >= 0.0 && x.bottom() <= tall - 20.0, "{s} {tall}, spread {n}: {x:?} is outside");
                        for y in &r[a + 1..] { assert!(!x.shrink(0.5).intersects(y.shrink(0.5)), "{s} {tall}, spread {n}: {x:?} on {y:?}") }
                    }
                    let used: f32 = s2.things[1..].iter().map(|t| t.size.y * t.size.x).sum();
                    if used < 60000.0 { thin.push(format!("{} ({})", b.chapters[s2.chapter].title, s2.things.len() - 1)) }
                }
                let count = |f: fn(&What) -> bool| v.iter().flat_map(|s| &s.things).filter(|t| f(&t.what)).count();
                let bl = || b.chapters.iter().flat_map(|c| &c.blocks);
                assert_eq!(count(|w| matches!(w, What::Item(..))), bl().filter_map(|b| b.items.as_ref()).map(|i| i.len()).sum::<usize>(), "{s}");
                assert_eq!(count(|w| matches!(w, What::Pic(..))), bl().filter(|b| b.pic.is_some()).count(), "{s}");
                println!("{tall} {s}: {} spreads, thin: {}", v.len(), thin.join(", "));
            }
            let all: std::collections::BTreeSet<char> = String::from_utf8_lossy(&json).chars().filter(|c| !c.is_control()).collect();
            let miss: String = ui.fonts_mut(|f| all.iter().filter(|c| !f.has_glyph(&font("g5", 14.0), **c)).collect());
            println!("no glyph: {miss}");
        });
    }
}
