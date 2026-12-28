//! Reader for polar tables: XFOIL save files, rfoil exports and CSV data.
//!
//! All of them are a line of column labels followed by rows of numbers.  The
//! plain-text files also carry the airfoil name and conditions in a header.

use crate::analysis::Scaling;
use crate::error::{Error, Result};

/// One row of a polar table.  Quantities the file does not list are NaN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolarRow {
    /// Angle of attack in degrees.
    pub alpha: f64,
    pub cl: f64,
    pub cd: f64,
    /// Pressure drag.
    pub cdp: f64,
    pub cm: f64,
    /// Transition x/c on the top and bottom surfaces.
    pub xtr_top: f64,
    pub xtr_bottom: f64,
}

/// A polar read from a file.  Conditions the file does not state are NaN.
#[derive(Clone, Debug, PartialEq)]
pub struct PolarFile {
    pub airfoil: Option<String>,
    pub reynolds: f64,
    pub mach: f64,
    pub ncrit: f64,
    /// Forced transition x/c on the top and bottom surfaces.
    pub xtr_top: f64,
    pub xtr_bottom: f64,
    pub scaling: Scaling,
    /// The rows in the order of the file.
    pub rows: Vec<PolarRow>,
}

impl PolarFile {
    /// Parses the text of a polar file.
    ///
    /// The columns are found by their labels, in any order; `CL` and at least
    /// one more known column are required and unknown columns are ignored.
    pub fn parse(text: &str) -> Result<Self> {
        let mut polar = Self {
            airfoil: None,
            reynolds: f64::NAN,
            mach: f64::NAN,
            ncrit: f64::NAN,
            xtr_top: f64::NAN,
            xtr_bottom: f64::NAN,
            scaling: Scaling::Fixed,
            rows: Vec::new(),
        };
        let mut columns: Option<Vec<Option<Column>>> = None;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_start_matches('\u{feff}').trim();
            let is_rule = line.chars().all(|c| c == '-' || c.is_whitespace());
            if is_rule || line.starts_with('#') {
                continue; // also blank lines
            }
            match &columns {
                Some(columns) => {
                    let located = |reason| Error::PolarFile(format!("line {}: {reason}", index + 1));
                    polar.rows.push(parse_row(line, columns).map_err(located)?);
                }
                None => {
                    columns = column_labels(line);
                    if columns.is_none() {
                        polar.read_header(line);
                    }
                }
            }
        }
        if columns.is_none() {
            return Err(Error::PolarFile("no line of column labels with CL and another known quantity".into()));
        }
        if polar.rows.is_empty() {
            return Err(Error::PolarFile("the table has no rows".into()));
        }
        Ok(polar)
    }

    /// Picks up the conditions stated on a header line.
    fn read_header(&mut self, line: &str) {
        if let Some((_, name)) = line.split_once("polar for:") {
            self.airfoil = Some(name.trim().to_string()).filter(|n| !n.is_empty());
            return;
        }
        if let Some((_, law)) = line.split_once("Reynolds number") {
            let law = law.trim_start();
            self.scaling = if law.starts_with("~ 1/sqrt(CL)") {
                Scaling::FixedLift
            } else if law.starts_with("~ 1/CL") {
                Scaling::FixedLiftAndSpeed
            } else {
                Scaling::Fixed
            };
        }
        let targets = [
            ("xtrf =", &mut self.xtr_top),
            ("(top)", &mut self.xtr_bottom),
            ("Mach =", &mut self.mach),
            ("Re =", &mut self.reynolds),
            ("Ncrit =", &mut self.ncrit),
        ];
        for (key, target) in targets {
            if let Some(value) = number_after(line, key) {
                *target = value;
            }
        }
    }
}

/// Quantities that can be read from a table.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Column {
    Alpha,
    Cl,
    Cd,
    Cdp,
    Cm,
    XtrTop,
    XtrBottom,
}

impl Column {
    fn from_label(label: &str) -> Option<Self> {
        match label.trim().trim_matches('"').to_ascii_lowercase().as_str() {
            "alpha" | "aoa" | "α" => Some(Self::Alpha),
            "cl" => Some(Self::Cl),
            "cd" => Some(Self::Cd),
            "cdp" => Some(Self::Cdp),
            "cm" => Some(Self::Cm),
            "top_xtr" | "xtr_top" => Some(Self::XtrTop),
            "bot_xtr" | "xtr_bottom" => Some(Self::XtrBottom),
            _ => None,
        }
    }
}

/// Splits a line at commas or semicolons if it has any, else at white space.
fn cells(line: &str) -> Vec<&str> {
    match [',', ';'].into_iter().find(|&separator| line.contains(separator)) {
        Some(separator) => line.split(separator).map(str::trim).collect(),
        None => line.split_whitespace().collect(),
    }
}

/// The columns named on `line`, if it is the line of labels.
fn column_labels(line: &str) -> Option<Vec<Option<Column>>> {
    // some files write the transition labels with a space
    let line = line.replace("Top Xtr", "Top_Xtr").replace("Bot Xtr", "Bot_Xtr");
    let columns: Vec<_> = cells(&line).into_iter().map(Column::from_label).collect();
    let known = columns.iter().flatten().count();
    (columns.contains(&Some(Column::Cl)) && known >= 2).then_some(columns)
}

