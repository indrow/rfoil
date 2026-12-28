//! Accumulated polars and their plain-text / CSV file formats.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use rfoil_core::polar_file::PolarRow;
use rfoil_core::{OperatingPoint, PolarFile, Scaling, Settings};

/// Lift-to-drag ratio when the solution is viscous and drag is positive.
pub fn lift_to_drag(point: &OperatingPoint) -> Option<f64> {
    (point.viscous && point.cd > 0.0).then_some(point.cl / point.cd)
}

/// Formats a float compactly (similar to Python's `:g` with 6 significant digits).
pub fn format_compact(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if !value.is_finite() {
        return value.to_string();
    }
    let abs = value.abs();
    if !(1.0e-4..1.0e6).contains(&abs) {
        let s = format!("{value:.5e}");
        let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let mantissa = trim_decimal_zeros(mantissa);
        let exp_val: i32 = exp.parse().unwrap_or(0);
        return format!("{mantissa}e{exp_val:+03}");
    }
    let digits_before = if abs >= 1.0 { abs.log10().floor() as usize + 1 } else { 0 };
    let decimals = 6usize.saturating_sub(digits_before);
    let s = format!("{value:.decimals$}");
    trim_decimal_zeros(&s)
}

fn trim_decimal_zeros(s: &str) -> String {
    if let Some((whole, frac)) = s.split_once('.') {
        let trimmed = frac.trim_end_matches('0');
        if trimmed.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{trimmed}")
        }
    } else {
        s.to_string()
    }
}

/// How one kind of polar varies Reynolds and Mach number with CL, as numbered
/// and worded in the header of a plain-text polar file.
struct ScalingLaw {
    reynolds_type: u8,
    mach_type: u8,
    reynolds_law: &'static str,
    mach_law: &'static str,
}

impl ScalingLaw {
    fn of(scaling: Scaling) -> Self {
        let (reynolds_type, mach_type, reynolds_law, mach_law) = match scaling {
            Scaling::Fixed => (1, 1, "fixed", "fixed"),
            Scaling::FixedLift => (2, 2, "~ 1/sqrt(CL)", "~ 1/sqrt(CL)"),
            Scaling::FixedLiftAndSpeed => (3, 1, "~ 1/CL", "fixed"),
        };
        Self { reynolds_type, mach_type, reynolds_law, mach_law }
    }
}

/// Converged operating points for one airfoil and one set of conditions.
///
/// Conditions and quantities that an imported file does not state are NaN.
#[derive(Clone, Debug)]
pub struct Polar {
    pub airfoil: String,
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    pub xtr_top: f64,
    pub xtr_bottom: f64,
    pub scaling: Scaling,
    pub points: Vec<OperatingPoint>,
    /// Name of the file an imported polar was read from.
    pub source: Option<String>,
    /// Whether the polar is drawn.
    pub visible: bool,
}

impl Polar {
    pub fn for_settings(airfoil: &str, settings: &Settings) -> Self {
        Self {
            airfoil: airfoil.to_string(),
            reynolds: settings.reynolds,
            mach: settings.mach,
            ncrit: settings.ncrit,
            xtr_top: settings.xtr_top,
            xtr_bottom: settings.xtr_bottom,
            scaling: settings.scaling,
            points: Vec::new(),
            source: None,
            visible: true,
        }
    }

