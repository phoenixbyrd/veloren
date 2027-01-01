//! Fresh mobile design system for the test branch (desktop base).
//! One set of tokens + solvers every Android window uses. Veloren themed:
//! parchment / warm stone / gold, Cyri font (existing), existing textures.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    pub fn inset(&self, m: f64) -> Rect {
        Rect { x: self.x + m, y: self.y + m, w: (self.w - 2.0 * m).max(0.0), h: (self.h - 2.0 * m).max(0.0) }
    }
}

/// Tokens in UI units. At the Android scaled resolution (height 720 units on
/// a phone) 1 unit ~= 0.5dp on a 3120x1440 / density-3.5 display, so
/// TOUCH_MIN 88u ~= 44dp, BUTTON 96-112u ~= 48-56dp, TEXT 28-32u ~= 14-16sp.
pub mod token {
    pub const SPACE: f64 = 8.0;
    pub const PAD: f64 = 16.0;
    pub const MARGIN: f64 = 24.0;
    pub const TOUCH_MIN: f64 = 88.0;
    pub const BUTTON: f64 = 104.0;
    pub const BUTTON_BIG: f64 = 124.0;
    pub const ICON: f64 = 64.0;
    pub const HEADER: f64 = 72.0;
    pub const TEXT: f64 = 30.0;
    pub const TEXT_SMALL: f64 = 26.0;
    pub const TEXT_TITLE: f64 = 40.0;
    pub const CLOSE: f64 = 88.0;
    // Veloren palette (warm stone / parchment / gold), RGBA 0..1
    pub const STONE: [f32; 4] = [0.16, 0.13, 0.10, 0.92];
    pub const STONE_LIGHT: [f32; 4] = [0.32, 0.26, 0.19, 0.95];
    pub const PARCHMENT: [f32; 4] = [0.92, 0.84, 0.66, 1.0];
    pub const GOLD: [f32; 4] = [0.85, 0.64, 0.25, 1.0];
    pub const GOLD_DIM: [f32; 4] = [0.55, 0.42, 0.20, 1.0];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Compact,
    Regular,
    Expanded,
}
pub fn tier(view_w: f64, view_h: f64) -> Tier {
    let short = view_w.min(view_h);
    if short < 560.0 {
        Tier::Compact
    } else if short < 900.0 {
        Tier::Regular
    } else {
        Tier::Expanded
    }
}

/// Inset sheet: window never edge-to-edge; world visible around it.
pub fn sheet(view_w: f64, view_h: f64, width_frac: f64) -> Rect {
    let m = token::MARGIN;
    let w = (view_w * width_frac).min(view_w - 2.0 * m).max(320.0);
    let h = (view_h - 2.0 * m).max(320.0);
    Rect { x: (view_w - w) / 2.0, y: m, w, h }
}
pub fn sheet_left(view_w: f64, view_h: f64, width_frac: f64) -> Rect {
    let mut r = sheet(view_w, view_h, width_frac);
    r.x = token::MARGIN;
    r
}
pub fn sheet_right(view_w: f64, view_h: f64, width_frac: f64) -> Rect {
    let mut r = sheet(view_w, view_h, width_frac);
    r.x = view_w - token::MARGIN - r.w;
    r
}

/// Split a rect into n columns with gaps; children inside parent, no overlap.
pub fn columns(r: Rect, weights: &[f64], gap: f64) -> Vec<Rect> {
    let total: f64 = weights.iter().sum();
    let avail = (r.w - gap * (weights.len().saturating_sub(1)) as f64).max(0.0);
    let mut x = r.x;
    weights
        .iter()
        .map(|wt| {
            let w = avail * wt / total;
            let out = Rect { x, y: r.y, w, h: r.h };
            x += w + gap;
            out
        })
        .collect()
}
pub fn rows(r: Rect, weights: &[f64], gap: f64) -> Vec<Rect> {
    let total: f64 = weights.iter().sum();
    let avail = (r.h - gap * (weights.len().saturating_sub(1)) as f64).max(0.0);
    let mut y = r.y;
    weights
        .iter()
        .map(|wt| {
            let h = avail * wt / total;
            let out = Rect { x: r.x, y, w: r.w, h };
            y += h + gap;
            out
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub cols: usize,
    pub cell: f64,
    pub gap: f64,
}
/// Dynamic inventory grid: choose columns so cells are near target size and
/// never below the touch floor when width allows; rows scroll if needed.
pub fn grid(avail_w: f64, target_cell: f64, gap: f64) -> Grid {
    let mut best = Grid { cols: 1, cell: avail_w, gap };
    let mut best_score = f64::MAX;
    for cols in 1..=16usize {
        let cell = (avail_w - gap * (cols - 1) as f64) / cols as f64;
        if cell < token::TOUCH_MIN && cols > 1 {
            continue;
        }
        let score = (cell - target_cell).abs();
        if score < best_score {
            best_score = score;
            best = Grid { cols, cell, gap };
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn viewports() {
        for (w, h) in [
            (720.0, 1280.0),
            (1080.0, 1920.0),
            (1080.0, 2340.0),
            (1080.0, 2400.0),
            (1560.0, 720.0),
            (1920.0, 1200.0),
            (800.0, 360.0),
            (1280.0, 720.0),
        ] {
            // scaled UI height 720 in landscape, width by aspect
            let (vw, vh) = if w > h { (720.0 * w / h, 720.0) } else { (720.0, 720.0 * h / w) };
            let s = sheet(vw, vh, 0.72);
            assert!(s.x >= 0.0 && s.y >= 0.0 && s.x + s.w <= vw + 0.01 && s.y + s.h <= vh + 0.01);
            let cols = columns(s, &[1.0, 1.0, 1.0], 12.0);
            for i in 0..cols.len() {
                for j in i + 1..cols.len() {
                    assert!(!cols[i].overlaps(&cols[j]));
                }
            }
            let g = grid(s.w - 32.0, 132.0, 10.0);
            assert!(g.cols >= 1 && g.cell >= token::TOUCH_MIN || vw < 400.0);
            let _ = tier(vw, vh);
        }
    }
    #[test]
    fn inventory_columns() {
        // alone sheet 72% of 1560, split half, trade third
        assert!(grid(1560.0 * 0.72 - 32.0, 132.0, 10.0).cols >= 7);
        assert!(grid(1560.0 * 0.44 - 32.0, 132.0, 10.0).cols >= 4);
    }
}
