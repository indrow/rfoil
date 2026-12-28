//! Regression against the reference polars described in the README
//! (double precision, 160 panels, Ncrit = 9, free transition).

use rfoil_core::{Airfoil, Analysis, OperatingPoint, Settings};

/// `(alpha, CL, CD, CM)` as printed in the reference polar file.
type Row = (f64, f64, f64, f64);

fn sweep(naca: &str, settings: Settings, start: f64, end: f64, step: f64) -> Vec<OperatingPoint> {
    sweep_airfoil(Airfoil::naca(naca).unwrap(), settings, start, end, step)
}

fn sweep_airfoil(foil: Airfoil, settings: Settings, start: f64, end: f64, step: f64) -> Vec<OperatingPoint> {
    let mut analysis = Analysis::new(foil).unwrap();
    analysis.set_settings(Settings { max_iterations: 100, ..settings });
    analysis.sweep_alpha(start, end, step, |_| true)
}

fn assert_matches(points: &[OperatingPoint], reference: &[Row]) {
    for &(alpha, cl, cd, cm) in reference {
        let p = points
            .iter()
            .find(|p| (p.alpha - alpha).abs() < 1e-9)
            .unwrap_or_else(|| panic!("no point at alpha = {alpha}"));
        assert!(p.converged, "alpha = {alpha} did not converge");
        assert!((p.cl - cl).abs() < 6e-4, "alpha = {alpha}: CL {} vs reference {cl}", p.cl);
        assert!((p.cd - cd).abs() < 2e-5 + 2e-3 * cd, "alpha = {alpha}: CD {} vs reference {cd}", p.cd);
        assert!((p.cm - cm).abs() < 6e-4, "alpha = {alpha}: CM {} vs reference {cm}", p.cm);
    }
}

#[test]
fn naca0012_inviscid_lift() {
    let mut analysis = Analysis::new(Airfoil::naca("0012").unwrap()).unwrap();
    let p = analysis.solve_alpha(5.0);
    assert!((p.cl - 0.6033).abs() < 1e-4);
    assert_eq!(p.cd, 0.0);
}

#[test]
fn naca0012_re1e6() {
    let points = sweep("0012", Settings { reynolds: 1e6, ..Settings::default() }, 0.0, 15.0, 1.0);
    assert_matches(
        &points,
        &[
            (0.0, 0.0000, 0.00540, 0.0000),
            (4.0, 0.4278, 0.00728, 0.0060),
            (8.0, 0.9099, 0.01211, -0.0039),
            (12.0, 1.2454, 0.01936, 0.0133),
            (15.0, 1.3807, 0.03169, 0.0310),
        ],
    );
    let p4 = points.iter().find(|p| p.alpha == 4.0).unwrap();
    assert!((p4.xtr_top - 0.2537).abs() < 2e-3 && (p4.xtr_bottom - 0.9685).abs() < 2e-3);
}

#[test]
fn naca0012_re1e5_laminar_bubbles() {
    let points = sweep("0012", Settings { reynolds: 1e5, ..Settings::default() }, 0.0, 6.0, 1.0);
    assert_matches(
        &points,
        &[(2.0, 0.3730, 0.01445, -0.0294), (4.0, 0.5362, 0.01519, -0.0145), (6.0, 0.6861, 0.01958, -0.0008)],
    );
}

#[test]
fn naca23012_re3e6() {
    let points = sweep("23012", Settings { reynolds: 3e6, ..Settings::default() }, 0.0, 12.0, 2.0);
    assert_matches(
        &points,
        &[(0.0, 0.1290, 0.00616, -0.0102), (6.0, 0.7981, 0.00690, -0.0091), (12.0, 1.4342, 0.01298, -0.0082)],
    );
}

#[test]
fn naca2412_compressible() {
    let points = sweep("2412", Settings { reynolds: 6e6, mach: 0.6, ..Settings::default() }, 0.0, 6.0, 2.0);
    assert_matches(
        &points,
        &[(0.0, 0.3131, 0.00573, -0.0656), (4.0, 0.8926, 0.00691, -0.0564), (6.0, 1.1774, 0.00953, -0.0429)],
    );
}

#[test]
fn prescribed_lift_recovers_alpha() {
    let mut analysis = Analysis::new(Airfoil::naca("0012").unwrap()).unwrap();
    analysis.set_settings(Settings { reynolds: 1e6, ..Settings::default() });
    let p = analysis.solve_cl(0.4278);
    assert!(p.converged);
    assert!((p.alpha - 4.0).abs() < 0.01, "alpha = {}", p.alpha);
    assert!((p.cd - 0.00728).abs() < 3e-5);
}

// Flap references: XFOIL 6.97, `FLAP` in the `GDES` menu, then `PANE`.

#[test]
fn naca0012_flap_down_10() {
    let foil = Airfoil::naca("0012").unwrap().with_flap(0.75, 0.0, 10.0).unwrap();
    let points = sweep_airfoil(foil, Settings { reynolds: 1e6, ..Settings::default() }, 0.0, 8.0, 1.0);
    assert_matches(
        &points,
        &[(0.0, 0.6568, 0.00776, -0.1064), (4.0, 1.0231, 0.01345, -0.0898), (8.0, 1.3680, 0.01974, -0.0712)],
    );
}

#[test]
fn naca2412_flap_up_5() {
    let foil = Airfoil::naca("2412").unwrap().with_flap(0.8, 0.01, -5.0).unwrap();
    let points = sweep_airfoil(foil, Settings { reynolds: 3e6, ..Settings::default() }, 0.0, 8.0, 1.0);
    assert_matches(
        &points,
        &[(0.0, -0.0625, 0.00598, 0.0019), (4.0, 0.3796, 0.00486, 0.0033), (8.0, 0.8201, 0.00823, 0.0031)],
    );
}

#[test]
fn naca2412_flap_down_1() {
    // small deflections locate the surface breaks with a different set of equations
    let foil = Airfoil::naca("2412").unwrap().with_flap(0.75, 0.01, 1.0).unwrap();
    let points = sweep_airfoil(foil, Settings { reynolds: 1e6, ..Settings::default() }, 0.0, 6.0, 1.0);
    assert_matches(
        &points,
        &[(0.0, 0.3065, 0.00565, -0.0634), (4.0, 0.7623, 0.00716, -0.0643), (6.0, 0.9558, 0.00960, -0.0589)],
    );
}

#[test]
fn naca23012_flap_hinged_below_the_section() {
    let foil = Airfoil::naca("23012").unwrap().with_flap(0.7, -0.06, 20.0).unwrap();
    let points = sweep_airfoil(foil, Settings { reynolds: 3e6, ..Settings::default() }, 0.0, 8.0, 1.0);
    assert_matches(
        &points,
        &[(0.0, 1.2912, 0.02305, -0.1831), (4.0, 1.6325, 0.02808, -0.1647), (8.0, 1.9222, 0.03584, -0.1395)],
    );
}

#[test]
fn naca4412_flap_hinged_above_the_section() {
    let foil = Airfoil::naca("4412").unwrap().with_flap(0.7, 0.12, 8.0).unwrap();
    let points = sweep_airfoil(foil, Settings { reynolds: 1e6, ..Settings::default() }, 0.0, 6.0, 1.0);
    assert_matches(
        &points,
        &[(2.0, 1.2051, 0.00945, -0.1696), (4.0, 1.3497, 0.01191, -0.1557), (6.0, 1.4636, 0.01683, -0.1386)],
    );
}
