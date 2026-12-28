//! Plain trailing-edge flaps: the contour behind a hinge rotated about it.
//!
//! Rotation makes the flap overlap the fixed part on one surface and opens a
//! gap on the other (on both surfaces alike if the hinge lies outside the
//! section).  Where the parts overlap, the contour is cut back to the two
//! points that the rotation brings together, leaving a corner.  Where a gap
//! opens, it is bridged by a circular arc about the hinge.

use super::curve::{ContourPoint, Curve};
use crate::error::{Error, Result};

type Point = (f64, f64);

/// Convergence tolerance of the surface breaks, as a fraction of the contour length.
const BREAK_TOLERANCE: f64 = 1.0e-5;
/// Distance of the nodes next to a corner, as a fraction of the original node spacing.
const CORNER_SPACING: f64 = 0.33333;
/// Density of the nodes on a bridging arc relative to the mean of the contour.
const ARC_DENSITY: f64 = 1.5;
/// Segments shorter than this fraction of a neighbour are merged away.
const SPLINTER_RATIO: f64 = 0.2;

/// Points where the contour crosses the hinge station.
pub(super) struct HingeStation {
    pub top: ContourPoint,
    pub bottom: ContourPoint,
}

/// Locates the upper and lower surface at `x_hinge`.
pub(super) fn hinge_station(curve: &Curve, x_hinge: f64) -> Result<HingeStation> {
    let last = curve.len() - 1;
    let x_le = curve.leading_edge().x;
    let x_te = curve.x[0].min(curve.x[last]);
    if !(x_hinge > x_le && x_hinge < x_te) {
        return Err(Error::InvalidParameter(format!(
            "flap hinge x = {x_hinge} must lie between the leading edge ({x_le:.4}) and the trailing edge ({x_te:.4})"
        )));
    }
    let locate = |guess: f64| curve.point_at(curve.x_spline().invert(x_hinge, guess));
    let top = locate(curve.s[0] + (curve.x[0] - x_hinge));
    let bottom = locate(curve.s[last] - (curve.x[last] - x_hinge));

    // the inversion returns its guess when it fails
    let found = |p: ContourPoint| (p.x - x_hinge).abs() < 1.0e-3 * (x_te - x_le);
    if !(found(top) && found(bottom) && top.s < bottom.s) {
        return Err(Error::InvalidParameter(format!("no upper and lower surface found at flap hinge x = {x_hinge}")));
    }
    Ok(HingeStation { top, bottom })
}

/// Coordinates of `curve` with the part behind `hinge` rotated trailing edge
/// down by `deflection` radians.
pub(super) fn deflect(curve: &Curve, hinge: Point, deflection: f64) -> Result<(Vec<f64>, Vec<f64>)> {
    let station = hinge_station(curve, hinge.0)?;
    let rotation = Rotation { hinge, angle: deflection };
    let overlaps = overlapping_surfaces(curve, &station, hinge, deflection);
    let node_spacing = curve.length() / (curve.len() - 1) as f64;

    let top = Surface { curve, side: Side::Top }.join(station.top, overlaps.top, &rotation, node_spacing)?;
    let bottom =
        Surface { curve, side: Side::Bottom }.join(station.bottom, overlaps.bottom, &rotation, node_spacing)?;

    let node = |i: usize| (curve.x[i], curve.y[i]);
    let mut points: Vec<Point> = (0..=top.first_flap).map(|i| rotation.apply(node(i))).collect();
    points.extend(top.from_flap_to_fixed);
    points.extend((top.first_fixed..=bottom.first_fixed).map(node));
    points.extend(bottom.from_flap_to_fixed.into_iter().rev());
    points.extend((bottom.first_flap..curve.len()).map(|i| rotation.apply(node(i))));

    merge_splinters(&mut points);
    Ok(points.into_iter().unzip())
}

