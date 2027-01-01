//! Responsive Android UI layout math (android28 overhaul).
//!
//! Pure, allocation-free calculations shared by the conrod UI scale,
//! window sizing helpers and the layout tests. The design space is
//! the existing Veloren HUD space: a 1280x720 reference window in
//! which 2 UI units are roughly 1dp on a landscape phone, so a
//! 48dp button is ~96 units and 16sp text is ~32 units at the
//! reference density. The scale factor is derived from the actual
//! available (safe-area) size and the display density, clamped so
//! text and touch targets never collapse on small/high-density
//! screens and never explode on large ones.

use std::sync::atomic::{AtomicU32, Ordering};

/// Persisted Android text/HUD multipliers, published from
/// settings each frame (defaults preserve settled geometry).
static TEXT_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static HUD_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
pub fn set_text_hud_scale(text: f32, hud: f32) {
    TEXT_SCALE_BITS.store(text.clamp(0.85, 1.3).to_bits(), Ordering::Relaxed);
    HUD_SCALE_BITS.store(hud.clamp(0.8, 1.25).to_bits(), Ordering::Relaxed);
}
pub fn text_scale() -> f32 {
    f32::from_bits(TEXT_SCALE_BITS.load(Ordering::Relaxed)).clamp(0.85, 1.3)
}
pub fn hud_scale() -> f32 {
    f32::from_bits(HUD_SCALE_BITS.load(Ordering::Relaxed)).clamp(0.8, 1.25)
}

