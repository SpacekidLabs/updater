//! The banner of a plugin that has just come out, and the smaller list under it.
use super::*;

pub const TALL: f32 = 244.0;
/// Where its picture begins and how wide the whole picture is; what is left of it lies under the words.
const PIC: f32 = 300.0;
const WIDE: f32 = 640.0;

fn mix(a: Color32, b: Color32, k: f32) -> Color32 { let c = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8; Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b())) }
/// A plate to press. `wide` = as wide as its words need. Gives back where it is, too.
fn plate(ui: &mut Ui, at: Pos2, s: &str, icon: bool, fill: Option<Color32>, id: Id) -> (Rect, bool) {
    let w = ui.painter().layout_no_wrap(s.into(), font("g7", 15.0), INK).size().x;
    let r = Rect::from_min_size(at, vec2((w + 48.0 + if icon { 12.0 } else { 0.0 }).round(), 46.0));
    let hit = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
    let (p, over) = (ui.painter(), hit.hovered());
    match fill {
        Some(c) => { p.rect_filled(r, 10.0, if over { mix(c, Color32::WHITE, 0.25) } else { c }); }
        None => { p.rect(r, 10.0, if over { Color32::from_white_alpha(26) } else { Color32::TRANSPARENT }, Stroke::new(1.5, INK.gamma_multiply(0.53)), StrokeKind::Inside); }
    }
    let x = r.center().x - w / 2.0 + if icon { 10.0 } else { 0.0 };
    if icon { let c = pos2(x - 14.0, r.center().y); p.add(Shape::convex_polygon(vec![c + vec2(-4.5, -6.0), c + vec2(5.0, 0.0), c + vec2(-4.5, 6.0)], INK, Stroke::NONE)); }
    p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, s, font("g7", 15.0), if fill.is_some() { ROOM } else { INK });
    (r, hit.clicked())
}

impl App {
    /// The plugin that is new, unless its banner was put away.
    pub fn new_one(&self) -> Option<usize> { news::newest(tools(), &self.out, news::today()).filter(|i| self.closed != tools()[*i].slug) }

