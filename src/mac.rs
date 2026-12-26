//! What only macOS can do: choosing a file, a picture file on the clipboard, a screenshot; and for the owner's own copy the
//! menu bar, notifications and starting with the Mac. Everything here runs on the main thread. What the window has to do
//! about it is put on a list (`take`), which it reads also while it is hidden.
use block2::{Block, RcBlock};
use eframe::egui;
use objc2::{AnyThread, class, define_class, msg_send, rc::Retained, runtime::{AnyObject, Bool, NSObject}, sel};
use std::{ffi::{CStr, CString, c_char}, path::{Path, PathBuf}, sync::{Mutex, OnceLock, atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed}}};

#[link(name = "UserNotifications", kind = "framework")] unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")] unsafe extern "C" { fn CGPreflightScreenCaptureAccess() -> bool; fn CGRequestScreenCaptureAccess() -> bool; }

pub enum Cmd {
    Files(Vec<PathBuf>),
    /// The messages, and which.
    Open(Option<String>), Plugins, UpdateAll, Notify, Leave, Quit,
    /// Cmd-Q or Quit in the Dock, before the question about updates was ever asked.
    Ask,
    /// macOS doesn't let the app notify.
    Denied,
}
/// The notification about updates, among those about messages.
const UPDATES: &str = "updates";
static CMDS: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
static CTX: OnceLock<egui::Context> = OnceLock::new();
/// The status item in the menu bar, once it is there. It is never taken down before the app ends.
static ITEM: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
static CENTER: AtomicBool = AtomicBool::new(false);
/// Quitting has to wait for a question.
static ASK: AtomicBool = AtomicBool::new(false);
static LOGIN: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);

pub fn start(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
    // winit's delegate has no word on quitting or on being opened again, so it gets both
    extern "C-unwind" fn again(_: *mut AnyObject, _: objc2::runtime::Sel, _: *mut AnyObject, _: Bool) -> Bool { show(); if let Some(c) = CTX.get() { c.request_repaint() } Bool::NO }
    extern "C-unwind" fn may_quit(_: *mut AnyObject, _: objc2::runtime::Sel, _: *mut AnyObject) -> usize {
        // a Mac that shuts down, restarts or logs out says so ('why?') and is not to be held up
        let why: *mut AnyObject = unsafe {
            let m: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let e: *mut AnyObject = msg_send![&*m, currentAppleEvent];
            if e.is_null() { e } else { msg_send![e, attributeDescriptorForKeyword: 0x7768_793Fu32] }
        };
        if ASK.swap(false, Relaxed) && why.is_null() { put(Cmd::Ask); 0 } else { 1 }
    }
    // Safety: the signatures are the ones macOS declares: NSUInteger (id, SEL, id) and BOOL (id, SEL, id, BOOL)
    unsafe {
        let d: *mut AnyObject = msg_send![&*app(), delegate];
        if d.is_null() { return }
        let f: objc2::runtime::Imp = std::mem::transmute(may_quit as extern "C-unwind" fn(*mut AnyObject, objc2::runtime::Sel, *mut AnyObject) -> usize);
        objc2::ffi::class_addMethod((*d).class() as *const _ as *mut _, sel!(applicationShouldTerminate:), f, c"Q@:@".as_ptr());
        let g: objc2::runtime::Imp = std::mem::transmute(again as extern "C-unwind" fn(*mut AnyObject, objc2::runtime::Sel, *mut AnyObject, Bool) -> Bool);
        objc2::ffi::class_addMethod((*d).class() as *const _ as *mut _, sel!(applicationShouldHandleReopen:hasVisibleWindows:), g, if cfg!(target_arch = "x86_64") { c"c@:@c" } else { c"B@:@B" }.as_ptr());
    }
}
pub fn ask_before_quit(yes: bool) { ASK.store(yes, Relaxed) }
pub fn take() -> Vec<Cmd> { std::mem::take(&mut *CMDS.lock().unwrap_or_else(|e| e.into_inner())) }
fn put(c: Cmd) { CMDS.lock().unwrap_or_else(|e| e.into_inner()).push(c); if let Some(c) = CTX.get() { c.request_repaint() } }

