use crate::common::{self, Block, NO_BODY, PlanError, Step, block_step, cylinder_step, extruded_profile, polygon};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub outer_diameter: f64,
    pub aperture_diameter: f64,
    pub focal_length: f64,
    pub bahtinov_factor: f64,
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
    Ok(Request {
        outer_diameter,
        aperture_diameter,
        focal_length: common::number(params, "focal_length", 480.0, (100.0, 3000.0))?,
        bahtinov_factor: common::number(params, "bahtinov_factor", 160.0, (120.0, 220.0))?,
        slit_angle: common::number(params, "slit_angle", 20.0, (15.0, 30.0))?,
        mask_thickness: common::number(params, "mask_thickness", 2.8, (1.6, 6.0))?,
        rim_height: common::number(params, "rim_height", 10.0, (0.0, 25.0))?,
        grip_tabs: common::boolean(params, "grip_tabs", true)?,
        preview: common::boolean(params, "preview", false)?,
    })
}

fn rotated_slot_poly(cx: f64, cy: f64, len: f64, width: f64, angle_rad: f64) -> [[f64; 2]; 4] {
    let hl = len * 0.5;
    let hw = width * 0.5;
    let (s, c) = angle_rad.sin_cos();
    let rot = |lx: f64, ly: f64| [cx + lx * c - ly * s, cy + lx * s + ly * c];
    [
        rot(-hl, -hw),
        rot(hl, -hw),
        rot(hl, hw),
        rot(-hl, hw),
    ]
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

    let spine = 2.4;
    let raw_period = r.focal_length / r.bahtinov_factor;
    let period = raw_period.clamp(4.5, (ap_r * 0.36).max(5.0));
    let slit_w = (period * 0.52).clamp(2.0, 5.5);
    let cut_z0 = -common::OVERRUN;
    let cut_z1 = r.mask_thickness + common::OVERRUN;

    // Right half: horizontal slits
    let right_x0 = cx + spine;
    let right_max = if r.preview { 1_i32 } else { 2_i32 };
    for i in -right_max..=right_max {
        let yc = f64::from(i) * period;
        let max_dx = (ap_r * ap_r - yc * yc).max(0.0).sqrt();
        let x1 = cx + max_dx - 1.5;
        if x1 - right_x0 >= 6.0 {
            let slot = Block::new(
                [right_x0, yc - slit_w * 0.5, cut_z0],
                [x1, yc + slit_w * 0.5, cut_z1],
            );
            s.push(block_step(0, false, "", &slot, "cut"));
        }
    }

    // Left upper & lower angled slits via extruded 4-point polygons
    let mut sketch_idx = 0_usize;
    let ang = r.slit_angle.to_radians();
    let ang_count = if r.preview { 2_usize } else { 3_usize };
    let left_x = cx - ap_r * 0.52;
    let base_len = (ap_r * 0.72).max(10.0);

    for side in [1.0_f64, -1.0_f64] {
        let rot = side * ang;
        for j in 0..ang_count {
            let yc = side * (spine + slit_w * 0.7 + (j as f64) * period * 1.15);
            if yc.abs() + slit_w * 0.7 >= ap_r * 0.88 {
                continue;
            }
            let len = base_len * (1.0 - 0.16 * (j as f64)).max(0.45);
            let pts = rotated_slot_poly(left_x, yc, len, slit_w, rot);
            s.extend(extruded_profile(
                sketch_idx,
                "XY",
                cut_z0,
                polygon(&pts),
                cut_z1 - cut_z0,
                0,
                false,
                "",
                "cut",
            ));
            sketch_idx += 1;
        }
    }

    let _ = NO_BODY;
    s
}

pub fn reply(r: &Request, name: &str) -> Value {
    json!({
        "body": name,
        "outer_diameter_mm": r.outer_diameter,
        "aperture_diameter_mm": r.aperture_diameter,
        "slit_angle_deg": r.slit_angle,
    })
}
