use crate::uia::Node;
use std::fmt::Write;
use windows::Win32::Foundation::RECT;

pub(crate) fn dip_box_to_a_tenth((x, y, w, h): crate::ui::canvas::Bx) -> String {
    format!("{x:.1} {y:.1} {w:.1} {h:.1}")
}

pub(crate) fn what_narrator_hears(n: &Node) -> String {
    let mut s = format!("{} {:?}", n.role.0, n.name);
    if !n.help.is_empty() {
        let _ = write!(s, " help {:?}", n.help);
    }
    for (on, word) in [(n.greyed, " greyed"), (n.focusable, " focusable"), (n.focused, " focused")] {
        if on {
            s.push_str(word);
        }
    }
    if let Some(on) = n.toggled {
        let _ = write!(s, " toggled {on}");
    }
    if let Some(v) = &n.value {
        let _ = write!(s, " value {v:?}");
    }
    if let Some(on) = n.selected {
        let _ = write!(s, " selected {on}");
    }
    if n.rect != RECT::default() {
        let r = n.rect;
        let _ = write!(s, " rect {} {} {} {}", r.left, r.top, r.right, r.bottom);
    }
    if !n.kids.is_empty() {
        let _ = write!(s, " [{}]", n.kids.iter().map(what_narrator_hears).collect::<Vec<_>>().join("; "));
    }
    s
}

fn fnv1a_same_on_every_build(s: &str) -> u64 {
    s.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

pub(crate) fn check(name: &str, got: &str) {
    let kept = match name {
        "settings_page" => include_str!("snapshot/settings_page.txt"),
        "welcome" => include_str!("snapshot/welcome.txt"),
        "whats_new" => include_str!("snapshot/whats_new.txt"),
        _ => panic!("no kept snapshot named {name}"),
    };
    let mut states: Vec<(&str, String)> = vec![];
    for line in got.lines() {
        match (line.strip_prefix("== "), states.last_mut()) {
            (Some(title), _) => states.push((title, String::new())),
            (None, Some((_, body))) => {
                body.push_str(line);
                body.push('\n');
            }
            (None, None) => panic!("{name} snapshot starts without a state: {line}"),
        }
    }
    let hashes: String = states.iter().map(|(title, body)| format!("{:016x} {title}\n", fnv1a_same_on_every_build(body))).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("snapshot");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.txt")), got).unwrap();
    std::fs::write(dir.join(format!("{name}.hashes.txt")), &hashes).unwrap();
    let (was, now): (Vec<&str>, Vec<&str>) = (kept.lines().collect(), hashes.lines().collect());
    let differ: Vec<&str> = now.iter().filter(|l| !was.contains(l)).chain(was.iter().filter(|l| !now.contains(l))).map(|l| l.get(17..).unwrap_or(l)).collect();
    assert!(
        differ.is_empty() && was.len() == now.len(),
        "{name} snapshot differs in these states (this run is in target/snapshot/):\n{}",
        differ.join("\n")
    );
}