fn ns(s: &str) -> Retained<AnyObject> {
    let c = CString::new(s.replace('\0', "")).unwrap_or_default();
    // Safety: a C string that lives through the call
    unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
}
/// Safety: `s` is an NSString or nil.
unsafe fn text(s: *mut AnyObject) -> String { unsafe { if s.is_null() { return String::new() } let c: *const c_char = msg_send![s, UTF8String]; if c.is_null() { String::new() } else { CStr::from_ptr(c).to_string_lossy().into_owned() } } }
fn app() -> Retained<AnyObject> { unsafe { msg_send![class!(NSApplication), sharedApplication] } }

pub fn hide() { unsafe { let _: () = msg_send![&*app(), hide: None::<&AnyObject>]; } }
/// Hidden, and out of the Dock too: only the menu bar is left.
pub fn away() { hide(); policy(1) }
fn policy(p: isize) { unsafe { let a = app(); let now: isize = msg_send![&*a, activationPolicy]; if now != p { let _: Bool = msg_send![&*a, setActivationPolicy: p]; } } }
/// Opened from the Dock, the Finder or Spotlight while it was only in the menu bar: it has its place in the Dock again.
pub fn back() { if front() { policy(0) } }
pub fn show() {
    policy(0);
    unsafe {
        let a = app();
        let _: () = msg_send![&*a, unhide: None::<&AnyObject>];
        // after a start with the Mac the window was never in front, and unhiding alone leaves it out
        window(|w| { let _: () = msg_send![w, makeKeyAndOrderFront: None::<&AnyObject>]; });
        let _: () = msg_send![&*a, activateIgnoringOtherApps: Bool::YES];
    }
}
fn window(f: impl Fn(*mut AnyObject)) { unsafe {
    let v: Retained<AnyObject> = msg_send![&*app(), windows];
    let n: usize = msg_send![&*v, count];
    for k in 0..n { let w: *mut AnyObject = msg_send![&*v, objectAtIndex: k]; if text(msg_send![w, title]) == "SpaceKidLabs" { f(w) } }
} }
pub fn front() -> bool { unsafe { let a = app(); let (on, away): (Bool, Bool) = (msg_send![&*a, isActive], msg_send![&*a, isHidden]); on.as_bool() && !away.as_bool() } }

/// Safety: `v` is an NSArray of NSURL.
unsafe fn paths(v: *mut AnyObject) -> Vec<PathBuf> { unsafe {
    if v.is_null() { return vec![] }
    let n: usize = msg_send![v, count];
    (0..n).map(|k| { let u: *mut AnyObject = msg_send![v, objectAtIndex: k]; text(msg_send![u, path]) }).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
} }
/// macOS's own window for choosing files, down from the title bar.
pub fn choose() {
    // Safety: main thread, live objects; the block keeps the panel until it is answered
    unsafe {
        let panel: Retained<AnyObject> = msg_send![class!(NSOpenPanel), openPanel];
        let _: () = msg_send![&*panel, setAllowsMultipleSelection: Bool::YES];
        let kinds: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: &*ns("public.image")];
        let _: () = msg_send![&*panel, setAllowedFileTypes: &*kinds];
        let _: () = msg_send![&*panel, setPrompt: &*ns("Add")];
        let win: *mut AnyObject = msg_send![&*app(), mainWindow];
        if win.is_null() { return }
        let p = panel.clone();
        let done = RcBlock::new(move |r: isize| if r == 1 { let v = paths(msg_send![&*p, URLs]); if !v.is_empty() { put(Cmd::Files(v)) } });
        let _: () = msg_send![&*panel, beginSheetModalForWindow: win, completionHandler: &*done];
    }
}
/// Files copied in the Finder. A paste would otherwise only be their names.
pub fn copied() -> Vec<PathBuf> {
    unsafe {
        let board: Retained<AnyObject> = msg_send![class!(NSPasteboard), generalPasteboard];
        let kind: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: class!(NSURL)];
        let only: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionaryWithObject: &*{ let y: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithBool: Bool::YES]; y }, forKey: &*ns("NSPasteboardURLReadingFileURLsOnlyKey")];
        paths(msg_send![&*board, readObjectsForClasses: &*kind, options: &*only])
    }
}
/// Whether this app may take a screenshot; asks for it when not.
pub fn may_shoot() -> bool { unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() } }

