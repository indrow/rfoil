//! Viewport transforms, nice tick calculation, and linked axis state.

use gpui::{point, px, Bounds, EventEmitter, Pixels, Point};

use crate::plot_engine::primitives::PlotModel;

/// Inclusive numeric interval along one plot axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisRange {
    pub min: f64,
    pub max: f64,
}

impl AxisRange {
    pub fn new(min: f64, max: f64) -> Self {
        if !min.is_finite() || !max.is_finite() {
            return Self { min: 0.0, max: 1.0 };
        }
        if (max - min).abs() < 1.0e-12 {
            let pad = if min.abs() < 1.0 { 0.5 } else { min.abs() * 0.1 };
            Self { min: min - pad, max: max + pad }
        } else if min < max {
            Self { min, max }
        } else {
            Self { min: max, max: min }
        }
    }

    pub fn span(self) -> f64 {
        (self.max - self.min).max(1.0e-12)
    }

    pub fn center(self) -> f64 {
        0.5 * (self.min + self.max)
    }

    /// Zooms the range around `anchor` (in data units) by `factor`.
    /// Values `< 1.0` zoom in; values `> 1.0` zoom out.
    pub fn zoom_around(self, anchor: f64, factor: f64) -> Self {
        let f = factor.clamp(0.05, 20.0);
        let new_min = anchor + (self.min - anchor) * f;
        let new_max = anchor + (self.max - anchor) * f;
        let span = (new_max - new_min).abs();
        if !(1.0e-9..=1.0e9).contains(&span) || !span.is_finite() {
            return self;
        }
        Self::new(new_min, new_max)
    }

    pub fn pan(self, delta: f64) -> Self {
        Self { min: self.min + delta, max: self.max + delta }
    }
}

/// Event emitted when a plot updates a shared axis.
#[derive(Clone, Copy, Debug)]
pub struct AxisSyncEvent {
    pub range: Option<AxisRange>,
    pub source_id: gpui::EntityId,
}

/// Shared axis state that synchronizes zoom/pan/reset across linked plot views.
#[derive(Default)]
pub struct LinkedAxis {
    pub range: Option<AxisRange>,
}

impl EventEmitter<AxisSyncEvent> for LinkedAxis {}

impl LinkedAxis {
    pub fn new() -> Self {
        Self { range: None }
    }
}

/// Mutable view window for one [`PlotView`](crate::plot_engine::PlotView).
#[derive(Clone, Debug)]
pub struct PlotViewport {
    pub x: AxisRange,
    pub y: AxisRange,
    pub auto_x: bool,
    pub auto_y: bool,
    pub invert_y: bool,
    pub aspect_locked: bool,
    pub y_center_hint: Option<f64>,
}

impl Default for PlotViewport {
    fn default() -> Self {
        Self {
            x: AxisRange::new(0.0, 1.0),
            y: AxisRange::new(0.0, 1.0),
            auto_x: true,
            auto_y: true,
            invert_y: false,
            aspect_locked: false,
            y_center_hint: None,
        }
    }
}

impl PlotViewport {
    /// Computes the displayed Y range, enforcing 1:1 data-unit scaling when `aspect_locked` is set.
    pub fn effective_y_range(&self, plot_width: f32, plot_height: f32) -> AxisRange {
        if !self.aspect_locked || plot_width <= 1.0 || plot_height <= 1.0 {
            return self.y;
        }
        let half = 0.5 * self.x.span() * (plot_height as f64 / plot_width as f64);
        let center = self.y_center_hint.unwrap_or_else(|| self.y.center());
        AxisRange::new(center - half, center + half)
    }

    pub fn data_to_pixel(&self, x: f64, y: f64, rect: Bounds<Pixels>) -> Point<Pixels> {
        let w = rect.size.width.as_f32().max(1.0);
        let h = rect.size.height.as_f32().max(1.0);
        let y_range = self.effective_y_range(w, h);
        let u = ((x - self.x.min) / self.x.span()) as f32;
        let v_raw = ((y - y_range.min) / y_range.span()) as f32;
        let v = if self.invert_y { v_raw } else { 1.0 - v_raw };
        point(rect.origin.x + px(u * w), rect.origin.y + px(v * h))
    }

    pub fn pixel_to_data(&self, pos: Point<Pixels>, rect: Bounds<Pixels>) -> (f64, f64) {
        let w = rect.size.width.as_f32().max(1.0);
        let h = rect.size.height.as_f32().max(1.0);
        let y_range = self.effective_y_range(w, h);
        let u = ((pos.x - rect.origin.x).as_f32() / w) as f64;
        let v = ((pos.y - rect.origin.y).as_f32() / h) as f64;
        let v_data = if self.invert_y { v } else { 1.0 - v };
        let x = self.x.min + u * self.x.span();
        let y = y_range.min + v_data * y_range.span();
        (x, y)
    }
}

