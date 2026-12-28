//! Interactive GPU-accelerated 2D scientific plot engine.

mod canvas_view;
mod primitives;
mod viewport;

pub use canvas_view::PlotView;
pub use primitives::{LegendCorner, MarkerShape, PlotModel, PlotSeries, RefAxis, ReferenceLine, StrokeStyle};
pub use viewport::{compute_auto_bounds, format_tick, nice_ticks, AxisRange, AxisSyncEvent, LinkedAxis, PlotViewport};