/// Rotation about the hinge, positive trailing edge down (clockwise).
struct Rotation {
    hinge: Point,
    angle: f64,
}

impl Rotation {
    fn apply(&self, point: Point) -> Point {
        self.apply_partly(point, self.angle)
    }

    fn apply_partly(&self, (x, y): Point, angle: f64) -> Point {
        let (sin, cos) = angle.sin_cos();
        let (dx, dy) = (x - self.hinge.0, y - self.hinge.1);
        (self.hinge.0 + dx * cos + dy * sin, self.hinge.1 - dx * sin + dy * cos)
    }
}

/// Whether the flap runs into the fixed part on each surface.
struct Overlaps {
    top: bool,
    bottom: bool,
}

fn overlapping_surfaces(curve: &Curve, station: &HingeStation, hinge: Point, deflection: f64) -> Overlaps {
    let down = deflection > 0.0;
    if encloses(curve, hinge) {
        return Overlaps { top: !down, bottom: down };
    }
    // an outside hinge has both surfaces on the same side of it
    let (xs, ys) = (curve.x_spline(), curve.y_spline());
    let (top, bottom) = (station.top, station.bottom);
    let downstream = (xs.derivative(bottom.s) - xs.derivative(top.s), ys.derivative(bottom.s) - ys.derivative(top.s));
    let middle = (0.5 * (top.x + bottom.x), 0.5 * (top.y + bottom.y));
    let above = downstream.0 * (hinge.1 - middle.1) - downstream.1 * (hinge.0 - middle.0) > 0.0;
    Overlaps { top: above == down, bottom: above == down }
}

/// True if `point` is inside the contour (by the angle the contour subtends).
fn encloses(curve: &Curve, point: Point) -> bool {
    let n = curve.len();
    let angle: f64 = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            let (ax, ay) = (curve.x[i] - point.0, curve.y[i] - point.1);
            let (bx, by) = (curve.x[j] - point.0, curve.y[j] - point.1);
            let radii = ((ax * ax + ay * ay) * (bx * bx + by * by)).sqrt();
            // a hinge exactly on a node subtends no angle there
            if radii == 0.0 {
                0.0
            } else {
                (ax * by - ay * bx) / radii
            }
        })
        .sum();
    angle.abs() > 1.0
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Bottom,
}

/// How the flap and the fixed part connect on one surface.
struct Joint {
    /// Index of the kept node nearest the break on the fixed part.
    first_fixed: usize,
    /// Index of the kept node nearest the break on the flap.
    first_flap: usize,
    /// New points between those two nodes, in their final position.
    from_flap_to_fixed: Vec<Point>,
}

/// Arc-length positions between which the surface disappears.
struct Break {
    fixed: f64,
    flap: f64,
}

/// One surface of the contour, seen from the hinge.
struct Surface<'a> {
    curve: &'a Curve,
    side: Side,
}