// ---- the owner's copy ----
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SKLInbox"]
    struct Inbox;
    impl Inbox {
        #[unsafe(method(pick:))] fn pick(&self, item: *mut AnyObject) {
            let n: isize = unsafe { msg_send![item, tag] };
            let Some(c) = PICKS.get(n as usize).map(|c| c()) else { return };
            if matches!(c, Cmd::Plugins | Cmd::UpdateAll | Cmd::Open(_)) { show() }
            put(c)
        }
        #[unsafe(method(login:))] fn login(&self, item: *mut AnyObject) {
            if let Some((home, app)) = &*LOGIN.lock().unwrap_or_else(|e| e.into_inner()) { let on = !with_the_mac(home); set_with_the_mac(home, app, on); unsafe { let _: () = msg_send![item, setState: on as isize]; } }
        }
        // the window decides whether to tell; what it tells is shown, also when another of its pages is in front
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(&self, _: *mut AnyObject, _: *mut AnyObject, how: &Block<dyn Fn(usize)>) { how.call((2 | 16,)) } // sound, banner
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(&self, _: *mut AnyObject, r: *mut AnyObject, done: &Block<dyn Fn()>) {
            let id = unsafe { let n: *mut AnyObject = msg_send![r, notification]; let q: *mut AnyObject = msg_send![n, request]; let c: *mut AnyObject = msg_send![q, content]; text(msg_send![c, threadIdentifier]) };
            show();
            put(if id == UPDATES { Cmd::Plugins } else { Cmd::Open(Some(id).filter(|i| !i.is_empty())) });
            done.call(());
        }
    }
);
/// One for the whole run: neither menus nor the notification center hold on to it.
fn target() -> &'static AnyObject {
    static T: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
    if T.load(Relaxed).is_null() { let t: Retained<Inbox> = unsafe { msg_send![Inbox::alloc(), init] }; T.store(Retained::into_raw(t).cast(), Relaxed) }
    unsafe { &*T.load(Relaxed) }
}
/// The logo as a menu bar icon: black on clear, macOS colours it.
fn icon(mark: &[egui::Pos2]) -> Option<Retained<AnyObject>> {
    const N: u32 = 44;
    let at: Vec<egui::Pos2> = mark.iter().map(|q| egui::pos2((q.x - 32.0) * 0.72 + 22.0, (q.y - 32.0) * 0.72 + 22.0)).collect();
    let im = image::RgbaImage::from_fn(N, N, |x, y| {
        let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
        let d = (0..at.len()).map(|k| { let (a, b) = (at[k], at[(k + 1) % at.len()]); let v = b - a; let t = ((p - a).dot(v) / v.length_sq().max(1e-6)).clamp(0.0, 1.0); (p - a - v * t).length() }).fold(f32::MAX, f32::min);
        image::Rgba([0, 0, 0, ((1.9 - d).clamp(0.0, 1.0) * 255.0) as u8])
    });
    let mut png = std::io::Cursor::new(vec![]);
    im.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let png = png.into_inner();
    unsafe {
        let data: Retained<AnyObject> = msg_send![class!(NSData), dataWithBytes: png.as_ptr().cast::<std::ffi::c_void>(), length: png.len()];
        let im: Option<Retained<AnyObject>> = { let a: objc2::rc::Allocated<AnyObject> = msg_send![class!(NSImage), alloc]; msg_send![a, initWithData: &*data] };
        let im = im?;
        let _: () = msg_send![&*im, setSize: Size { w: 22.0, h: 22.0 }];
        let _: () = msg_send![&*im, setTemplate: Bool::YES];
        Some(im)
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Size { w: f64, h: f64 }
// Safety: the layout of CGSize
unsafe impl objc2::encode::Encode for Size { const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]); }

/// What the menu bar shows.
#[derive(Clone, Default, PartialEq)]
pub struct Bar {
    /// Updates that wait, in words, and how many.
    pub words: String, pub updates: usize,
    /// Only for the owner: messages without an answer.
    pub messages: Option<usize>,
    pub notify: bool,
    /// The app is not running from a place it could be started from with the Mac.
    pub no_login: bool,
}
const PICKS: [fn() -> Cmd; 6] = [|| Cmd::Plugins, || Cmd::UpdateAll, || Cmd::Open(None), || Cmd::Notify, || Cmd::Leave, || Cmd::Quit];