/// Reference design window (existing Android default).
pub const REFERENCE: [f64; 2] = [1280.0, 720.0];
/// Minimum touch target, dp (design standard).
pub const MIN_TOUCH_DP: f64 = 44.0;
/// Standard button size, dp.
pub const STANDARD_BUTTON_DP: f64 = 52.0;
/// Window margin range, dp.
pub const WINDOW_MARGIN_DP: f64 = 16.0;
/// Scaled-resolution bounds: below this windows would clip their
/// content, above it desktop elements consume the screen.
pub const MIN_SCALED: [f64; 2] = [800.0, 450.0];
pub const MAX_SCALED: [f64; 2] = [1920.0, 1080.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResponsiveLayout {
    /// Physical pixels.
    pub physical: [f64; 2],
    /// Display density (physical px per dp).
    pub density: f64,
    /// Safe-area insets, physical px: [left, top, right, bottom].
    pub insets: [f64; 4],
    /// Physical px per UI unit.
    pub factor: f64,
    /// Window size in UI units.
    pub scaled: [f64; 2],
    /// Safe rect in UI units: [x, y, w, h] from top-left.
    pub safe: [f64; 4],
}

impl ResponsiveLayout {
    pub fn new(physical: [f64; 2], density: f64, insets: [f64; 4]) -> Self {
        let density = if density.is_finite() && density > 0.0 {
            density.clamp(0.75, 4.5)
        } else {
            1.0
        };
        let physical = [physical[0].max(1.0), physical[1].max(1.0)];
        let insets = [
            insets[0].clamp(0.0, physical[0] * 0.25),
            insets[1].clamp(0.0, physical[1] * 0.25),
            insets[2].clamp(0.0, physical[0] * 0.25),
            insets[3].clamp(0.0, physical[1] * 0.25),
        ];
        let avail = [
            (physical[0] - insets[0] - insets[2]).max(1.0),
            (physical[1] - insets[1] - insets[3]).max(1.0),
        ];
        // Fit the reference window into the available area, but keep
        // 1 UI unit within [density/2.6, density/1.5] px so that
        // ~96-unit buttons stay >=44dp and ~32-unit text stays
        // readable, and keep the scaled resolution inside bounds so
        // fixed-fraction windows neither clip nor explode.
        let fit = (avail[0] / REFERENCE[0]).min(avail[1] / REFERENCE[1]);
        let mut factor = fit.clamp(density / 2.18, density / 1.5);
        factor = factor.max(avail[0] / MAX_SCALED[0]).max(avail[1] / MAX_SCALED[1]);
        // Only shrink the scaled size below the minimum when the
        // density floor (readable text / touch targets) does not
        // already force it: readability wins over window area, and
        // windows scroll/clamp inside the safe rect.
        let min_factor = (avail[0] / MIN_SCALED[0]).min(avail[1] / MIN_SCALED[1]);
        if min_factor >= density / 2.18 {
            factor = factor.min(min_factor.max(density / 2.18));
        }
        let factor = factor.max(0.05);
        let scaled = [physical[0] / factor, physical[1] / factor];
        let safe = [
            insets[0] / factor,
            insets[1] / factor,
            avail[0] / factor,
            avail[1] / factor,
        ];
        Self {
            physical,
            density,
            insets,
            factor,
            scaled,
            safe,
        }
    }

    /// UI units per dp at this layout.
    pub fn units_per_dp(&self) -> f64 { self.density / self.factor }

    /// Size in UI units for a dp measurement.
    pub fn dp(&self, dp: f64) -> f64 { dp * self.units_per_dp() }

    /// Minimum touch target in UI units (never below 44dp).
    pub fn min_touch_units(&self) -> f64 { self.dp(MIN_TOUCH_DP) }

    /// A centred window rect [x, y, w, h] (top-left origin, UI
    /// units) taking `frac` of the safe area, with dp margins,
    /// always fully inside the safe rect.
    pub fn window_rect(&self, frac: [f64; 2]) -> [f64; 4] {
        let margin = self.dp(WINDOW_MARGIN_DP).min(self.safe[2] * 0.05).min(self.safe[3] * 0.05);
        let w = (self.safe[2] * frac[0].clamp(0.1, 1.0)).min(self.safe[2] - margin * 2.0).max(1.0);
        let h = (self.safe[3] * frac[1].clamp(0.1, 1.0)).min(self.safe[3] - margin * 2.0).max(1.0);
        [
            self.safe[0] + (self.safe[2] - w) / 2.0,
            self.safe[1] + (self.safe[3] - h) / 2.0,
            w,
            h,
        ]
    }

    /// Split the safe area into `n` equal columns with dp gaps;
    /// rects never overlap and stay inside the safe rect.
    pub fn columns(&self, n: usize) -> Vec<[f64; 4]> {
        let n = n.max(1);
        let gap = self.dp(8.0);
        let margin = self.dp(WINDOW_MARGIN_DP).min(self.safe[2] * 0.05);
        let total_w = (self.safe[2] - margin * 2.0 - gap * (n as f64 - 1.0)).max(n as f64);
        let w = total_w / n as f64;
        let h = (self.safe[3] - margin * 2.0).max(1.0);
        (0..n)
            .map(|i| {
                [
                    self.safe[0] + margin + i as f64 * (w + gap),
                    self.safe[1] + margin,
                    w,
                    h,
                ]
            })
            .collect()
    }

    /// Clamp a rect [x, y, w, h] fully inside the safe rect
    /// (shrinking it if it is larger than the safe area).
    pub fn clamp_rect(&self, rect: [f64; 4]) -> [f64; 4] {
        let w = rect[2].min(self.safe[2]).max(1.0);
        let h = rect[3].min(self.safe[3]).max(1.0);
        [
            rect[0].clamp(self.safe[0], (self.safe[0] + self.safe[2] - w).max(self.safe[0])),
            rect[1].clamp(self.safe[1], (self.safe[1] + self.safe[3] - h).max(self.safe[1])),
            w,
            h,
        ]
    }

    pub fn is_landscape(&self) -> bool { self.physical[0] >= self.physical[1] }
}

/// Scale factor for `ScaleMode::RelativeToWindow` on Android:
/// responsive to size, density and aspect instead of height alone.
/// On James's 3120x1440 phone this is exactly the previous 2.0, so
/// the settled window geometry is unchanged there.
pub fn android_scale_factor(physical: [f64; 2], density: f64, reference: [f64; 2]) -> f64 {
    android_scale_factor_insets(physical, density, reference, [0.0; 4])
}

/// As above, bound to the live safe area (cutout/gesture/nav
/// insets from the current native window).
pub fn android_scale_factor_insets(
    physical: [f64; 2],
    density: f64,
    reference: [f64; 2],
    insets: [f64; 4],
) -> f64 {
    if reference == REFERENCE {
        ResponsiveLayout::new(physical, density, insets).factor
    } else {
        // Non-default reference (user-chosen relative scaling):
        // fit both axes instead of height only, same clamps.
        let layout = ResponsiveLayout::new(physical, density, [0.0; 4]);
        let fit = (physical[0] / reference[0].max(1.0)).min(physical[1] / reference[1].max(1.0));
        fit.clamp(layout.density / 2.18, layout.density / 1.5).max(0.05)
    }
}

pub fn rects_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// One Android layout system: every HUD window derives its
/// geometry from these helpers (safe rect, columns, clamp,
/// inventory grid, diary) instead of per-window magic numbers.
/// Diagnostics are dev-only: callers log at debug! level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub columns: usize,
    pub spacing: f64,
    pub slot: f64,
    pub rows: usize,
    pub total_h: f64,
}

