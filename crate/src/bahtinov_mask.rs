use crate::common::{self, Block, PlanError, Step, block_step, cylinder_step, polygon};
use serde_json::{Value, json};

/// Finest slit plus bar a 0.4 mm nozzle prints.
const MIN_PERIOD: f64 = 1.6;
/// Most slits across the aperture, so that a run stays within its host calls.
const MAX_SLITS: f64 = 100.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub outer_diameter: f64,
    pub aperture_diameter: f64,
    pub focal_length: f64,
    pub bahtinov_factor: f64,
    /// Slit plus bar, in mm.
    pub period: f64,
    /// 1, or 3 when the first-order grating would be too fine to print.
    pub order: u32,
    pub slit_angle: f64,
    pub mask_thickness: f64,
    pub rim_height: f64,
    pub grip_tabs: bool,
    pub preview: bool,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    let outer_diameter = common::number(params, "outer_diameter", 96.0, (45.0, 260.0))?;
    let aperture_diameter = common::number(params, "aperture_diameter", 80.0, (35.0, 240.0))?;
    if aperture_diameter >= outer_diameter - 4.0 {
        return Err(common::field(
            "aperture_diameter",
            "must be at least 4 mm smaller than dew shield OD",
        ));
    }
    let focal_length = common::number(params, "focal_length", 480.0, (100.0, 3000.0))?;
    let bahtinov_factor = common::number(params, "bahtinov_factor", 160.0, (120.0, 220.0))?;
    let first_order = focal_length / bahtinov_factor;
    let printable = |period: f64| period >= MIN_PERIOD && aperture_diameter / period <= MAX_SLITS;
    let (order, period) = if printable(first_order) {
        (1, first_order)
    } else {
        (3, 3.0 * first_order)
    };
    if !printable(period) {
        return Err(common::field(
            "focal_length",
            "too short for this aperture and Bahtinov factor: the slits would be too fine to print",
        ));
    }
    if aperture_diameter < 4.0 * period {
        return Err(common::field(
            "focal_length",
            "too long for this aperture: fewer than four slits would fit",
        ));
    }
    Ok(Request {
        outer_diameter,
        aperture_diameter,
        focal_length,
        bahtinov_factor,
        period,
        order,
        slit_angle: common::number(params, "slit_angle", 20.0, (15.0, 30.0))?,
        mask_thickness: common::number(params, "mask_thickness", 2.8, (1.6, 6.0))?,
        rim_height: common::number(params, "rim_height", 10.0, (0.0, 25.0))?,
        grip_tabs: common::boolean(params, "grip_tabs", true)?,
        preview: common::boolean(params, "preview", false)?,
    })
}

pub fn steps(r: &Request, ox: f64) -> Vec<Step> {
    let outer_r = r.outer_diameter * 0.5;
    let ap_r = r.aperture_diameter * 0.5;
    let cx = ox + outer_r;
    let mut s = vec![cylinder_step(
        0,
        true,
        "Bahtinov Mask",
        [cx, 0.0, 0.0],
        r.outer_diameter,
        r.mask_thickness,
        None,
        "union",
    )];

    if r.rim_height > 0.0 {
        s.push(cylinder_step(
            0,
            false,
            "",
            [cx, 0.0, r.mask_thickness - 0.2],
            r.outer_diameter,
            r.rim_height + 0.2,
            None,
            "union",
        ));
        s.push(cylinder_step(
            0,
            false,
            "",
            [cx, 0.0, r.mask_thickness - 0.1],
            (r.outer_diameter - 4.4).max(r.aperture_diameter),
            r.rim_height + common::OVERRUN,
            None,
            "cut",
        ));
    }

    if r.grip_tabs {
        let tab = Block::new(
            [cx + outer_r - 2.0, -9.0, 0.0],
            [cx + outer_r + 7.0, 9.0, r.mask_thickness],
        );
        s.push(block_step(0, false, "", &tab, "union"));
    }

    // All slits go into one sketch per half and one cut each: a run may make 256 host calls.
    let spine = 1.2;
    let radius = ap_r - 0.5;
    let ang = r.slit_angle.to_radians();
    let right = disc_part(radius, &[[1.0, 0.0, -spine]]);
    let upper = disc_part(radius, &[[-1.0, 0.0, -spine], [0.0, 1.0, -spine]]);
    let lower = disc_part(radius, &[[-1.0, 0.0, -spine], [0.0, -1.0, -spine]]);
    let mut slits = Vec::new();
    for (region, angle) in [(right, 0.0), (upper, ang), (lower, -ang)] {
        slits.extend(grating(&region, angle, r.period));
    }
    if r.preview {
        slits = slits.into_iter().step_by(3).collect();
    }
    s.push(common::sketch_step(
        common::SKETCH_CREATE,
        json!({"plane": "XY", "offset": -common::OVERRUN}),
    ));
    for slit in slits {
        let points: Vec<[f64; 2]> = slit.iter().map(|[x, y]| [cx + x, *y]).collect();
        s.push(polygon(&points));
    }
    s.push(common::sketch_step("sketch.finish", json!({})));
    s.push(Step {
        command: "solid.extrude",
        params: json!({
            "sketch": common::sketch_ref(0),
            "distance": common::round(r.mask_thickness + 2.0 * common::OVERRUN),
            "operation": "cut",
        }),
        part: 0,
        creates: false,
    });
    s
}

