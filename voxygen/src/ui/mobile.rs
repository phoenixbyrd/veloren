//! Fresh mobile design system for the `test` branch (android31).
//!
//! Deliberately a different approach from the android branch's
//! `responsive.rs` fraction/clamp helpers: this module is a
//! constraint-and-tier system. A viewport is classified into a
//! size tier from its density-independent dimensions, spacing
//! follows a 4dp scale, type follows a fixed ramp, and layouts
//! are built by allocating space with stack/row/grid solvers
//! that guarantee children stay inside their parent and never
//! overlap. Colours are the Veloren fantasy palette (dark
//! translucent stone, parchment text, restrained gold accent);
//! no generic/neon styling.

/// Viewport size tier, from density-independent dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Narrow/short: single column, compact chrome.
    Compact,
    /// Typical landscape phone.
    Regular,
    /// Tablet / large landscape: roomier chrome.
    Expanded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Window size in UI units.
    pub units: [f64; 2],
    /// UI units per dp at the current scale.
    pub units_per_dp: f64,
    pub tier: Tier,
}

impl Viewport {
    pub fn new(units: [f64; 2], units_per_dp: f64) -> Self {
        let units_per_dp = if units_per_dp.is_finite() && units_per_dp > 0.0 {
            units_per_dp.clamp(0.5, 4.0)
        } else {
            2.0
        };
        let dp = [units[0] / units_per_dp, units[1] / units_per_dp];
        let tier = if dp[0] < 600.0 || dp[1] < 360.0 {
            Tier::Compact
        } else if dp[0] >= 960.0 && dp[1] >= 540.0 {
            Tier::Expanded
        } else {
            Tier::Regular
        };
        Self { units, units_per_dp, tier }
    }
    pub fn dp(&self, dp: f64) -> f64 { dp * self.units_per_dp }
    pub fn is_landscape(&self) -> bool { self.units[0] >= self.units[1] }
}

/// 4dp spacing scale (UI units at reference 2 units/dp are
/// obtained via `Viewport::dp`; these are dp values).
pub mod space {
    pub const XS: f64 = 4.0;
    pub const SM: f64 = 8.0;
    pub const MD: f64 = 12.0;
    pub const LG: f64 = 16.0;
    pub const XL: f64 = 24.0;
}

/// Type ramp (conrod font-size units, Cyri).
pub mod type_ramp {
    pub const TITLE: u32 = 18;
    pub const LABEL: u32 = 17;
    pub const BODY: u32 = 16;
    pub const SMALL: u32 = 14;
}

/// Touch/chrome sizes in UI units at reference density.
/// Visual close/icon buttons stay 44 (the touch layer hit
/// rect is larger); scrollbars are finger-width.
pub mod chrome {
    pub const CLOSE: f64 = 44.0;
    pub const ICON: f64 = 44.0;
    pub const SCROLLBAR: f64 = 14.0;
    pub const HEADER: f64 = 72.0;
    pub const EDGE: f64 = 28.0; // android32 sheet inset: world visible around windows
}

const fn pick_f(android: f64, desktop: f64) -> f64 {
    if cfg!(target_os = "android") { android } else { desktop }
}
const fn pick_u(android: u32, desktop: u32) -> u32 {
    if cfg!(target_os = "android") { android } else { desktop }
}
pub const fn close_size(desktop: f64) -> f64 { pick_f(chrome::CLOSE, desktop) }
pub const fn scrollbar_size(desktop: f64) -> f64 { pick_f(chrome::SCROLLBAR, desktop) }
pub const fn title_font(desktop: u32) -> u32 { pick_u(type_ramp::TITLE, desktop) }
pub const fn body_font(desktop: u32) -> u32 { pick_u(type_ramp::BODY, desktop) }
pub const fn label_font(desktop: u32) -> u32 { pick_u(type_ramp::LABEL, desktop) }
pub const fn small_font(desktop: u32) -> u32 { pick_u(type_ramp::SMALL, desktop) }

