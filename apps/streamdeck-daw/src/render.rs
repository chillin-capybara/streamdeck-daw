//! Views → Stream Deck payloads. Touch-strip panels and keys are drawn as
//! SVG, so the look does not depend on built-in layout features.

use deck_controller::{BarKind, DialState, DialView, KeyView};
use serde_json::{Value, json};
use streamdeck_sdk::outbound::svg_data_uri;

const FONT: &str = "Helvetica Neue, Helvetica, Arial, sans-serif";

/// Layout item that holds the panel image (see `layouts/dial.json`).
pub const CANVAS_KEY: &str = "canvas";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn truncate(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max { s.to_string() } else { chars[..max - 1].iter().collect::<String>() + "…" }
}

/// Relative luminance of a `#RRGGBB` colour (0..1).
fn luminance(hex: &str) -> f32 {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f32 / 255.0;
    0.2126 * c(0) + 0.7152 * c(2) + 0.0722 * c(4)
}

/// SVG for one 200×100 touch-strip panel.
pub fn dial_svg(v: &DialView) -> String {
    let (bg, text) = match v.state {
        DialState::Normal => ("#000000", "#FFFFFF"),
        DialState::Dimmed => ("#0B0B0B", "#6B7280"),
        DialState::Muted => ("#3B0A0A", "#FFFFFF"),
        DialState::Soloed => ("#3A3000", "#FFFFFF"),
    };
    let accent = if v.state == DialState::Dimmed { "#4B5563" } else { v.accent };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><rect width="200" height="100" fill="{bg}"/><rect width="200" height="3" fill="{accent}"/><text x="8" y="25" font-family="{FONT}" font-size="17" font-weight="bold" fill="{text}">{title}</text><text x="193" y="25" font-family="{FONT}" font-size="13" font-weight="bold" fill="{accent}" text-anchor="end">{label}</text><text x="100" y="62" font-family="{FONT}" font-size="25" font-weight="bold" fill="{text}" text-anchor="middle">{value}</text>"##,
        title = esc(&truncate(&v.title, 12)),
        label = esc(&truncate(&v.label, 8)),
        value = esc(&truncate(&v.value, 12)),
    );
    if let Some(bar) = v.bar {
        let x0 = 10.0;
        let w = 180.0;
        let pos = bar.value.clamp(0.0, 1.0);
        svg += &format!(r##"<rect x="{x0}" y="78" width="{w}" height="10" rx="5" fill="#2A2A2A"/>"##);
        match bar.kind {
            BarKind::Fill => {
                svg += &format!(r#"<rect x="{x0}" y="78" width="{:.1}" height="10" rx="5" fill="{accent}"/>"#, w * pos);
            }
            BarKind::Pan => {
                let centre = x0 + w / 2.0;
                let x = x0 + w * pos;
                let (from, to) = if x < centre { (x, centre) } else { (centre, x) };
                svg += &format!(
                    r##"<rect x="{from:.1}" y="80" width="{:.1}" height="6" fill="{accent}"/><rect x="{:.1}" y="75" width="2" height="16" fill="#9CA3AF"/><circle cx="{x:.1}" cy="83" r="6" fill="{accent}"/>"##,
                    to - from,
                    centre - 1.0
                );
            }
        }
    }
    svg += "</svg>";
    svg
}

/// SVG for one 144×144 key.
pub fn key_svg(k: &KeyView) -> String {
    let (bg, fg, sub_fg) = if k.lit {
        let dark_text = luminance(k.accent) > 0.55;
        (k.accent, if dark_text { "#111111" } else { "#FFFFFF" }, if dark_text { "#333333" } else { "#E5E7EB" })
    } else {
        ("#111827", k.accent, "#9CA3AF")
    };
    let len = k.label.chars().count();
    let size = match len {
        0..=4 => 34,
        5..=6 => 28,
        7..=8 => 23,
        _ => 19,
    };
    let label_y = if k.sub.is_empty() { 84 } else { 74 };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" rx="12" fill="{bg}"/><text x="72" y="{label_y}" font-family="{FONT}" font-size="{size}" font-weight="bold" fill="{fg}" text-anchor="middle">{label}</text>"##,
        label = esc(&k.label),
    );
    if !k.sub.is_empty() {
        svg += &format!(
            r#"<text x="72" y="108" font-family="{FONT}" font-size="17" fill="{sub_fg}" text-anchor="middle">{}</text>"#,
            esc(&truncate(&k.sub, 14))
        );
    }
    if !k.lit {
        svg += &format!(r#"<rect x="36" y="128" width="72" height="5" rx="2.5" fill="{}"/>"#, k.accent);
    }
    svg += "</svg>";
    svg
}

/// `setFeedback` payload for a dial.
pub fn dial_payload(v: &DialView) -> Value {
    json!({ CANVAS_KEY: svg_data_uri(&dial_svg(v)) })
}

/// Data URI for a key image.
pub fn key_image(k: &KeyView) -> String {
    svg_data_uri(&key_svg(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use deck_controller::Bar;

    fn dial() -> DialView {
        DialView {
            title: "Vocals & <Lead>".into(),
            label: "VOL".into(),
            value: "-6.2 dB".into(),
            bar: Some(Bar { value: 0.5, kind: BarKind::Fill }),
            accent: "#3B82F6",
            state: DialState::Normal,
        }
    }

    #[test]
    fn dial_svg_escapes_and_truncates() {
        let svg = dial_svg(&dial());
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        assert!(svg.contains("Vocals &amp; &lt;L…"));
        assert!(svg.contains(r#"width="90.0""#)); // half-filled bar
    }

    #[test]
    fn pan_bar_draws_from_centre() {
        let mut d = dial();
        d.bar = Some(Bar { value: 0.25, kind: BarKind::Pan });
        let svg = dial_svg(&d);
        assert!(svg.contains(r#"<rect x="55.0" y="80" width="45.0""#));
        assert!(svg.contains(r#"cx="55.0""#));
    }

    #[test]
    fn no_bar_when_none() {
        let mut d = dial();
        d.bar = None;
        assert!(!dial_svg(&d).contains(r#"y="78""#));
    }

    #[test]
    fn muted_panel_is_tinted() {
        let mut d = dial();
        d.state = DialState::Muted;
        assert!(dial_svg(&d).contains("#3B0A0A"));
    }

    #[test]
    fn key_text_contrast() {
        let lit_yellow = KeyView { label: "SOLO".into(), sub: String::new(), accent: "#EAB308", lit: true };
        assert!(key_svg(&lit_yellow).contains("#111111"));
        let lit_blue = KeyView { label: "SINGLE".into(), sub: String::new(), accent: "#3B82F6", lit: true };
        assert!(key_svg(&lit_blue).contains(r##"fill="#FFFFFF""##));
        let unlit = KeyView { label: "◀ PAGE".into(), sub: "x".into(), accent: "#9CA3AF", lit: false };
        assert!(key_svg(&unlit).contains("#111827"));
    }

    /// `PREVIEW_DIR=/some/dir cargo test -p streamdeck-daw preview -- --ignored`
    /// writes sample panels and keys as SVG files for a visual check.
    #[test]
    #[ignore]
    fn preview() {
        let dir = std::path::PathBuf::from(std::env::var("PREVIEW_DIR").expect("set PREVIEW_DIR"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut pan = dial();
        pan.title = "Vocals".into();
        pan.label = "PAN L".into();
        pan.value = "<40".into();
        pan.bar = Some(Bar { value: 0.3, kind: BarKind::Pan });
        let mut muted = dial();
        muted.title = "Kick".into();
        muted.state = DialState::Muted;
        let mut off = dial();
        off.title = "Pro Tools".into();
        off.value = "offline".into();
        off.label = String::new();
        off.bar = None;
        off.state = DialState::Dimmed;
        for (name, d) in [("dial-vol", dial()), ("dial-pan", pan), ("dial-muted", muted), ("dial-offline", off)] {
            std::fs::write(dir.join(format!("{name}.svg")), dial_svg(&d)).unwrap();
        }
        let keys = [
            ("key-single", KeyView { label: "SINGLE".into(), sub: String::new(), accent: "#3B82F6", lit: true }),
            ("key-sends", KeyView { label: "SENDS".into(), sub: String::new(), accent: "#F59E0B", lit: false }),
            ("key-bypass", KeyView { label: "BYPASS".into(), sub: "hold: compare".into(), accent: "#EF4444", lit: false }),
            ("key-page", KeyView { label: "◀ PAGE".into(), sub: String::new(), accent: "#9CA3AF", lit: false }),
        ];
        for (name, k) in keys {
            std::fs::write(dir.join(format!("{name}.svg")), key_svg(&k)).unwrap();
        }
    }

    #[test]
    fn payload_is_data_uri() {
        let p = dial_payload(&dial());
        assert!(p[CANVAS_KEY].as_str().unwrap().starts_with("data:image/svg+xml;base64,"));
    }
}