/// The logo in the menu bar with how many things wait, and its menu. Again after every change.
pub fn menu_bar(mark: &[egui::Pos2], bar: &Bar, home: &Path, bundle: Option<&Path>) {
    *LOGIN.lock().unwrap_or_else(|e| e.into_inner()) = bundle.map(|b| (home.into(), b.into()));
    unsafe {
        if ITEM.load(Relaxed).is_null() {
            let bar: Retained<AnyObject> = msg_send![class!(NSStatusBar), systemStatusBar];
            let item: Retained<AnyObject> = msg_send![&*bar, statusItemWithLength: -1.0f64];
            let b: *mut AnyObject = msg_send![&*item, button];
            if let Some(i) = icon(mark) { let _: () = msg_send![b, setImage: &*i]; let _: () = msg_send![b, setImagePosition: 2isize]; } // the number stands right of it
            ITEM.store(Retained::into_raw(item), Relaxed);
        }
        let item = ITEM.load(Relaxed);
        let b: *mut AnyObject = msg_send![item, button];
        let n = bar.updates + bar.messages.unwrap_or(0);
        let _: () = msg_send![b, setTitle: &*ns(&if n > 0 { format!(" {n}") } else { String::new() })];
        let menu: Retained<AnyObject> = msg_send![class!(NSMenu), new];
        // `pick`: a place in PICKS
        let add = |title: &str, act: Option<objc2::runtime::Sel>, pick: isize| -> Retained<AnyObject> {
            let i: Retained<AnyObject> = msg_send![&*menu, addItemWithTitle: &*ns(title), action: act, keyEquivalent: &*ns("")];
            if act.is_some() { let _: () = msg_send![&*i, setTarget: target()]; let _: () = msg_send![&*i, setTag: pick]; }
            i
        };
        let line = || { let l: Retained<AnyObject> = msg_send![class!(NSMenuItem), separatorItem]; let _: () = msg_send![&*menu, addItem: &*l]; };
        add(&bar.words, None, 0);
        if bar.updates > 0 { add(if bar.updates == 1 { "Update" } else { "Update All" }, Some(sel!(pick:)), 1); }
        add("Open SpaceKidLabs", Some(sel!(pick:)), 0);
        line();
        if let Some(n) = bar.messages {
            add(&match n { 0 => "No messages waiting".into(), 1 => "1 message waiting".into(), n => format!("{n} messages waiting") }, None, 0);
            add("Open Messages", Some(sel!(pick:)), 2);
            line();
        }
        let l = add("Notify Me About Updates", Some(sel!(pick:)), 3);
        let _: () = msg_send![&*l, setState: bar.notify as isize];
        if !bar.no_login { let l = add("Start with the Mac", Some(sel!(login:)), 0); let _: () = msg_send![&*l, setState: with_the_mac(home) as isize]; }
        // the owner's copy always stays
        if bar.messages.is_none() { let l = add("Stay in the Menu Bar", Some(sel!(pick:)), 4); let _: () = msg_send![&*l, setState: 1isize]; }
        line();
        add("Quit SpaceKidLabs", Some(sel!(pick:)), 5);
        let _: () = msg_send![item, setMenu: &*menu];
    }
}
/// macOS slows down an app without a window to look at; messages would come late.
pub fn stay_awake() { unsafe {
    let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
    let on: Retained<AnyObject> = msg_send![&*info, beginActivityWithOptions: 0x00EF_FFFFu64, reason: &*ns("Looking for messages")];
    let _ = Retained::into_raw(on);
} }
/// The window can't be seen until it was hidden once: started with the Mac, it would flash up.
pub fn unseen(yes: bool) { window(|w| unsafe { let _: () = msg_send![w, setAlphaValue: if yes { 0.0f64 } else { 1.0 }]; }) }