/// Fantasy surface palette (RGBA, dark translucent stone).
pub mod palette {
    pub const SURFACE: [f32; 4] = [0.13, 0.10, 0.07, 0.94]; // warm stone
    pub const SURFACE_RAISED: [f32; 4] = [0.23, 0.18, 0.12, 0.96];
    pub const BORDER: [f32; 4] = [0.45, 0.38, 0.24, 1.0];
    pub const ACCENT_GOLD: [f32; 4] = [0.85, 0.68, 0.32, 1.0];
    pub const TEXT_PARCHMENT: [f32; 4] = [0.92, 0.88, 0.78, 1.0];
}

/// Window frame size: Android fills the viewport minus the
/// edge inset on every side; desktop keeps its native size.
pub fn frame_size(win: [f64; 2], desktop: [f64; 2]) -> [f64; 2] {
    if cfg!(target_os = "android") {
        [
            (win[0] - chrome::EDGE * 2.0).max(1.0),
            (win[1] - chrome::EDGE * 2.0).max(1.0),
        ]
    } else {
        desktop
    }
}

/// Allocate a vertical stack inside `rect` [x,y,w,h]:
/// children get `heights` in order with `gap` between them,
/// shrunk proportionally if they exceed the rect. Returned
/// rects are inside the parent and never overlap.
pub fn stack(rect: [f64; 4], heights: &[f64], gap: f64) -> Vec<[f64; 4]> {
    let n = heights.len();
    if n == 0 {
        return Vec::new();
    }
    let gaps = gap * (n - 1) as f64;
    let want: f64 = heights.iter().sum();
    let avail = (rect[3] - gaps).max(0.0);
    let scale = if want > avail && want > 0.0 { avail / want } else { 1.0 };
    let mut y = rect[1];
    heights
        .iter()
        .map(|h| {
            let hh = (h * scale).max(0.0);
            let r = [rect[0], y, rect[2], hh];
            y += hh + gap;
            r
        })
        .collect()
}

/// Allocate a horizontal row; mirror of `stack`.
pub fn row(rect: [f64; 4], widths: &[f64], gap: f64) -> Vec<[f64; 4]> {
    let n = widths.len();
    if n == 0 {
        return Vec::new();
    }
    let gaps = gap * (n - 1) as f64;
    let want: f64 = widths.iter().sum();
    let avail = (rect[2] - gaps).max(0.0);
    let scale = if want > avail && want > 0.0 { avail / want } else { 1.0 };
    let mut x = rect[0];
    widths
        .iter()
        .map(|w| {
            let ww = (w * scale).max(0.0);
            let r = [x, rect[1], ww, rect[3]];
            x += ww + gap;
            r
        })
        .collect()
}

/// Grid solver: choose columns so cells are as close as
/// possible to `target_cell` while fitting `capacity` items
/// in `rect`; cells never overlap or leave the rect width.
pub fn grid(rect: [f64; 4], capacity: usize, target_cell: f64, gap: f64) -> (usize, f64, usize) {
    let capacity = capacity.max(1);
    let mut best = (1usize, rect[2], capacity);
    let mut best_score = f64::INFINITY;
    for cols in 1..=24usize {
        let cell = (rect[2] - gap * (cols - 1) as f64) / cols as f64;
        if cell < 24.0 {
            continue;
        }
        let rows = capacity.div_ceil(cols);
        let total_h = rows as f64 * cell + gap * (rows - 1) as f64;
        let score = (cell - target_cell).abs() * 2.0 + (total_h - rect[3]).max(0.0)
            + (88.0 - cell).max(0.0) * 4.0; // 44dp touch floor
        if score < best_score {
            best_score = score;
            best = (cols, cell, rows);
        }
    }
    best
}