/// The part of a disc around the origin where every `a * x + b * y + c` is positive.
fn disc_part(radius: f64, edges: &[[f64; 3]]) -> Vec<[f64; 2]> {
    const N: u32 = 180;
    let circle: Vec<[f64; 2]> = (0..N)
        .map(|i| {
            let (s, c) = (f64::from(i) * std::f64::consts::TAU / f64::from(N)).sin_cos();
            [radius * c, radius * s]
        })
        .collect();
    edges.iter().fold(circle, |points, [a, b, c]| clip(&points, &|[x, y]| a * x + b * y + c))
}

/// Sutherland-Hodgman clip of a polygon against the edge where `inside` changes sign.
fn clip(points: &[[f64; 2]], inside: &impl Fn([f64; 2]) -> f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for (i, &b) in points.iter().enumerate() {
        let a = points[(i + points.len() - 1) % points.len()];
        let (da, db) = (inside(a), inside(b));
        if (da < 0.0) != (db < 0.0) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
        if db >= 0.0 {
            out.push(b);
        }
    }
    out
}

/// Slits of half a period, one per period, across a region; `angle` turns them against the X axis.
fn grating(region: &[[f64; 2]], angle: f64, period: f64) -> Vec<Vec<[f64; 2]>> {
    let (s, c) = angle.sin_cos();
    let across = |p: [f64; 2]| p[1] * c - p[0] * s;
    let along = |p: &[f64; 2]| p[0] * c + p[1] * s;
    let reach = region.iter().map(|p| across(*p).abs()).fold(0.0, f64::max);
    let count = (reach / period).ceil() as i32;
    (-count..=count)
        .filter_map(|i| {
            let mid = f64::from(i) * period;
            let slit = clip(region, &|p| across(p) - (mid - period * 0.25));
            let slit = clip(&slit, &|p| mid + period * 0.25 - across(p));
            let ends = slit.iter().map(along);
            let length = ends.clone().fold(f64::MIN, f64::max) - ends.fold(f64::MAX, f64::min);
            // Keep whole slits only; slivers at the rim would not print.
            let height = slit.iter().map(|p| across(*p)).fold(f64::MIN, f64::max)
                - slit.iter().map(|p| across(*p)).fold(f64::MAX, f64::min);
            (length > period.max(3.0) && height > period * 0.45).then(|| simplify(slit))
        })
        .collect()
}

/// Drops points closer than 0.05 mm to the one before, which the sketch would refuse or merge.
fn simplify(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.05;
    let mut out: Vec<[f64; 2]> = Vec::new();
    for p in points {
        if out.last().is_none_or(|q| far(*q, p)) {
            out.push(p);
        }
    }
    while out.len() > 3 && !far(out[0], out[out.len() - 1]) {
        out.pop();
    }
    out
}

pub fn reply(r: &Request, name: &str) -> Value {
    json!({
        "body": name,
        "outer_diameter_mm": r.outer_diameter,
        "aperture_diameter_mm": r.aperture_diameter,
        "slit_angle_deg": r.slit_angle,
        "period_mm": common::round(r.period),
        "diffraction_order": r.order,
    })
}

#[cfg(test)]
mod function_tests {
    use super::*;
    use crate::probe::{Model, X, Y};

    /// Centres of the slits met on a vertical line `dx` right of the middle.
    fn slits(r: &Request, dx: f64) -> Vec<(f64, f64)> {
        let m = Model::new(&steps(r, 0.0), 0);
        let from = [r.outer_diameter / 2.0 + dx, -r.outer_diameter / 2.0, r.mask_thickness / 2.0];
        m.gaps(from, Y, r.outer_diameter)
    }