fn parse_row(line: &str, columns: &[Option<Column>]) -> std::result::Result<PolarRow, String> {
    let cells = cells(line);
    if cells.len() < columns.len() {
        return Err(format!("expected {} values, found {}", columns.len(), cells.len()));
    }
    let nan = f64::NAN;
    let mut row = PolarRow { alpha: nan, cl: nan, cd: nan, cdp: nan, cm: nan, xtr_top: nan, xtr_bottom: nan };
    for (cell, column) in cells.into_iter().zip(columns) {
        let target = match column {
            Some(Column::Alpha) => &mut row.alpha,
            Some(Column::Cl) => &mut row.cl,
            Some(Column::Cd) => &mut row.cd,
            Some(Column::Cdp) => &mut row.cdp,
            Some(Column::Cm) => &mut row.cm,
            Some(Column::XtrTop) => &mut row.xtr_top,
            Some(Column::XtrBottom) => &mut row.xtr_bottom,
            None => continue,
        };
        // an empty CSV cell is a missing value
        if !cell.is_empty() {
            *target = cell.parse().map_err(|_| format!("`{cell}` is not a number"))?;
        }
    }
    Ok(row)
}

/// The number following `key`, with an optional separate exponent (`3.000 e 6`).
fn number_after(line: &str, key: &str) -> Option<f64> {
    let (_, rest) = line.split_once(key)?;
    let mut tokens = rest.split_whitespace();
    let number = tokens.next()?;
    if tokens.next() == Some("e") {
        if let Some(value) = tokens.next().and_then(|exponent| format!("{number}e{exponent}").parse().ok()) {
            return Some(value);
        }
    }
    number.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start of a save file written by XFOIL 6.97.
    const XFOIL: &str = "  \n       XFOIL         Version 6.97\n  \n Calculated polar for: NACA 2412                                       \n  \n 1 1 Reynolds number fixed          Mach number fixed         \n  \n xtrf =   1.000 (top)        0.700 (bottom)  \n Mach =   0.100     Re =     3.000 e 6     Ncrit =   9.000\n  \n   alpha    CL        CD       CDp       CM     Top_Xtr  Bot_Xtr\n  ------ -------- --------- --------- -------- -------- --------\n   0.000  -0.0625   0.00598   0.00093   0.0019   0.5508   0.2556\n   1.000   0.0492   0.00561   0.00083   0.0020   0.5045   0.3850\n";

    #[test]
    fn reads_an_xfoil_save_file() {
        let polar = PolarFile::parse(XFOIL).unwrap();
        assert_eq!(polar.airfoil.as_deref(), Some("NACA 2412"));
        assert_eq!((polar.reynolds, polar.mach, polar.ncrit), (3.0e6, 0.1, 9.0));
        assert_eq!((polar.xtr_top, polar.xtr_bottom, polar.scaling), (1.0, 0.7, Scaling::Fixed));
        assert_eq!(polar.rows.len(), 2);
        let expected = PolarRow {
            alpha: 0.0,
            cl: -0.0625,
            cd: 0.00598,
            cdp: 0.00093,
            cm: 0.0019,
            xtr_top: 0.5508,
            xtr_bottom: 0.2556,
        };
        assert_eq!(polar.rows[0], expected);
    }

    #[test]
    fn reads_the_polar_type() {
        let with_law = |law: &str| PolarFile::parse(&XFOIL.replace("number fixed  ", law)).unwrap().scaling;
        assert_eq!(with_law("number ~ 1/sqrt(CL)  "), Scaling::FixedLift);
        assert_eq!(with_law("number ~ 1/CL  "), Scaling::FixedLiftAndSpeed);
    }

    #[test]
    fn reads_csv_in_any_column_order_with_gaps() {
        let polar = PolarFile::parse("CD, CL, flow, alpha\r\n0.0061, 0.21, ok, 0\r\n0.0068, 0.43, ok,\r\n").unwrap();
        assert_eq!(polar.airfoil, None);
        assert!(polar.reynolds.is_nan() && polar.ncrit.is_nan());
        assert_eq!((polar.rows[0].alpha, polar.rows[0].cl, polar.rows[0].cd), (0.0, 0.21, 0.0061));
        assert!(polar.rows[1].alpha.is_nan() && polar.rows[1].cm.is_nan());
        assert_eq!(polar.rows[1].cl, 0.43);
    }

    #[test]
    fn reports_what_is_wrong() {
        let message = |text: &str| PolarFile::parse(text).unwrap_err().to_string();
        assert!(message("NACA 0012\n1.0 0.0\n0.5 0.06\n").contains("column labels"));
        assert!(message("alpha,cl\n").contains("no rows"));
        assert!(message("alpha,cl\n0,0.1\n1,abc\n").contains("line 3: `abc` is not a number"));
        assert!(message("alpha cl cd\n0 0.1\n").contains("line 2: expected 3 values, found 2"));
    }
}