impl Surface<'_> {
    /// Sign of `ds` when moving along this surface toward the trailing edge.
    fn toward_flap(&self) -> f64 {
        match self.side {
            Side::Top => -1.0,
            Side::Bottom => 1.0,
        }
    }

    fn coordinates(&self, s: f64) -> Point {
        (self.curve.x_at(s), self.curve.y_at(s))
    }

    fn join(&self, at: ContourPoint, overlaps: bool, rotation: &Rotation, node_spacing: f64) -> Result<Joint> {
        let closing_angle = if overlaps { rotation.angle.abs() } else { 0.0 };
        let gap = self.find_break(at.s, rotation.hinge, closing_angle)?;
        let (mut first_fixed, mut first_flap) =
            self.nodes_beside(&gap).ok_or_else(|| misfit(rotation.angle, rotation.hinge))?;
        let corner = self.coordinates(gap.fixed);

        if !overlaps {
            let radius = (corner.0 - rotation.hinge.0).hypot(corner.1 - rotation.hinge.1);
            let count = (ARC_DENSITY * rotation.angle.abs() * radius / node_spacing + 1.0) as usize;
            let step = rotation.angle / count as f64;
            let arc = (0..count).rev().map(|i| rotation.apply_partly(corner, step * (i as f64 + 0.5)));
            return Ok(Joint { first_fixed, first_flap, from_flap_to_fixed: arc.collect() });
        }

        let fixed_neighbour = self.corner_neighbour(gap.fixed, &mut first_fixed, -self.toward_flap());
        let flap_neighbour = self.corner_neighbour(gap.flap, &mut first_flap, self.toward_flap());
        Ok(Joint {
            first_fixed,
            first_flap,
            from_flap_to_fixed: vec![rotation.apply(flap_neighbour), corner, fixed_neighbour],
        })
    }

    /// Finds the ends of the surface removed by closing the flap by `angle`:
    /// they are equidistant from the hinge and subtend `angle` there.  For a
    /// zero angle both are the foot of the normal from the hinge.
    fn find_break(&self, s_hinge: f64, hinge: Point, angle: f64) -> Result<Break> {
        let (xs, ys) = (self.curve.x_spline(), self.curve.y_spline());
        let length = self.curve.length();
        let tolerance = BREAK_TOLERANCE * length;
        let direction = self.toward_flap();
        let half_sine = (0.5 * angle).sin();

        let (x, y) = self.coordinates(s_hinge);
        let reach = half_sine * (x - hinge.0).hypot(y - hinge.1) + tolerance;
        let (mut s1, mut s2) = (s_hinge - reach * direction, s_hinge + reach * direction);

        for _ in 0..50 {
            let ((x1, y1), (x2, y2)) = (self.coordinates(s1), self.coordinates(s2));
            let (dx1, dy1) = (xs.derivative(s1), ys.derivative(s1));
            let (dx2, dy2) = (xs.derivative(s2), ys.derivative(s2));
            let (rx1, ry1, rx2, ry2) = (x1 - hinge.0, y1 - hinge.1, x2 - hinge.0, y2 - hinge.1);
            let (r1, r2) = (rx1.hypot(ry1), rx2.hypot(ry2));
            if r1 <= tolerance || r2 <= tolerance {
                return Ok(Break { fixed: s_hinge, flap: s_hinge }); // hinge on the surface
            }
            let dr1 = (dx1 * rx1 + dy1 * ry1) / r1;
            let dr2 = (dx2 * rx2 + dy2 * ry2) / r2;

            // residuals and their partials with respect to s1 and s2
            let (residual1, a11, a12, residual2, a21, a22);
            if half_sine > 0.01 {
                // the chord between the points subtends the angle, and both radii are equal
                let (cx, cy) = (x2 - x1, y2 - y1);
                let chord = cx.hypot(cy);
                let (dchord1, dchord2) = (-(dx1 * cx + dy1 * cy) / chord, (dx2 * cx + dy2 * cy) / chord);
                let projection = -(rx1 * cx + ry1 * cy);
                residual1 = projection / chord - half_sine * r1;
                a11 = (rx1 * dx1 + ry1 * dy1 - dx1 * cx - dy1 * cy) / chord
                    - projection * dchord1 / (chord * chord)
                    - half_sine * dr1;
                a12 = -(rx1 * dx2 + ry1 * dy2) / chord - projection * dchord2 / (chord * chord);
                residual2 = r1 - r2;
                a21 = dr1;
                a22 = -dr2;
            } else {
                // small angles: arc length for the chord, and the mean radius normal to the surface
                residual1 = (r1 + r2) * half_sine + (s1 - s2) * direction;
                a11 = dr1 * half_sine + direction;
                a12 = dr2 * half_sine - direction;
                let (tx, ty) = (dx1 + dx2, dy1 + dy2);
                let (rx, ry) = (rx1 + rx2, ry1 + ry2);
                residual2 = rx * tx + ry * ty;
                a21 = dx1 * tx + dy1 * ty + rx * xs.second_derivative(s1) + ry * ys.second_derivative(s1);
                a22 = dx2 * tx + dy2 * ty + rx * xs.second_derivative(s2) + ry * ys.second_derivative(s2);
            }

            let determinant = a11 * a22 - a12 * a21;
            let limit = 0.01 * length;
            let step1 = (-(residual1 * a22 - a12 * residual2) / determinant).clamp(-limit, limit);
            let step2 = (-(a11 * residual2 - residual1 * a21) / determinant).clamp(-limit, limit);
            s1 += step1;
            s2 += step2;
            if step1.abs() + step2.abs() < tolerance {
                if angle == 0.0 {
                    // nothing disappears: both are the same point up to the tolerance
                    let foot = 0.5 * (s1 + s2);
                    return Ok(Break { fixed: foot, flap: foot });
                }
                // the equations also hold with the ends exchanged, which would fold the contour
                let (fixed, flap) = if (s2 - s1) * direction > 0.0 { (s1, s2) } else { (s2, s1) };
                return Ok(Break { fixed, flap });
            }
        }
        Err(misfit(angle, hinge))
    }

    /// Indices of the nodes nearest to the break on the fixed part and on the
    /// flap.  `None` if the break swallows the flap or reaches the leading edge.
    fn nodes_beside(&self, gap: &Break) -> Option<(usize, usize)> {
        let s = &self.curve.s;
        let le = self.curve.leading_edge().s;
        let (fixed, flap) = match self.side {
            Side::Top => (s.iter().position(|&v| v > gap.fixed)?, s.iter().rposition(|&v| v < gap.flap)?),
            Side::Bottom => (s.iter().rposition(|&v| v <= gap.fixed)?, s.iter().position(|&v| v >= gap.flap)?),
        };
        ((s[fixed] - le) * self.toward_flap() > 0.0).then_some((fixed, flap))
    }

    /// A point close to a corner at `s_corner`, on the part that lies in
    /// `direction` along the arc length.  `nearest` is that part's first node;
    /// it is dropped if it would crowd the new point.
    fn corner_neighbour(&self, s_corner: f64, nearest: &mut usize, direction: f64) -> Point {
        let s = &self.curve.s;
        let next = if direction > 0.0 { (*nearest + 1).min(s.len() - 1) } else { nearest.saturating_sub(1) };
        let beyond_nearest = CORNER_SPACING * (s[next] - s_corner);
        let offset = if (s[*nearest] - s_corner).abs() < beyond_nearest.abs() {
            *nearest = next;
            beyond_nearest
        } else {
            CORNER_SPACING * (s[*nearest] - s_corner)
        };
        self.coordinates(s_corner + offset)
    }
}

