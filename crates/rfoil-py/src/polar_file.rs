use pyo3::prelude::*;
use rfoil_core::polar_file::{PolarFile, PolarRow};

use crate::settings::scaling_name;
use crate::to_py_err;

/// A polar table read from an XFOIL save file, an rfoil export or CSV data.
///
/// Conditions and columns the file does not list are ``nan``; ``airfoil`` is
/// ``None`` if the file does not name one.
#[pyclass(name = "PolarFile", module = "rfoil._core", frozen, get_all)]
pub struct PyPolarFile {
    pub airfoil: Option<String>,
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    pub xtr_top: f64,
    pub xtr_bottom: f64,
    pub scaling: &'static str,
    /// ``(alpha, cl, cd, cdp, cm, xtr_top, xtr_bottom)`` per point.
    pub rows: Vec<(f64, f64, f64, f64, f64, f64, f64)>,
}

#[pymethods]
impl PyPolarFile {
    #[staticmethod]
    fn parse(text: &str) -> PyResult<Self> {
        let file = PolarFile::parse(text).map_err(to_py_err)?;
        let row = |r: &PolarRow| (r.alpha, r.cl, r.cd, r.cdp, r.cm, r.xtr_top, r.xtr_bottom);
        Ok(Self {
            rows: file.rows.iter().map(row).collect(),
            airfoil: file.airfoil,
            reynolds: file.reynolds,
            mach: file.mach,
            ncrit: file.ncrit,
            xtr_top: file.xtr_top,
            xtr_bottom: file.xtr_bottom,
            scaling: scaling_name(file.scaling),
        })
    }
}