/// Dynamic inventory columns/slot size, balanced alone and
/// split: choose the column count whose grid best fills the
/// available height for `capacity` slots, with slot size kept
/// inside [min_slot, max_slot] units where possible (44dp at
/// the reference 2 units/dp is 88 units). Scrolling remains
/// for inventories larger than capacity.
pub fn inventory_grid(
    grid_w: f64,
    grid_h: f64,
    capacity: usize,
    min_slot: f64,
    max_slot: f64,
) -> GridLayout {
    let spacing = 8.0;
    let capacity = capacity.max(1);
    let mut best: Option<(f64, GridLayout)> = None;
    for columns in 3..=16usize {
        let slot = (grid_w - spacing * (columns - 1) as f64) / columns as f64;
        if slot < 24.0 {
            continue;
        }
        let rows = capacity.div_ceil(columns);
        let total_h = rows as f64 * slot + spacing * (rows - 1) as f64;
        let overflow = (total_h - grid_h).max(0.0);
        let empty = (grid_h - total_h).max(0.0);
        let slot_penalty = (min_slot - slot).max(0.0) * 4.0
            + (slot - max_slot).max(0.0) * 2.0;
        let score = overflow * 2.0 + empty * 0.5 + slot_penalty;
        let layout = GridLayout { columns, spacing, slot, rows, total_h };
        if best.as_ref().is_none_or(|(s, _)| score < *s) {
            best = Some((score, layout));
        }
    }
    best.map(|(_, l)| l).unwrap_or(GridLayout {
        columns: 1,
        spacing,
        slot: grid_w.max(24.0),
        rows: capacity,
        total_h: grid_h,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiaryLayout {
    pub content_w: f64,
    pub content_h: f64,
    pub nav_button: f64,
    pub book_w: f64,
    pub book_h: f64,
    pub page_w: f64,
    pub xp_w: f64,
    pub xp_fill_w: f64,
}

/// Diary geometry from the frame size: nav rail + centred
/// content, book art fitted inside content (never wider/taller
/// than it), XP bar centred under the tree. At 1544x704 this
/// reproduces the settled 1198 content / 975x600 book.
pub fn diary_layout(frame_w: f64, frame_h: f64) -> DiaryLayout {
    let content_w = (frame_w - 140.0).clamp(200.0, 1198.0);
    let content_h = (frame_h - 60.0).max(200.0);
    let book_w = (content_w - 220.0).clamp(300.0, 975.0);
    let book_h = (content_h - 44.0).clamp(240.0, 600.0);
    DiaryLayout {
        content_w,
        content_h,
        // 64 units = ~36dp at reference; weapon rail is 8 deep
        // so 77+ unit (44dp) buttons cannot fit vertically --
        // measured tradeoff, touch X rects remain 72+.
        nav_button: 64.0,
        book_w,
        book_h,
        page_w: book_w / 2.0,
        xp_w: 480.0f64.min(content_w - 40.0),
        xp_fill_w: 400.0f64.min(content_w - 120.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // (physical px, density, insets) for the specified logical
    // configurations at representative densities.
    fn configs() -> Vec<([f64; 2], f64, [f64; 4])> {
        vec![
            ([360.0, 800.0], 1.0, [0.0; 4]),
            ([393.0, 873.0], 1.0, [0.0, 24.0, 0.0, 16.0]),
            ([412.0, 915.0], 1.0, [0.0; 4]),
            ([640.0, 360.0], 1.0, [0.0; 4]),
            ([800.0, 360.0], 1.0, [24.0, 0.0, 24.0, 0.0]),
            ([1280.0, 720.0], 1.0, [0.0; 4]),
            ([1920.0, 1080.0], 1.0, [0.0; 4]),
            // Same logical sizes at phone densities (physical px).
            ([1080.0, 2400.0], 3.0, [0.0, 72.0, 0.0, 48.0]),
            ([2400.0, 1080.0], 3.0, [72.0, 0.0, 72.0, 0.0]),
            ([3120.0, 1440.0], 3.5, [0.0; 4]), // James's S24 Ultra
            ([1440.0, 3120.0], 3.5, [0.0, 84.0, 0.0, 60.0]),
            ([2560.0, 1600.0], 2.0, [0.0; 4]),
        ]
    }

    #[test]
    fn phone_geometry_unchanged() {
        // Settled android27 geometry: factor 2.0, 1560x720 units.
        let l = ResponsiveLayout::new([3120.0, 1440.0], 3.5, [0.0; 4]);
        assert!((l.factor - 2.0).abs() < 1e-9, "factor {}", l.factor);
        assert!((l.scaled[0] - 1560.0).abs() < 1e-9);
        assert!((l.scaled[1] - 720.0).abs() < 1e-9);
    }

    #[test]
    fn windows_inside_safe_area_no_overlap() {
        for (phys, density, insets) in configs() {
            let l = ResponsiveLayout::new(phys, density, insets);
            for frac in [[1.0, 1.0], [0.5, 1.0], [0.62, 0.8], [0.3, 0.5]] {
                let r = l.window_rect(frac);
                assert!(r[0] >= l.safe[0] - 1e-9 && r[1] >= l.safe[1] - 1e-9, "{phys:?} {r:?}");
                assert!(r[0] + r[2] <= l.safe[0] + l.safe[2] + 1e-9, "{phys:?} {r:?}");
                assert!(r[1] + r[3] <= l.safe[1] + l.safe[3] + 1e-9, "{phys:?} {r:?}");
            }
            for n in [1, 2, 3] {
                let cols = l.columns(n);
                for (i, a) in cols.iter().enumerate() {
                    assert!(a[0] >= l.safe[0] - 1e-9);
                    assert!(a[0] + a[2] <= l.safe[0] + l.safe[2] + 1e-9, "{phys:?} n={n} {a:?}");
                    for b in cols.iter().skip(i + 1) {
                        assert!(!rects_overlap(*a, *b), "{phys:?} n={n} {a:?} {b:?}");
                    }
                }
            }
            // Oversized/off-screen rects clamp inside.
            let r = l.clamp_rect([-500.0, -500.0, 100000.0, 100000.0]);
            assert!(r[0] >= l.safe[0] && r[1] >= l.safe[1]);
            assert!(r[0] + r[2] <= l.safe[0] + l.safe[2] + 1e-9);
            assert!(r[1] + r[3] <= l.safe[1] + l.safe[3] + 1e-9);
        }
    }

    #[test]
    fn touch_targets_and_text_readable() {
        for (phys, density, insets) in configs() {
            let l = ResponsiveLayout::new(phys, density, insets);
            // A standard ~96-unit button and 32-unit text must not
            // fall below 44dp / ~14sp on any configuration.
            let button_dp = 96.0 / l.units_per_dp();
            let text_sp = 32.0 / l.units_per_dp();
            assert!(button_dp >= MIN_TOUCH_DP - 1e-9, "{phys:?} button {button_dp}dp");
            assert!(text_sp >= 14.0 - 1e-9, "{phys:?} text {text_sp}sp");
            assert!(l.min_touch_units() / l.units_per_dp() >= MIN_TOUCH_DP - 1e-9);
        }
    }

    #[test]
    fn rotation_and_resize() {
        for (phys, density, insets) in configs() {
            let a = ResponsiveLayout::new(phys, density, insets);
            let b = ResponsiveLayout::new([phys[1], phys[0]], density, [insets[1], insets[0], insets[3], insets[2]]);
            assert_eq!(a.is_landscape(), !b.is_landscape() || phys[0] == phys[1]);
            for l in [a, b] {
                let r = l.window_rect([1.0, 1.0]);
                assert!(r[2] <= l.safe[2] + 1e-9 && r[3] <= l.safe[3] + 1e-9);
                assert!(l.factor.is_finite() && l.factor > 0.0);
            }
        }
    }

    #[test]
    fn invalid_inputs_normalized() {
        for (phys, density) in [([0.0, 0.0], 0.0), ([f64::NAN, 720.0], f64::NAN), ([1280.0, 720.0], 99.0)] {
            let l = ResponsiveLayout::new(
                [if phys[0].is_finite() { phys[0] } else { 1280.0 }, phys[1]],
                density,
                [0.0; 4],
            );
            assert!(l.factor.is_finite() && l.factor > 0.0);
            assert!(l.scaled[0].is_finite() && l.scaled[1].is_finite());
        }
    }
    #[test]
    fn inventory_grid_balanced_alone_and_split() {
        // Alone full-width, half split, trade third (1560x720 UI).
        let alone = inventory_grid(1480.0, 560.0, 36, 88.0, 150.0);
        assert_eq!(alone.columns, 11, "{alone:?}");
        assert!(alone.total_h <= 560.0 && alone.slot >= 88.0);
        let half = inventory_grid(700.0, 560.0, 36, 88.0, 150.0);
        assert_eq!(half.columns, 7, "{half:?}");
        assert!(half.slot >= 88.0);
        let third = inventory_grid(445.0, 560.0, 36, 88.0, 150.0);
        assert_eq!(third.columns, 6, "{third:?}");
        for g in [alone, half, third] {
            assert!(g.columns * g.rows >= 36);
            assert!(g.slot * g.columns as f64
                + g.spacing * (g.columns - 1) as f64
                <= 1480.0 + 1e-9);
        }
    }

    #[test]
    fn diary_layout_fits_all_scenes() {
        for (fw, fh) in [(1544.0, 704.0), (1244.0, 644.0), (764.0, 704.0), (800.0, 450.0)] {
            let d = diary_layout(fw, fh);
            assert!(d.content_w <= fw && d.content_h <= fh, "{fw}x{fh} {d:?}");
            assert!(d.book_w <= d.content_w && d.book_h <= d.content_h);
            assert!(d.xp_w <= d.content_w && d.xp_fill_w < d.xp_w);
            assert!((d.page_w * 2.0 - d.book_w).abs() < 1e-9);
        }
        let phone = diary_layout(1544.0, 704.0);
        assert_eq!(phone.content_w, 1198.0);
        assert_eq!(phone.book_w, 975.0);
        assert_eq!(phone.book_h, 600.0);
    }

    #[test]
    fn visual_scenes_bounds() {
        // Scenes: HUD alone, split halves, trade thirds, diary,
        // map at listed resolutions -- bounds only (no emulator
        // render claimed; phone screenshots are the visual proof).
        for (phys, density, insets) in configs() {
            let l = ResponsiveLayout::new(phys, density, insets);
            let scenes = [
                l.window_rect([1.0, 1.0]),
                l.window_rect([0.5, 1.0]),
            ];
            for r in scenes {
                assert!(r[0] >= l.safe[0] - 1e-9 && r[1] >= l.safe[1] - 1e-9);
                assert!(r[0] + r[2] <= l.safe[0] + l.safe[2] + 1e-9);
                assert!(r[1] + r[3] <= l.safe[1] + l.safe[3] + 1e-9);
            }
            let cols = l.columns(3);
            for a in &cols {
                for b in cols.iter().skip(1) {
                    if a[0] != b[0] {
                        assert!(!rects_overlap(*a, *b));
                    }
                }
            }
            // Touch target measured in dp at this density.
            assert!(96.0 / l.units_per_dp() >= MIN_TOUCH_DP - 1e-9);
        }
    }
}