/// Diary geometry derived by allocating the frame with the
/// row/stack solvers: nav rail | content, header over book
/// over XP bar. Different derivation from the android
/// branch's diary_layout fractions; same settled phone size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiaryGeometry {
    pub content_w: f64,
    pub content_h: f64,
    pub nav_button: f64,
    pub book_w: f64,
    pub book_h: f64,
    pub page_w: f64,
    pub xp_w: f64,
    pub xp_fill_w: f64,
}

pub fn diary_geometry(frame_w: f64, frame_h: f64) -> DiaryGeometry {
    let cols = row([0.0, 0.0, frame_w, frame_h], &[140.0, 1198.0], 0.0);
    let content_w = cols[1][2].min(1198.0);
    let rows = stack([0.0, 0.0, content_w, frame_h], &[60.0, 600.0, 44.0], 0.0);
    let content_h = (frame_h - rows[0][3]).max(200.0);
    let book_w = (content_w - 223.0).clamp(300.0, 975.0);
    let book_h = rows[1][3].min(content_h - 44.0).clamp(240.0, 600.0);
    DiaryGeometry {
        content_w,
        content_h,
        nav_button: 72.0,
        book_w,
        book_h,
        page_w: book_w / 2.0,
        xp_w: 480.0f64.min(content_w - 40.0),
        xp_fill_w: 400.0f64.min(content_w - 120.0),
    }
}

pub fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_from_dp() {
        // S24 Ultra landscape 3120x1440 @3.5, factor 2 -> 1560x720u, 1.75u/dp
        assert_eq!(Viewport::new([1560.0, 720.0], 1.75).tier, Tier::Regular);
        assert_eq!(Viewport::new([360.0, 800.0], 1.0).tier, Tier::Compact);
        assert_eq!(Viewport::new([2560.0, 1600.0], 2.0).tier, Tier::Expanded);
        assert!(Viewport::new([1560.0, 720.0], 1.75).is_landscape());
    }

    #[test]
    fn spec_viewports_solvers_stay_inside() {
        for (w, h, density) in [
            (720.0, 1280.0, 2.0),
            (1080.0, 1920.0, 2.75),
            (1080.0, 2340.0, 2.75),
            (1080.0, 2400.0, 3.0),
            (2400.0, 1080.0, 3.0),
            (2560.0, 1600.0, 2.0),
            (3120.0, 1440.0, 3.5),
        ] {
            // UI units at factor 2 reference.
            let rect = [0.0, 0.0, w / 2.0, h / 2.0];
            let vp = Viewport::new([rect[2], rect[3]], density / 2.0);
            let _ = vp.tier;
            for child in stack(rect, &[56.0, 400.0, 120.0], space::SM) {
                assert!(child[1] + child[3] <= rect[3] + 1e-9, "{w}x{h} {child:?}");
            }
            let cols = row(rect, &[300.0, 300.0, 300.0], space::SM);
            for (i, a) in cols.iter().enumerate() {
                assert!(a[0] + a[2] <= rect[2] + 1e-9);
                for b in cols.iter().skip(i + 1) {
                    assert!(!overlaps(*a, *b));
                }
            }
            let (c, cell, rows) = grid(rect, 36, 110.0, space::SM);
            assert!(c * rows >= 36 && cell >= 24.0);
            assert!(cell * c as f64 + space::SM * (c - 1) as f64 <= rect[2] + 1e-9);
        }
    }

    #[test]
    fn tokens_and_frame() {
        assert_eq!(close_size(24.0), if cfg!(target_os = "android") { 44.0 } else { 24.0 });
        assert_eq!(body_font(12), if cfg!(target_os = "android") { 16 } else { 12 });
        let f = frame_size([1560.0, 720.0], [1202.0, 886.0]);
        if cfg!(target_os = "android") {
            assert_eq!(f, [1504.0, 664.0]);
        } else {
            assert_eq!(f, [1202.0, 886.0]);
        }
    }
}
