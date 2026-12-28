//! The tools of the menu bar: paths for WSL, conversions, addresses, and the programs that go with them.
use crate::state::*;
use crate::ui::*;
use harbor_core::i18n::tr;
use harbor_core::tools::Tool;
use harbor_core::{rect, Rect};

const PAD: f32 = 18.0;
const DROP: f32 = 92.0;
const RESULT: f32 = 78.0;
const LINE: f32 = 31.0;
const HEAD: f32 = 26.0;
const APP: f32 = 66.0;
const ROWS: usize = 5;
/// Looked for by the beginning of their names.
const PROGRAMS: [&str; 8] = ["kali-linux", "burp suite", "caido", "wireshark", "ghidra", "nmap", "zenmap", "docker desktop"];

fn programs(st: &State) -> Vec<&harbor_platform::apps::App> {
    let named = |p: &str| st.apps.iter().find(|a| a.name.to_lowercase().starts_with(p));
    PROGRAMS.iter().filter_map(|p| named(p)).take(6).collect()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let t = &st.tools;
    let mut h = PAD * 2.0 + 30.0 + DROP + HEAD + 7.0 * LINE;
    if t.result.is_some() {
        h += RESULT + 8.0;
    }
    if !t.addresses.is_empty() {
        h += HEAD + t.addresses.len().min(ROWS) as f32 * 28.0;
    }
    if !programs(st).is_empty() {
        h += 10.0 + APP;
    }
    (392.0, h.min(ctx.h - 60.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    ui.text(tr("Tools"), a.cut_top(24.0), 15.0, 600, c.text);
    a.cut_top(6.0);
    drop_card(ui, a.cut_top(DROP));

    head(ui, &mut a, tr("Convert what you copied"));
    let (enc, dec) = (tr("Encode"), tr("Decode"));
    let rows: [(&str, &[(&str, Tool)]); 7] = [
        (tr("Path"), &[("WSL", Tool::ToWsl), ("Windows", Tool::ToWindows)]),
        ("Base64", &[(enc, Tool::Base64), (dec, Tool::FromBase64)]),
        ("URL", &[(enc, Tool::Url), (dec, Tool::FromUrl)]),
        ("Hex", &[(enc, Tool::Hex), (dec, Tool::FromHex)]),
        ("IOC", &[("Defang", Tool::Defang), ("Refang", Tool::Refang)]),
        ("JWT", &[(dec, Tool::Jwt)]),
        ("SHA-256", &[(tr("Calculate"), Tool::Sha256)]),
    ];
    for (name, tools) in rows {
        let mut r = a.cut_top(LINE);
        ui.text(name, r.cut_left(96.0), 13.0, 400, c.dim);
        for ((label, tool), q) in tools.iter().zip(r.columns(tools.len(), 6.0)) {
            let q = q.inset(0.0, 2.5);
            ui.p.fill(q, 8.0, c.track);
            ui.center(label, q.inset(6.0, 0.0), 12.5, 600, c.text);
            ui.spot(q, &format!("{name}: {label}"), 8.0, Act::Tool(*tool));
        }
    }
    if let Some(said) = &st.tools.result {
        a.cut_top(8.0);
        let r = a.cut_top(RESULT);
        ui.card(r);
        let mut i = r.inset(12.0, 8.0);
        let (title, body, col) = match said {
            Ok(s) => (tr("Copied"), s.as_str(), c.good),
            Err(e) => (tr("That did not work"), e.as_str(), c.warn),
        };
        ui.text(title, i.cut_top(17.0), 12.0, 600, col);
        // The beginning is enough to see whether it is the right thing; all of it has been copied.
        let short: String = body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect();
        ui.p.clip(i);
        ui.para(&short, i, 12.0, c.text);
        ui.p.unclip();
    }
    if !st.tools.addresses.is_empty() {
        head(ui, &mut a, tr("My addresses"));
        for (name, ip) in st.tools.addresses.iter().take(ROWS) {
            let r = a.cut_top(28.0);
            let mut i = r;
            ui.p.icon(g::COPY, i.cut_right(18.0), 12.0, c.faint);
            i.cut_right(6.0);
            ui.right(ip, i.cut_right(118.0), 13.0, 600, c.text);
            ui.text(name, i, 13.0, 400, c.dim);
            ui.spot(r.inset(-8.0, 0.0), &format!("{name} {ip}"), 8.0, Act::Copy(ip.clone()));
        }
    }
    let list = programs(st);
    if !list.is_empty() {
        a.cut_top(10.0);
        for (app, r) in list.iter().zip(a.cut_top(APP).columns(6, 0.0)) {
            ui.picture(&IconRef::App(app.id.clone()), rect(r.cx() - 16.0, r.y + 7.0, 32.0, 32.0));
            ui.center(&app.name, rect(r.x + 1.0, r.y + 43.0, r.w - 2.0, 16.0), 10.5, 400, c.dim);
            ui.spot(r, &app.name, 10.0, Act::Launch(app.id.clone())).tip = Some(app.name.clone());
        }
    }
}

fn head(ui: &Ui, a: &mut Rect, s: &str) {
    let r = a.cut_top(HEAD);
    ui.text(s, rect(r.x, r.y + 5.0, r.w, r.h - 5.0), 12.0, 600, ui.c.faint);
}

/// Where files can be let go, and what became of the last ones.
fn drop_card(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 14.0, c.well);
    ui.p.stroke(r, 14.0, 1.0, if st.dropping { c.accent } else { c.track });
    let mut i = r.inset(14.0, 10.0);
    let Some(line) = st.tools.line.as_ref().filter(|_| !st.dropping) else {
        ui.p.icon(g::DOWNLOAD, i.cut_top(30.0), 20.0, c.accent);
        ui.center(tr("Drop files here"), i.cut_top(20.0), 13.0, 600, c.text);
        ui.center("C:\\Users\\…  →  /mnt/c/Users/…", i, 12.0, 400, c.dim);
        return;
    };
    ui.text(tr("Path for WSL copied"), i.cut_top(16.0), 12.0, 600, c.good);
    ui.text(line, i.cut_top(22.0), 12.5, 400, c.text);
    i.cut_top(4.0);
    let mut acts = vec![(tr("Copy"), Act::Copy(line.clone()))];
    if let Some(f) = st.tools.files.first() {
        acts.push(("SHA-256", Act::HashFile(f.clone())));
        acts.push((tr("Open in WSL"), Act::Wsl(f.clone())));
    }
    for ((label, act), q) in acts.iter().zip(i.columns(acts.len(), 6.0)) {
        ui.p.fill(q, 8.0, c.track);
        ui.center(label, q.inset(4.0, 0.0), 12.0, 600, c.text);
        ui.spot(q, label, 8.0, act.clone());
    }
}
