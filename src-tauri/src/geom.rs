//! Where the edge pill sits on screen. Pure arithmetic, shared by every system.

/// Size of the pill when opened, in screen points.
pub const PILL_OPEN: (f64, f64) = (220.0, 104.0);
/// Size of the slim bar on a left or right edge; on top and bottom it lies flat.
pub const PILL_REST: (f64, f64) = (8.0, 60.0);

/// Size and smallest size for the dashboard window so it fits the usable part
/// of a screen (`area`, in screen points): the wanted size, but at most 94%
/// of the width and 90% of the height (the title bar needs room).
pub fn fit_window(want: (f64, f64), min: (f64, f64), area: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let w = want.0.min(area.0 * 0.94).max(320.0);
    let h = want.1.min(area.1 * 0.90).max(240.0);
    ((w, h), (min.0.min(w), min.1.min(h)))
}

/// Where the pill goes: (x, y, width, height) in screen points.
/// `area` is the usable screen as (left, top, width, height).
pub fn pill_geometry(edge: &str, pos: f64, open: bool, area: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let vertical = edge == "left" || edge == "right";
    let (w, h) = if open {
        PILL_OPEN
    } else if vertical {
        PILL_REST
    } else {
        (PILL_REST.1, PILL_REST.0)
    };
    let (l, t, aw, ah) = area;
    let along = |start: f64, len: f64, size: f64| {
        (start + pos * len - size / 2.0).clamp(start, (start + len - size).max(start))
    };
    let (x, y) = match edge {
        "right" => (l + aw - w, along(t, ah, h)),
        "top" => (along(l, aw, w), t),
        "bottom" => (along(l, aw, w), t + ah - h),
        _ => (l, along(t, ah, h)),
    };
    (x, y, w, h)
}

/// The nearest screen edge to a point, and how far along that edge it is (0 to 1).
pub fn nearest_edge(cx: f64, cy: f64, area: (f64, f64, f64, f64)) -> (&'static str, f64) {
    let (l, t, aw, ah) = area;
    let options = [
        ("left", cx - l),
        ("right", l + aw - cx),
        ("top", cy - t),
        ("bottom", t + ah - cy),
    ];
    let edge = options
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|o| o.0)
        .unwrap_or("left");
    let pos = if edge == "left" || edge == "right" {
        (cy - t) / ah
    } else {
        (cx - l) / aw
    };
    (edge, pos.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_fits_small_and_large_screens() {
        // A 1366x768 laptop at 100%: about 1366x728 usable.
        assert_eq!(
            fit_window((1180.0, 820.0), (720.0, 520.0), (1366.0, 728.0)),
            ((1180.0, 655.2), (720.0, 520.0))
        );
        // A 1920x1080 screen at 150% (1280x680 points): width and height both limited.
        let ((w, h), min) = fit_window((1180.0, 820.0), (720.0, 520.0), (1280.0, 680.0));
        assert_eq!((w, h.round(), min), (1180.0, 612.0, (720.0, 520.0)));
        // A very small window area: the minimum shrinks with it.
        let ((w, h), (mw, mh)) = fit_window((1180.0, 820.0), (720.0, 520.0), (800.0, 500.0));
        assert_eq!((w, h, mw, mh), (752.0, 450.0, 720.0, 450.0));
        // A big screen keeps the wanted size.
        assert_eq!(
            fit_window((1180.0, 820.0), (720.0, 520.0), (2560.0, 1400.0)).0,
            (1180.0, 820.0)
        );
    }

    #[test]
    fn pill_docks_to_the_nearest_edge_and_stays_on_screen() {
        let area = (0.0, 0.0, 1000.0, 600.0);
        assert_eq!(nearest_edge(30.0, 300.0, area), ("left", 0.5));
        assert_eq!(nearest_edge(980.0, 60.0, area), ("right", 0.1));
        assert_eq!(nearest_edge(500.0, 590.0, area).0, "bottom");
        assert_eq!(nearest_edge(250.0, 5.0, area), ("top", 0.25));
        // Slim on the right edge, centred.
        assert_eq!(pill_geometry("right", 0.5, false, area), (992.0, 270.0, 8.0, 60.0));
        // Opened in the bottom-right corner: kept fully on screen.
        assert_eq!(pill_geometry("bottom", 1.0, true, area), (780.0, 496.0, 220.0, 104.0));
        // A screen left of the main one has negative coordinates.
        let left_screen = (-1920.0, 0.0, 1920.0, 1040.0);
        assert_eq!(
            pill_geometry("left", 0.5, false, left_screen),
            (-1920.0, 490.0, 8.0, 60.0)
        );
        assert_eq!(
            pill_geometry("right", 0.0, true, left_screen),
            (-220.0, 0.0, 220.0, 104.0)
        );
        assert_eq!(nearest_edge(-1900.0, 520.0, left_screen), ("left", 0.5));
        // Slim along the top edge lies flat.
        assert_eq!(pill_geometry("top", 0.0, false, area), (0.0, 0.0, 60.0, 8.0));
    }
}