/// For tests: picks a menu item, or closes the window with "close"; gives back how the menu bar looks.
pub fn press(what: &str) -> String {
    unsafe {
        let a = app();
        if what == "close" { window(|w| { let _: () = msg_send![w, performClose: None::<&AnyObject>]; }) }
        if what == "cmd-q" { let _: () = msg_send![&*a, performSelector: sel!(terminate:), withObject: None::<&AnyObject>, afterDelay: 0.05f64]; }
        let item = ITEM.load(Relaxed);
        if item.is_null() { return "no menu bar".into() }
        let (b, m): (*mut AnyObject, *mut AnyObject) = (msg_send![item, button], msg_send![item, menu]);
        let n: isize = msg_send![m, numberOfItems];
        let mut out = format!("[{}]", text(msg_send![b, title]));
        for k in 0..n { let i: *mut AnyObject = msg_send![m, itemAtIndex: k]; let (t, on): (String, isize) = (text(msg_send![i, title]), msg_send![i, state]); out += &format!(" | {t}{}", if on == 1 { " (on)" } else { "" }); if t == what { let _: () = msg_send![m, performActionForItemAtIndex: k]; } }
        let hidden: Bool = msg_send![&*a, isHidden];
        out + if hidden.as_bool() { " ; hidden" } else { " ; showing" }
    }
}
pub fn menu_bar_gone() {
    let i = ITEM.swap(std::ptr::null_mut(), Relaxed);
    if !i.is_null() { unsafe { let bar: Retained<AnyObject> = msg_send![class!(NSStatusBar), systemStatusBar]; let _: () = msg_send![&*bar, removeStatusItem: i]; } }
}

/// macOS asks the user once whether the app may notify. `say`: tell the window when it may not. Only a real app bundle has a notification center; a bare binary would be stopped by macOS.
pub fn notifications(say: bool) {
    unsafe {
        let c: Retained<AnyObject> = msg_send![class!(UNUserNotificationCenter), currentNotificationCenter];
        let _: () = msg_send![&*c, setDelegate: target()];
        let done = RcBlock::new(move |yes: Bool, _: *mut AnyObject| if say && !yes.as_bool() { put(Cmd::Denied) });
        let _: () = msg_send![&*c, requestAuthorizationWithOptions: 2usize | 4, completionHandler: &*done]; // sound, alert
        CENTER.store(true, Relaxed);
    }
}
/// `id`: the conversation, None for updates.
pub fn notify(id: Option<&str>, title: &str, words: &str) {
    let id = id.unwrap_or(UPDATES);
    if !CENTER.load(Relaxed) { return }
    unsafe {
        let c: Retained<AnyObject> = msg_send![class!(UNUserNotificationCenter), currentNotificationCenter];
        let n: Retained<AnyObject> = msg_send![class!(UNMutableNotificationContent), new];
        let _: () = msg_send![&*n, setTitle: &*ns(title)];
        let _: () = msg_send![&*n, setBody: &*ns(words)];
        let _: () = msg_send![&*n, setThreadIdentifier: &*ns(id)];
        let s: Retained<AnyObject> = msg_send![class!(UNNotificationSound), defaultSound];
        let _: () = msg_send![&*n, setSound: &*s];
        let name = format!("{id}-{}", updater::messages::now());
        let r: Retained<AnyObject> = msg_send![class!(UNNotificationRequest), requestWithIdentifier: &*ns(&name), content: &*n, trigger: None::<&AnyObject>];
        let _: () = msg_send![&*c, addNotificationRequest: &*r, withCompletionHandler: None::<&Block<dyn Fn(*mut AnyObject)>>];
    }
}

fn agent(home: &Path) -> PathBuf { home.join("Library/LaunchAgents/com.spacekidlabs.updater.plist") }
pub fn with_the_mac(home: &Path) -> bool { agent(home).exists() }
/// Opens the app hidden when the user signs in.
pub fn set_with_the_mac(home: &Path, app: &Path, on: bool) {
    let f = agent(home);
    if !on { let _ = std::fs::remove_file(f); return }
    let app = app.display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let list: String = ["/usr/bin/open", "-a", &app, "--args", "--background"].iter().map(|a| format!("<string>{a}</string>")).collect();
    let _ = std::fs::create_dir_all(f.parent().unwrap_or(home));
    let _ = std::fs::write(f, format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>com.spacekidlabs.updater</string><key>ProgramArguments</key><array>{list}</array><key>RunAtLoad</key><true/></dict></plist>\n"));
}
