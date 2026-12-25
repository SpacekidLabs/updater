//! The released tools. A new release needs one line here.
pub struct Tool {
    pub slug: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    /// The file name without .vst3 / .clap / .component / .app
    pub file: &'static str,
    pub app: bool,
    /// Its own light in the dark window.
    pub glow: u32,
    pub shot: &'static [u8],
    pub thumb: &'static [u8],
}
macro_rules! tool {
    ($slug:literal, $name:literal, $repo:literal, $file:literal, $app:literal, $glow:literal) => {
        Tool { slug: $slug, name: $name, repo: $repo, file: $file, app: $app, glow: $glow, shot: include_bytes!(concat!("../assets/shots/", $slug, ".jpg")), thumb: include_bytes!(concat!("../assets/shots/", $slug, "-s.jpg")) }
    };
}
pub static TOOLS: [Tool; 12] = [
    tool!("alias", "ALIAS", "alias", "ALIAS", false, 0xff5d63),
    tool!("alias-filter", "ALIAS FILTER", "alias-filter", "ALIAS FILTER", false, 0x6f8bff),
    tool!("bird", "BIRD", "bird-synth", "BIRD", false, 0x5fd0a8),
    tool!("coil", "COIL", "coil", "COIL", false, 0xff7a45),
    tool!("fax", "FAX", "fax", "FAX", false, 0x38cdbb),
    // GENDY's bundles are still called GENDY-1.
    tool!("gendy", "GENDY", "gendy", "GENDY-1", false, 0x8fdcf7),
    tool!("granular-drums", "Granular Drums", "granular-drums", "Granular Drums", false, 0xffd24f),
    tool!("odd-diode", "ODD DIODE", "odd-diode", "ODD DIODE", false, 0xb79cf0),
    tool!("phaser", "PHASER", "phaser", "PHASER", false, 0xc9e368),
    tool!("pv-synth", "PV Synth", "pv-synth", "PV Synth", false, 0xffb84d),
    tool!("squigs", "Squigs", "squigs", "Squigs", true, 0xc9c9cf),
    tool!("weird-fuzz", "WEIRD FUZZ", "weird-fuzz", "WEIRD FUZZ", false, 0xff6a4f),
];
