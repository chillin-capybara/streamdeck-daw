//! Approximate Pro Tools fader law (position ↔ dB).
//!
//! HUI carries only fader *positions*. These points approximate Pro Tools'
//! volume fader. They are tuned during live testing, and exact readouts from
//! Pro Tools (ALT/FINE) replace them when available.

/// (position 0..=1, dB). Must be sorted by position.
const POINTS: &[(f32, f32)] =
    &[(0.0, -144.0), (0.08, -60.0), (0.20, -40.0), (0.33, -30.0), (0.45, -20.0), (0.57, -12.0), (0.67, -6.0), (0.775, 0.0), (0.885, 6.0), (1.0, 12.0)];

/// Level at or below which the fader counts as −∞.
const SILENCE_DB: f32 = -100.0;

/// Fader position (0..=1) → dB. Returns `f32::NEG_INFINITY` at the bottom.
pub fn position_to_db(pos: f32) -> f32 {
    let pos = pos.clamp(0.0, 1.0);
    let db = interpolate(pos, |p| p.0, |p| p.1);
    if db <= SILENCE_DB { f32::NEG_INFINITY } else { db }
}

/// dB → fader position (0..=1).
pub fn db_to_position(db: f32) -> f32 {
    if db.is_infinite() && db < 0.0 {
        return 0.0;
    }
    let db = db.clamp(POINTS[0].1, POINTS[POINTS.len() - 1].1);
    interpolate(db, |p| p.1, |p| p.0)
}

fn interpolate(x: f32, key: impl Fn(&(f32, f32)) -> f32, val: impl Fn(&(f32, f32)) -> f32) -> f32 {
    for w in POINTS.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if x <= key(b) {
            let t = (x - key(a)) / (key(b) - key(a));
            return val(a) + t * (val(b) - val(a));
        }
    }
    val(&POINTS[POINTS.len() - 1])
}

/// Format a level like Pro Tools does: "-6.2", "+3.0", "0.0", "-inf".
pub fn format_db(db: f32) -> String {
    if db.is_infinite() && db < 0.0 {
        "-inf".to_string()
    } else if db > 0.05 {
        format!("+{db:.1}")
    } else if db > -0.05 {
        "0.0".to_string()
    } else {
        format!("{db:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        assert_eq!(position_to_db(0.0), f32::NEG_INFINITY);
        assert!((position_to_db(1.0) - 12.0).abs() < 1e-4);
        assert!((position_to_db(0.775)).abs() < 1e-4);
    }

    #[test]
    fn monotonic() {
        let mut prev = f32::NEG_INFINITY;
        for i in 1..=100 {
            let db = position_to_db(i as f32 / 100.0);
            assert!(db >= prev, "not monotonic at {i}");
            prev = db;
        }
    }

    #[test]
    fn roundtrip() {
        for db in [-50.0f32, -20.0, -6.0, 0.0, 3.5, 12.0] {
            let back = position_to_db(db_to_position(db));
            assert!((back - db).abs() < 0.01, "{db} -> {back}");
        }
        assert_eq!(db_to_position(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn formatting() {
        assert_eq!(format_db(f32::NEG_INFINITY), "-inf");
        assert_eq!(format_db(0.01), "0.0");
        assert_eq!(format_db(3.0), "+3.0");
        assert_eq!(format_db(-6.25), "-6.2");
    }
}