/// Computes padded auto-fit X and Y ranges from the finite samples of `model`.
pub fn compute_auto_bounds(model: &PlotModel) -> (AxisRange, AxisRange) {
    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;

    for series in &model.series {
        for (&x, &y) in series.x.iter().zip(&series.y) {
            if x.is_finite() && y.is_finite() {
                x_min = x_min.min(x);
                x_max = x_max.max(x);
                y_min = y_min.min(y);
                y_max = y_max.max(y);
            }
        }
    }

    let x_range = if let Some((lo, hi)) = model.default_x_range {
        AxisRange::new(lo, hi)
    } else if x_min.is_finite() && x_max.is_finite() {
        let span = (x_max - x_min).max(1.0e-6);
        let pad = span * 0.06;
        AxisRange::new(x_min - pad, x_max + pad)
    } else {
        AxisRange::new(0.0, 1.0)
    };

    let y_range = if let Some((lo, hi)) = model.default_y_range {
        AxisRange::new(lo, hi)
    } else if y_min.is_finite() && y_max.is_finite() {
        let span = (y_max - y_min).max(1.0e-6);
        let pad = span * 0.08;
        AxisRange::new(y_min - pad, y_max + pad)
    } else {
        AxisRange::new(0.0, 1.0)
    };

    (x_range, y_range)
}

/// Generates pleasing axis ticks spaced by `1`, `2`, or `5 × 10^n`.
pub fn nice_ticks(min: f64, max: f64, target_count: usize) -> (Vec<f64>, f64) {
    if !min.is_finite() || !max.is_finite() || max <= min || target_count == 0 {
        return (vec![], 1.0);
    }
    let span = max - min;
    let rough = span / target_count.max(1) as f64;
    let mag = 10.0_f64.powf(rough.log10().floor());
    let norm = rough / mag;
    let nice = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    let step = (nice * mag).max(1.0e-12);
    let first = (min / step).ceil() * step;
    let mut ticks = Vec::new();
    let mut value = first;
    let limit = max + step * 1.0e-6;
    let mut guard = 0usize;
    while value <= limit && guard < 128 {
        let snapped = if value.abs() < step * 1.0e-9 { 0.0 } else { value };
        ticks.push(snapped);
        value += step;
        guard += 1;
    }
    (ticks, step)
}

/// Formats a tick value with decimal precision derived from the tick step.
pub fn format_tick(value: f64, step: f64) -> String {
    if value.abs() < step * 1.0e-9 {
        return "0".to_string();
    }
    let decimals = if step >= 1.0 { 0 } else { (-step.log10()).ceil().clamp(0.0, 6.0) as usize };
    format!("{value:.decimals$}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot_engine::primitives::PlotSeries;
    use gpui::{rgb, size};

    #[test]
    fn roundtrips_data_and_pixel_normal_and_inverted() {
        let rect = Bounds { origin: point(px(50.0), px(20.0)), size: size(px(400.0), px(200.0)) };
        for invert_y in [false, true] {
            let vp = PlotViewport {
                x: AxisRange::new(-0.2, 1.2),
                y: AxisRange::new(-2.0, 1.0),
                invert_y,
                ..PlotViewport::default()
            };
            let px_pt = vp.data_to_pixel(0.5, -0.5, rect);
            let (dx, dy) = vp.pixel_to_data(px_pt, rect);
            assert!((dx - 0.5).abs() < 1.0e-4, "dx={dx}");
            assert!((dy - (-0.5)).abs() < 1.0e-4, "dy={dy}");
        }
    }

    #[test]
    fn inverted_y_places_smaller_values_higher_on_screen() {
        let rect = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(300.0), px(300.0)) };
        let vp = PlotViewport {
            x: AxisRange::new(0.0, 1.0),
            y: AxisRange::new(-3.0, 1.0),
            invert_y: true,
            ..PlotViewport::default()
        };
        let suction_peak = vp.data_to_pixel(0.1, -2.5, rect);
        let stagnation = vp.data_to_pixel(0.0, 1.0, rect);
        assert!(suction_peak.y < stagnation.y);
    }

    #[test]
    fn aspect_locked_preserves_square_data_units() {
        let vp = PlotViewport {
            x: AxisRange::new(-0.1, 1.1),
            y: AxisRange::new(-0.1, 0.1),
            aspect_locked: true,
            y_center_hint: Some(0.0),
            ..PlotViewport::default()
        };
        let y_range = vp.effective_y_range(600.0, 200.0);
        let x_per_px = vp.x.span() / 600.0;
        let y_per_px = y_range.span() / 200.0;
        assert!((x_per_px - y_per_px).abs() < 1.0e-9);
    }

    #[test]
    fn zoom_and_pan_preserve_anchor_and_shift() {
        let range = AxisRange::new(0.0, 10.0);
        let zoomed = range.zoom_around(2.0, 0.5);
        assert!((zoomed.span() - 5.0).abs() < 1.0e-9);
        assert!((zoomed.min - 1.0).abs() < 1.0e-9);
        assert!((zoomed.max - 6.0).abs() < 1.0e-9);

        let panned = zoomed.pan(3.0);
        assert!((panned.min - 4.0).abs() < 1.0e-9);
        assert!((panned.max - 9.0).abs() < 1.0e-9);
    }

    #[test]
    fn nice_ticks_uses_clean_steps_and_auto_bounds_skips_nan() {
        let (ticks, step) = nice_ticks(-0.05, 1.15, 6);
        assert!((step - 0.2).abs() < 1.0e-9);
        assert!(ticks.contains(&0.0));
        assert!(ticks.contains(&1.0));
        assert_eq!(format_tick(0.4, step), "0.4");

        let model = PlotModel {
            series: vec![PlotSeries::line(vec![0.0, 0.5, 1.0], vec![1.0, f64::NAN, 3.0], rgb(0xffffff).into(), 1.5)],
            ..PlotModel::default()
        };
        let (xr, yr) = compute_auto_bounds(&model);
        assert!(xr.min < 0.0 && xr.max > 1.0);
        assert!(yr.min < 1.0 && yr.max > 3.0);
    }
}