fn misfit(deflection: f64, hinge: Point) -> Error {
    Error::InvalidParameter(format!(
        "a flap deflected by {:.3} degrees about ({}, {}) does not fit the section",
        deflection.to_degrees(),
        hinge.0,
        hinge.1
    ))
}

/// Replaces segments much shorter than a neighbour by their midpoint, so that
/// the junctions leave no tiny panels.  Doubled points (corners) are kept.
fn merge_splinters(points: &mut Vec<Point>) {
    let length = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
    let is_splinter = |w: &[Point]| {
        let segment = length(w[1], w[2]);
        segment != 0.0
            && (segment < SPLINTER_RATIO * length(w[0], w[1]) || segment < SPLINTER_RATIO * length(w[2], w[3]))
    };
    while let Some(i) = points.windows(4).position(is_splinter) {
        let (a, b) = (points[i + 1], points[i + 2]);
        points[i + 1] = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
        points.remove(i + 2);
    }
}

#[cfg(test)]
mod tests {
    use crate::geometry::Airfoil;

    fn trailing_edge(foil: &Airfoil) -> (f64, f64) {
        foil.curve().trailing_edge()
    }

    #[test]
    fn rotates_the_trailing_edge_and_keeps_the_nose() {
        let foil = Airfoil::naca("2412").unwrap();
        let flapped = foil.with_flap(0.75, 0.01, 10.0).unwrap();
        let (sin, cos) = 10.0_f64.to_radians().sin_cos();
        let (x, y) = trailing_edge(&flapped);
        assert!((x - (0.75 + 0.25 * cos - 0.01 * sin)).abs() < 1e-12);
        assert!((y - (0.01 - 0.25 * sin - 0.01 * cos)).abs() < 1e-12);

        let nose = |f: &Airfoil| -> Vec<(f64, f64)> {
            f.x.iter().zip(&f.y).map(|(&x, &y)| (x, y)).filter(|p| p.0 < 0.7).collect()
        };
        assert_eq!(nose(&foil), nose(&flapped));
    }