    /// Bahtinov factor = focal length / period; short lenses use the third-order period.
    #[test]
    fn period_follows_the_focal_length() {
        for (focal, order) in [(200.0, 3.0), (300.0, 1.0), (480.0, 1.0), (700.0, 1.0), (1200.0, 1.0)] {
            let r = request(&json!({"focal_length": focal})).unwrap();
            let s = slits(&r, 5.0);
            let want = focal / 160.0 * order;
            let mid = |g: &(f64, f64)| (g.0 + g.1) / 2.0;
            // The slits at the rim are cut off by it.
            for w in s[1..s.len() - 1].windows(2) {
                assert!((mid(&w[1]) - mid(&w[0]) - want).abs() < 0.05, "f {focal}: {} not {want}", mid(&w[1]) - mid(&w[0]));
            }
            assert_eq!(reply(&r, "m")["period_mm"], json!(common::round(want)), "f {focal}");
        }
    }

    #[test]
    fn grating_fills_the_aperture() {
        for (p, dx) in [(json!({}), 6.0), (json!({"focal_length": 1200.0}), 6.0), (json!({}), -6.0), (json!({"slit_angle": 30.0}), -6.0)] {
            let r = request(&p).unwrap();
            let s = slits(&r, dx);
            let ap = r.aperture_diameter / 2.0;
            let c = r.outer_diameter / 2.0;
            let period = r.focal_length / r.bahtinov_factor;
            assert!(s[0].0 < c - ap + 2.0 * period + 3.0, "{p}: starts at {}", s[0].0);
            assert!(s.last().unwrap().1 > c + ap - 2.0 * period - 3.0, "{p}: ends at {}", s.last().unwrap().1);
            let open: f64 = s.iter().map(|(a, b)| b - a).sum();
            let share = open / (2.0 * (ap * ap - dx * dx).sqrt());
            assert!((0.38..=0.55).contains(&share), "{p}: {share} open");
        }
    }

    /// The left gratings are turned by the slit angle, opposite ways above and below.
    #[test]
    fn left_gratings_are_angled() {
        let r = request(&json!({"slit_angle": 20.0})).unwrap();
        let first = |dx: f64, up: bool| {
            let c = r.outer_diameter / 2.0;
            let s = slits(&r, dx);
            let mids = s.iter().map(|(a, b)| (a + b) / 2.0 - c);
            if up { mids.filter(|y| *y > 12.0).fold(f64::MAX, f64::min) } else { mids.filter(|y| *y < -12.0).fold(f64::MIN, f64::max) }
        };
        for up in [true, false] {
            let shift = first(-10.5, up) - first(-10.0, up);
            let want = 0.5 * 20.0_f64.to_radians().tan();
            assert!((shift.abs() - want).abs() < 0.05 , "slope {shift}");
        }
        let (a, b) = (first(-10.5, true) - first(-10.0, true), first(-10.5, false) - first(-10.0, false));
        assert!(a * b < 0.0, "both halves lean the same way");
    }

    #[test]
    fn spine_and_rim_stay_whole() {
        let r = request(&json!({})).unwrap();
        let m = Model::new(&steps(&r, 0.0), 0);
        let c = r.outer_diameter / 2.0;
        assert_eq!(m.runs([c, -c + 0.01, 1.4], Y, 2.0 * c - 0.02).len(), 1, "spine is cut");
        for i in 0..72 {
            let a = f64::from(i) * 5.0_f64.to_radians();
            let q = r.aperture_diameter / 2.0 + 0.5;
            assert!(m.solid([c + q * a.cos(), q * a.sin(), 1.4]), "rim is cut");
        }
        assert_eq!(m.runs([0.01, 0.0, 1.4], X, c - 0.02).len(), 1, "bar between the left gratings is cut");
    }

    /// The app allows a run 256 host calls.
    #[test]
    fn stays_within_the_host_call_limit() {
        for p in [
            json!({}),
            json!({"focal_length": 300.0, "bahtinov_factor": 180.0}),
            json!({"outer_diameter": 260.0, "aperture_diameter": 240.0, "focal_length": 480.0}),
            json!({"outer_diameter": 260.0, "aperture_diameter": 240.0, "focal_length": 384.0}),
        ] {
            let r = request(&p).unwrap();
            assert!(steps(&r, 0.0).len() <= 245, "{p}: {}", steps(&r, 0.0).len());
        }
        assert!(request(&json!({"outer_diameter": 260.0, "aperture_diameter": 240.0, "focal_length": 100.0})).is_err());
        assert!(request(&json!({"focal_length": 100.0, "bahtinov_factor": 220.0})).is_err());
        assert!(request(&json!({"focal_length": 3000.0, "aperture_diameter": 35.0})).is_err());
    }
}