    pub fn banner(&mut self, ui: &mut Ui, i: usize, r: Rect, go: &mut Vec<usize>, open: &mut Option<usize>) {
        let (ctx, t, light) = (ui.ctx().clone(), &tools()[i], hex(tools()[i].glow));
        let page = ui.interact(r, Id::unique("banner"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        page.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} is new", t.name)));
        let (p, dark) = (ui.painter().clone(), mix(ROOM, light, 0.03));
        glow(&p, r, light, 96);
        p.rect_filled(r, 12.0, dark);
        // the picture: its lower part, without the plugin's own top bar, up to the right edge
        let (tex, pic) = (self.picture_of(&ctx, i), Rect::from_min_max(pos2(r.left() + PIC, r.top()), r.max));
        let s = tex.size_vec2();
        let all = s * (WIDE / s.x).max(TALL / s.y);
        let up = (all.x * 0.047).min(all.y - TALL).max(0.0);
        let uv = Rect::from_min_max(pos2(1.0 - pic.width() / all.x, up / all.y), pos2(1.0, (up + TALL) / all.y));
        p.add(egui::epaint::RectShape::filled(pic, egui::CornerRadius { nw: 0, sw: 0, ne: 12, se: 12 }, Color32::WHITE).with_texture(tex.id(), uv));
        let mut m = egui::Mesh::default();
        for (x, a) in [(-1.0, 1.0), (0.0, 1.0), (100.0, 0.69), (250.0, 0.0)] { for y in [pic.top(), pic.bottom()] { m.colored_vertex(pos2(pic.left() + x, y), dark.gamma_multiply(a)) } }
        for k in [0, 2, 4] { m.add_triangle(k, k + 1, k + 2); m.add_triangle(k + 1, k + 2, k + 3) }
        p.add(m);

        // what is happening to it
        let step = self.steps.get(&i).filter(|_| !self.was.contains_key(&i)).cloned();
        let have = if step == Some(Step::Done) { self.newest(i).map(|n| n.version.clone()) } else { self.have(i).map(str::to_string) };
        let x = r.left() + 24.0;
        let when = match &have { Some(v) => format!("New, {v} is installed"), None => format!("New, {}", day(news::since(t, &self.out[i]))) };
        p.text(pos2(x, r.top() + 30.0), Align2::LEFT_CENTER, when, font("g7", 14.0), light);
        let wide = p.layout_no_wrap(t.name.into(), font("g7", 60.0), INK).size().x;
        p.text(pos2(x - 3.0, r.top() + 73.0), Align2::LEFT_CENTER, t.name, font("g7", 60.0 * (300.0 / wide).min(1.0)), INK);
        let (words, ink) = match &step {
            Some(Step::Failed(e)) => (e.clone(), RED),
            Some(Step::Ready | Step::Installing) => ("macOS asks for your password once.".into(), INK),
            _ => (news::about(t, &self.out[i]), INK),
        };
        // two lines, or three smaller ones
        let say = |size: f32, line: f32, rows: usize| { let mut j = egui::text::LayoutJob::simple(words.clone(), font("g5", size), ink, 312.0); for s in &mut j.sections { s.format.line_height = Some(line) } j.wrap.max_rows = rows; j.wrap.overflow_character = Some('…'); p.layout_job(j) };
        let mut g = say(15.5, 22.0, 9);
        if g.rows.len() > 2 { g = say(14.0, 19.0, 3) }
        p.galley(pos2(x, r.top() + if g.rows.len() > 2 { 109.0 } else { 112.0 }), g, ink);

        let at = pos2(x, r.bottom() - 68.0);
        let active = self.running && self.steps.contains_key(&i) && step.is_some() && step != Some(Step::Done);
        if active {
            let (b, all) = (Rect::from_min_size(at, vec2(190.0, 46.0)), self.size(&[i]).max(1));
            let (part, s) = match &step { Some(Step::Loading(n)) => (*n as f32 / all as f32, format!("{} of {} MB", mb(*n), mb(all))), Some(Step::Ready) => (1.0, "Downloaded".into()), Some(Step::Installing) => (1.0, "Installing…".into()), _ => (0.0, "Waiting".into()) };
            p.rect_filled(b, 10.0, LINE);
            let cut = Rect::from_min_size(b.min, vec2(b.width() * part.clamp(0.0, 1.0), b.height()));
            p.with_clip_rect(cut.intersect(p.clip_rect())).rect_filled(b, 10.0, light);
            for (c, ink) in [(Rect::from_min_max(pos2(cut.right(), b.top()), b.max), INK), (cut, ROOM)] { p.with_clip_rect(c.intersect(p.clip_rect())).text(b.center(), Align2::CENTER_CENTER, &s, font("g7", 15.0), ink); }
            // an install that has begun is not cut off
            if !matches!(step, Some(Step::Installing)) && plate(ui, pos2(b.right() + 10.0, at.y), "Stop", false, None, Id::unique("banner stop")).1 { self.stop.store(true, Relaxed) }
        } else {
            let main = Id::unique("banner main");
            let b = if have.is_none() {
                let (b, hit) = plate(ui, at, &if matches!(step, Some(Step::Failed(_))) { "Try again".to_string() } else { format!("Get {}", t.name) }, false, Some(if self.running { light.gamma_multiply(0.5) } else { light }), main);
                if hit && !self.running { *go = vec![i] }
                b
            } else if self.books.contains_key(t.slug) {
                let (b, hit) = plate(ui, at, "Read the manual", false, Some(light), main);
                if hit { self.open_book(&ctx, i) }
                b
            } else {
                let (b, hit) = plate(ui, at, &format!("About {}", t.name), false, Some(light), main);
                if hit { *open = Some(i) }
                b
            };
            if !t.video.is_empty() && plate(ui, pos2(b.right() + 10.0, at.y), "Video", true, None, Id::unique("banner video")).1 { news::watch(&self.at, t.video) }
        }
        if page.clicked() { *open = Some(i) }

        // put away for good; the plugin then stands in the list like the others
        if !active {
            let c = pos2(r.right() - 19.0, r.top() + 21.0);
            let hit = ui.interact(Rect::from_center_size(c, vec2(32.0, 32.0)), Id::unique("banner close"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Put this away"));
            p.circle_filled(c, 11.0, if hit.hovered() { INK } else { ROOM });
            let s = Stroke::new(1.8, if hit.hovered() { ROOM } else { INK });
            for d in [vec2(4.4, 4.4), vec2(4.4, -4.4)] { p.line_segment([c - d, c + d], s); }
            if hit.clicked() { self.closed = t.slug.into(); news::close(&self.at, t.slug) }
        }
    }

    /// The summary as one line: how many, how much, and the one button for all of them.
    pub fn tally(&mut self, ui: &mut Ui, r: Rect, todo: &[usize], go: &mut Vec<usize>) {
        let (p, c) = (ui.painter().clone(), r.center().y);
        let b = Rect::from_min_size(pos2(r.right() - 180.0, r.top() + 2.0), vec2(180.0, 42.0));
        let line = |n: String, a: String, d: String| {
            let x = if n.is_empty() { r.left() } else { p.text(pos2(r.left() - 1.0, c), Align2::LEFT_CENTER, n, font("g7", 34.0), INK).right() + 9.0 };
            let y = if x > r.left() { c + 4.0 } else { c };
            let x = if a.is_empty() { x } else { p.text(pos2(x, y), Align2::LEFT_CENTER, a, font("g5", 16.0), INK).right() + 5.0 };
            p.text(pos2(x, y), Align2::LEFT_CENTER, d, font("g5", 16.0), DIM);
        };
        // the new plugin shows its own progress in the banner; this line is about the others
        let new = self.new_one();
        let jobs: Vec<usize> = self.jobs.iter().copied().filter(|i| new != Some(*i) || self.was.contains_key(i)).collect();
        let running = self.running && !jobs.is_empty();
        if self.password && running { line(String::new(), "Installing.".into(), "macOS asks for your password once".into()) }
        else if running {
            let now = jobs.iter().filter(|i| matches!(self.steps.get(i), Some(Step::Ready | Step::Loading(_) | Step::Failed(_)))).count().max(1);
            let part = jobs.iter().find_map(|i| match self.steps.get(i) { Some(Step::Loading(n)) => Some(format!("{} of {} MB", mb(*n), mb(self.size(&[*i])))), _ => None }).unwrap_or_else(|| "almost there".into());
            line(now.to_string(), format!("of {},", jobs.len()), part);
            let more = jobs.iter().any(|i| matches!(self.steps.get(i), Some(Step::Waiting | Step::Loading(_) | Step::Ready)));
            if more && button(ui, b, "Stop", false, 15.0, Id::unique("stop")).clicked() { self.stop.store(true, Relaxed) }
        } else if todo.is_empty() { line(String::new(), "Everything is up to date".into(), String::new()) }
        else {
            line(todo.len().to_string(), if todo.len() == 1 { "update," } else { "updates," }.into(), format!("{} MB", mb(self.size(todo))));
            // one run at a time
            if !self.running && button(ui, b, if todo.len() == 1 { "Update" } else { "Update all" }, true, 15.0, Id::unique("all")).clicked() { *go = todo.to_vec() }
        }
    }

    /// A plugin with an update, in a small window: the button is an arrow, and what is happening stands where the versions were.
    pub fn waits_small(&mut self, ui: &mut Ui, i: usize, r: Rect, over: bool, go: &mut Vec<usize>) {
        let (p, t, step) = (ui.painter().clone(), self.picture_of(ui.ctx(), i), self.steps.get(&i).cloned());
        window(&p, &t, r, 7.0, self.lit(i));
        let Some(new) = self.newest(i).cloned() else { return };
        let (light, low) = (hex(tools()[i].glow), pos2(r.left(), r.bottom() + 35.0));
        let idle = !self.running && step != Some(Step::Done);
        let room = r.width() - if idle { 40.0 } else { 0.0 };
        let g = elide(&p, tools()[i].name, font("g7", 14.0), INK, room);
        p.galley(pos2(r.left(), r.bottom() + 17.0 - g.size().y / 2.0), g, INK);
        let say = |x: f32, s: &str, c: Color32| { p.text(low + vec2(x, 0.0), Align2::LEFT_CENTER, s, font("g5", 12.5), c); };
        match &step {
            Some(Step::Done) => { tick(&p, low + vec2(6.0, 0.0), 0.9, light); say(17.0, "Updated", light) }
            Some(Step::Failed(e)) => {
                let g = elide(&p, e, font("g5", 12.5), RED, room);
                let at = Rect::from_min_size(pos2(low.x, low.y - g.size().y / 2.0), g.size());
                p.galley(at.min, g, RED);
                ui.interact(at, Id::unique(("why", i)), Sense::hover()).on_hover_text(e);
            }
            Some(Step::Loading(n)) => say(0.0, &format!("{:.0} %", *n as f32 / self.size(&[i]).max(1) as f32 * 100.0), INK),
            Some(Step::Ready) => say(0.0, "Downloaded", DIM),
            Some(Step::Installing) => say(0.0, "Installing…", INK),
            Some(Step::Waiting) if self.running => say(0.0, "Waiting", DIM),
            _ => versions(&p, low, self.have(i), &new.version, ("g5", "g7"), 12.5, DIM, light),
        }
        if !idle { return }
        let b = Rect::from_min_size(pos2(r.right() - 32.0, r.bottom() + 10.0), vec2(32.0, 30.0));
        let hit = button(ui, b, "", over, 13.0, Id::unique(("update", i)));
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Update {}", tools()[i].name)));
        let (c, s) = (b.center(), Stroke::new(1.8, if over { ROOM } else { INK }));
        p.line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], s);
        p.add(Shape::line(vec![c + vec2(-4.2, 0.8), c + vec2(0.0, 5.0), c + vec2(4.2, 0.8)], s));
        if hit.clicked() { *go = vec![i] }
    }
}
