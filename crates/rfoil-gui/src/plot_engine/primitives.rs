//! Data primitives for the GPU-accelerated 2D scientific plot engine.

use gpui::{Hsla, SharedString};

/// Stroke style for plotted series and reference lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeStyle {
    #[default]
    Solid,
    Dashed,
}

/// Optional point marker rendered at every finite sample of a series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MarkerShape {
    #[default]
    None,
    FilledCircle(f32),
    OpenRing(f32),
}

/// One curve or scatter series in data coordinates.
#[derive(Clone, Debug)]
pub struct PlotSeries {
    pub label: Option<SharedString>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub color: Hsla,
    pub line_width: f32,
    pub stroke: StrokeStyle,
    pub marker: MarkerShape,
}

impl PlotSeries {
    pub fn line(x: Vec<f64>, y: Vec<f64>, color: Hsla, line_width: f32) -> Self {
        Self { label: None, x, y, color, line_width, stroke: StrokeStyle::Solid, marker: MarkerShape::None }
    }

    pub fn with_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn dashed(mut self) -> Self {
        self.stroke = StrokeStyle::Dashed;
        self
    }

    pub fn with_marker(mut self, marker: MarkerShape) -> Self {
        self.marker = marker;
        self
    }

    pub fn no_line(mut self) -> Self {
        self.line_width = 0.0;
        self
    }
}

/// Orientation of a constant-value reference line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefAxis {
    Horizontal,
    Vertical,
}

/// A horizontal or vertical guideline spanning the entire plot area.
#[derive(Clone, Debug)]
pub struct ReferenceLine {
    pub axis: RefAxis,
    pub value: f64,
    pub color: Hsla,
    pub dashed: bool,
    pub label: Option<SharedString>,
}

/// Corner placement for the in-plot legend box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendCorner {
    #[default]
    None,
    TopRight,
    BottomRight,
}

/// Complete declarative description of a 2D scientific plot.
#[derive(Clone, Debug)]
pub struct PlotModel {
    pub x_label: SharedString,
    pub y_label: SharedString,
    pub invert_y: bool,
    pub aspect_locked: bool,
    pub show_x_ticks: bool,
    pub show_y_ticks: bool,
    pub show_grid: bool,
    pub series: Vec<PlotSeries>,
    pub reference_lines: Vec<ReferenceLine>,
    pub legend: LegendCorner,
    pub overlay_text: Option<(SharedString, Hsla)>,
    pub empty_hint: Option<SharedString>,
    pub default_x_range: Option<(f64, f64)>,
    pub default_y_range: Option<(f64, f64)>,
}

impl Default for PlotModel {
    fn default() -> Self {
        Self {
            x_label: "".into(),
            y_label: "".into(),
            invert_y: false,
            aspect_locked: false,
            show_x_ticks: true,
            show_y_ticks: true,
            show_grid: true,
            series: Vec::new(),
            reference_lines: Vec::new(),
            legend: LegendCorner::None,
            overlay_text: None,
            empty_hint: None,
            default_x_range: None,
            default_y_range: None,
        }
    }
}
