//! Main tabbed visualization views for pressure, boundary layer, polars, geometry and log.

mod boundary_layer_view;
mod geometry_view;
mod log_view;
mod polar_view;
mod pressure_view;

pub use boundary_layer_view::{BlQuantity, BoundaryLayerView};
pub use geometry_view::{mean_line, GeometryView};
pub use log_view::LogView;
pub use polar_view::PolarView;
pub use pressure_view::{displacement_surface, sonic_cp, split_at_leading_edge, PressureView};