    #[test]
    fn opposite_deflections_of_a_symmetric_section_mirror() {
        let foil = Airfoil::naca("0012").unwrap();
        let down = foil.with_flap(0.7, 0.0, 15.0).unwrap();
        let up = foil.with_flap(0.7, 0.0, -15.0).unwrap();
        assert_eq!(down.x.len(), up.x.len());
        for (i, j) in (0..down.x.len()).zip((0..up.x.len()).rev()) {
            assert!((down.x[i] - up.x[j]).abs() < 1e-9 && (down.y[i] + up.y[j]).abs() < 1e-9, "node {i}");
        }
    }

    #[test]
    fn overlapping_surface_does_not_fold_back() {
        // the break equations converge to exchanged ends here
        let foil = Airfoil::naca("2412").unwrap();
        let (x, y) = foil.hinge_point(0.9, 0.5).unwrap();
        let flapped = foil.with_flap(x, y, -20.0).unwrap();
        let upper = &flapped.x[..flapped.x.iter().position(|&x| x < 0.5).unwrap()];
        assert!(upper.windows(2).all(|w| w[1] < w[0]), "{upper:?}");
    }

    #[test]
    fn zero_deflection_changes_nothing() {
        let foil = Airfoil::naca("4412").unwrap();
        let same = foil.with_flap(0.75, 0.0, 0.0).unwrap();
        assert_eq!((same.name, same.x, same.y), (foil.name, foil.x, foil.y));
    }

    #[test]
    fn name_tells_settings_apart() {
        let foil = Airfoil::naca("0012").unwrap();
        assert_eq!(foil.with_flap(0.75, 0.0, 10.0).unwrap().name, "NACA 0012 flap 10deg (0.75, 0)");
        assert_eq!(foil.with_flap(0.8, -0.0125, -2.5).unwrap().name, "NACA 0012 flap -2.5deg (0.8, -0.0125)");
    }

    #[test]
    fn hinge_point_interpolates_between_the_surfaces() {
        let foil = Airfoil::naca("0012").unwrap();
        let (_, bottom) = foil.hinge_point(0.7, 0.0).unwrap();
        let (_, middle) = foil.hinge_point(0.7, 0.5).unwrap();
        let (x, top) = foil.hinge_point(0.7, 1.0).unwrap();
        assert_eq!(x, 0.7);
        assert!((top - 0.0366).abs() < 1e-3 && (top + bottom).abs() < 1e-9 && middle.abs() < 1e-9);
    }

    #[test]
    fn rejects_hinges_and_angles_that_make_no_flap() {
        let foil = Airfoil::naca("0012").unwrap();
        for (x, y, deflection) in
            [(1.2, 0.0, 5.0), (-0.1, 0.0, 5.0), (f64::NAN, 0.0, 5.0), (0.7, 0.0, 120.0), (0.7, 0.0, f64::NAN)]
        {
            assert!(foil.with_flap(x, y, deflection).is_err(), "({x}, {y}) at {deflection}");
        }
    }
}