    /// Reads an XFOIL polar save file, an rfoil export or a CSV table.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let file = PolarFile::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| e.to_string())?;
        let name = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        let viscous = file.reynolds != 0.0;
        let point = |row: &PolarRow| OperatingPoint {
            alpha: row.alpha,
            cl: row.cl,
            cd: row.cd,
            cdp: row.cdp,
            cm: row.cm,
            xtr_top: row.xtr_top,
            xtr_bottom: row.xtr_bottom,
            viscous,
            converged: true,
            ..OperatingPoint::default()
        };
        Ok(Self {
            points: file.rows.iter().map(point).collect(),
            airfoil: file.airfoil.unwrap_or_else(|| name(path.file_stem())),
            reynolds: file.reynolds,
            mach: file.mach,
            ncrit: file.ncrit,
            xtr_top: file.xtr_top,
            xtr_bottom: file.xtr_bottom,
            scaling: file.scaling,
            source: Some(name(path.file_name())),
            visible: true,
        })
    }

    pub fn label(&self) -> String {
        let mut label = self.airfoil.clone();
        if self.reynolds <= 0.0 {
            label.push_str("  inviscid");
        } else if !self.reynolds.is_nan() {
            let _ = write!(label, "  Re {}M", format_compact(self.reynolds / 1.0e6));
        }
        if self.mach > 0.0 {
            let _ = write!(label, "  M {}", format_compact(self.mach));
        }
        if self.scaling != Scaling::Fixed {
            let _ = write!(label, "  type {}", ScalingLaw::of(self.scaling).reynolds_type);
        }
        if let Some(source) = &self.source {
            let _ = write!(label, "  [{source}]");
        }
        label
    }

    /// True if points computed with `settings` belong in this polar.  Never true
    /// for an imported polar, so that it stays as it was read.
    pub fn matches(&self, airfoil: &str, settings: &Settings) -> bool {
        self.source.is_none()
            && self.airfoil == airfoil
            && self.reynolds == settings.reynolds
            && self.mach == settings.mach
            && self.ncrit == settings.ncrit
            && self.xtr_top == settings.xtr_top
            && self.xtr_bottom == settings.xtr_bottom
            && self.scaling == settings.scaling
    }

    /// Inserts a converged point, replacing any existing one at the same alpha.
    pub fn add(&mut self, point: OperatingPoint) {
        if !point.converged {
            return;
        }
        self.points.retain(|p| (p.alpha - point.alpha).abs() > 1.0e-6);
        self.points.push(point);
        self.points.sort_by(|a, b| a.alpha.total_cmp(&b.alpha));
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Formats the polar as an XFOIL-style plain-text table with a header block.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out);
        let _ = writeln!(out, "       rfoil polar");
        let _ = writeln!(out);
        let _ = writeln!(out, " Calculated polar for: {}", self.airfoil);
        let _ = writeln!(out);
        let law = ScalingLaw::of(self.scaling);
        let _ = writeln!(
            out,
            " {} {} {:<28}   Mach number {}",
            law.reynolds_type,
            law.mach_type,
            format!("Reynolds number {}", law.reynolds_law),
            law.mach_law
        );
        let _ = writeln!(out);
        let _ = writeln!(out, " xtrf =   {:.3} (top)        {:.3} (bottom)", self.xtr_top, self.xtr_bottom);
        let _ = writeln!(
            out,
            " Mach = {:7.3}     Re = {:9.3} e 6     Ncrit = {:7.3}",
            self.mach,
            self.reynolds / 1.0e6,
            self.ncrit
        );
        let _ = writeln!(out);
        let _ = writeln!(out, "   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr");
        let _ = writeln!(out, "  ------ -------- --------- --------- -------- -------- --------");
        for p in &self.points {
            let _ = writeln!(
                out,
                "  {:6.3} {:8.4} {:9.5} {:9.5} {:8.4} {:8.4} {:8.4}",
                p.alpha, p.cl, p.cd, p.cdp, p.cm, p.xtr_top, p.xtr_bottom
            );
        }
        out
    }

    /// Formats the polar as CSV matching the reference column order.
    pub fn to_csv(&self) -> String {
        let mut out = String::from("alpha,cl,cd,cdp,cm,xtr_top,xtr_bottom\n");
        for p in &self.points {
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{}",
                format_compact(p.alpha),
                format_compact(p.cl),
                format_compact(p.cd),
                format_compact(p.cdp),
                format_compact(p.cm),
                format_compact(p.xtr_top),
                format_compact(p.xtr_bottom)
            );
        }
        out
    }

    /// Writes CSV when the extension is `.csv`, otherwise the plain-text polar format.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let is_csv = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("csv"));
        let contents = if is_csv { self.to_csv() } else { self.to_text() };
        fs::write(path, contents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_point(alpha: f64, cl: f64, cd: f64, converged: bool) -> OperatingPoint {
        OperatingPoint {
            alpha,
            cl,
            cm: -0.05,
            cd,
            cdf: cd * 0.6,
            cdp: cd * 0.4,
            cp_min: -1.2,
            xtr_top: 0.45,
            xtr_bottom: 0.85,
            mach: 0.0,
            reynolds: 1.0e6,
            viscous: true,
            converged,
            iterations: 8,
            rms_change: 1.0e-5,
        }
    }

    #[test]
    fn label_formats_viscous_inviscid_and_mach() {
        let viscous = Polar::for_settings("NACA 2412", &Settings { reynolds: 1.0e6, ..Settings::default() });
        assert_eq!(viscous.label(), "NACA 2412  Re 1M");

        let inviscid = Polar::for_settings("NACA 0012", &Settings::default());
        assert_eq!(inviscid.label(), "NACA 0012  inviscid");

        let comp = Polar::for_settings("NACA 2412", &Settings { reynolds: 3.5e6, mach: 0.25, ..Settings::default() });
        assert_eq!(comp.label(), "NACA 2412  Re 3.5M  M 0.25");

        let scaled = Settings { reynolds: 1.0e6, scaling: Scaling::FixedLiftAndSpeed, ..Settings::default() };
        assert_eq!(Polar::for_settings("NACA 2412", &scaled).label(), "NACA 2412  Re 1M  type 3");
    }

    #[test]
    fn matches_requires_identical_conditions() {
        let s = Settings { reynolds: 1.0e6, mach: 0.1, ncrit: 9.0, ..Settings::default() };
        let polar = Polar::for_settings("NACA 2412", &s);
        assert!(polar.matches("NACA 2412", &s));
        assert!(!polar.matches("NACA 0012", &s));
        assert!(!polar.matches("NACA 2412", &Settings { reynolds: 2.0e6, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { mach: 0.2, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { ncrit: 7.0, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { xtr_top: 0.2, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { xtr_bottom: 0.3, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { scaling: Scaling::FixedLift, ..s.clone() }));
        assert!(!polar.matches("NACA 2412", &Settings { scaling: Scaling::FixedLiftAndSpeed, ..s }));
    }

    #[test]
    fn add_ignores_unconverged_replaces_same_alpha_and_sorts() {
        let mut polar = Polar::for_settings("NACA 2412", &Settings { reynolds: 1.0e6, ..Settings::default() });
        polar.add(sample_point(4.0, 0.65, 0.008, true));
        polar.add(sample_point(0.0, 0.22, 0.006, true));
        polar.add(sample_point(2.0, 0.44, 0.007, false));
        polar.add(sample_point(4.0 + 1.0e-8, 0.68, 0.0081, true));
        assert_eq!(polar.len(), 2);
        assert_eq!(polar.points[0].alpha, 0.0);
        assert_eq!(polar.points[1].cl, 0.68);
    }

    #[test]
    fn exports_text_and_csv_formats() {
        let mut polar = Polar::for_settings("NACA 2412", &Settings { reynolds: 1.0e6, ..Settings::default() });
        polar.add(sample_point(4.0, 0.65, 0.008, true));

        let text = polar.to_text();
        assert!(text.contains("rfoil polar"));
        assert!(text.contains("Calculated polar for: NACA 2412"));
        assert!(text.contains("alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr"));
        assert!(text.contains("4.000"));

        let csv = polar.to_csv();
        assert!(csv.starts_with("alpha,cl,cd,cdp,cm,xtr_top,xtr_bottom\n"));
        assert!(csv.contains("4,0.65,0.008,0.0032,-0.05,0.45,0.85\n"));
    }

    #[test]
    fn text_header_records_the_scaling() {
        let header = |scaling| {
            let settings = Settings { reynolds: 1.0e6, scaling, ..Settings::default() };
            Polar::for_settings("NACA 2412", &settings).to_text()
        };
        assert!(header(Scaling::Fixed).contains("\n 1 1 Reynolds number fixed          Mach number fixed\n"));
        assert!(header(Scaling::FixedLift).contains("\n 2 2 Reynolds number ~ 1/sqrt(CL)   Mach number ~ 1/sqrt(CL)\n"));
        assert!(
            header(Scaling::FixedLiftAndSpeed).contains("\n 3 1 Reynolds number ~ 1/CL         Mach number fixed\n")
        );
    }

    #[test]
    fn imported_polar_keeps_its_points_and_never_mixes_with_computed_ones() {
        let settings = Settings { reynolds: 3.0e6, mach: 0.1, scaling: Scaling::FixedLift, ..Settings::default() };
        let mut polar = Polar::for_settings("NACA 2412", &settings);
        polar.add(sample_point(0.0, 0.25, 0.006, true));
        polar.add(sample_point(4.0, 0.65, 0.008, true));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tunnel.txt");
        polar.save(&path).unwrap();
        let read = Polar::load(&path).unwrap();
        assert_eq!(read.label(), format!("{}  [tunnel.txt]", polar.label()));
        assert_eq!((read.reynolds, read.mach, read.ncrit, read.scaling), (3.0e6, 0.1, 9.0, Scaling::FixedLift));
        assert_eq!(read.to_text(), polar.to_text());
        assert!(polar.matches("NACA 2412", &settings) && !read.matches("NACA 2412", &settings));

        // CSV states no conditions; the file name stands in for the airfoil
        let path = dir.path().join("tunnel.csv");
        polar.save(&path).unwrap();
        let read = Polar::load(&path).unwrap();
        assert_eq!(read.label(), "tunnel  [tunnel.csv]");
        assert_eq!(read.to_csv(), polar.to_csv());
    }

    #[test]
    fn lift_to_drag_handles_inviscid_and_zero_drag() {
        let inviscid = OperatingPoint { viscous: false, cl: 0.5, cd: 0.0, ..OperatingPoint::default() };
        assert_eq!(lift_to_drag(&inviscid), None);
        let viscous = sample_point(4.0, 0.64, 0.008, true);
        assert!((lift_to_drag(&viscous).unwrap() - 80.0).abs() < 1.0e-9);
    }
}
