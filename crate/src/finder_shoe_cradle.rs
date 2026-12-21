use crate::common::{self, Block, PlanError, Step, block_step, cylinder_step, extruded_profile, polygon};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub device: String,
    pub inner_length: f64,
    pub inner_width: f64,
    pub mount_base: String,
    pub wall_thickness: f64,
    pub cradle_height: f64,
    pub cable_cutout: bool,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    let device = common::choice(
        params,
        "device",
        "controller-mini",
        &["controller-plus", "controller-mini", "guide-saddle", "custom"],
    )?;
    let (inner_length, inner_width) = match device.as_str() {
        "controller-plus" => (92.5, 67.5),
        "controller-mini" => (82.5, 54.5),
        "guide-saddle" => (64.0, 42.0),
        _ => (
            common::number(params, "inner_length", 82.5, (35.0, 140.0))?,
            common::number(params, "inner_width", 54.5, (24.0, 100.0))?,
        ),
    };
    Ok(Request {
        device,
        inner_length,
        inner_width,
        mount_base: common::choice(params, "mount_base", "finder-foot", &["finder-foot", "flat-m6"])?,
        wall_thickness: common::number(params, "wall_thickness", 3.5, (2.0, 8.0))?,
        cradle_height: common::number(params, "cradle_height", 24.0, (12.0, 50.0))?,
        cable_cutout: common::boolean(params, "cable_cutout", true)?,
    })
}

pub fn steps(r: &Request, ox: f64) -> Vec<Step> {
    let out_l = r.inner_length + 2.0 * r.wall_thickness;
    let out_w = r.inner_width + 2.0 * r.wall_thickness;
    let base_h = if r.mount_base == "finder-foot" { 10.0 } else { 5.0 };
    let cx = ox + out_l * 0.5;
    let floor_h = 4.0;
    let mut s = Vec::new();

    if r.mount_base == "finder-foot" {
        let foot_len = out_l.min(44.0);
        let foot_poly = [[-16.75, 0.0], [16.75, 0.0], [12.0, base_h + 1.0], [-12.0, base_h + 1.0]];
        s.extend(extruded_profile(
            0,
            "YZ",
            cx - foot_len * 0.5,
            polygon(&foot_poly),
            foot_len,
            0,
            true,
            "Finder Cradle",
            "union",
        ));
        let tray = Block::centred(cx, 0.0, out_l, out_w, base_h, base_h + floor_h + r.cradle_height);
        s.push(block_step(0, false, "", &tray, "union"));
    } else {
        let tray = Block::centred(cx, 0.0, out_l, out_w, 0.0, base_h + r.cradle_height);
        s.push(block_step(0, true, "Finder Cradle", &tray, "union"));
    }

    let z_floor = base_h + floor_h;
    let cavity = Block::centred(
        cx,
        0.0,
        r.inner_length,
        r.inner_width,
        z_floor,
        z_floor + r.cradle_height + common::OVERRUN,
    );
    s.push(block_step(0, false, "", &cavity, "cut"));

    // Open top front/back access notch for easy insertion
    let end_open = Block::centred(
        cx,
        0.0,
        out_l + 2.0 * common::OVERRUN,
        r.inner_width * 0.65,
        z_floor + 5.0,
        z_floor + r.cradle_height + common::OVERRUN,
    );
    s.push(block_step(0, false, "", &end_open, "cut"));

    if r.cable_cutout {
        let side_slot = Block::centred(
            cx,
            0.0,
            r.inner_length * 0.55,
            out_w + 2.0 * common::OVERRUN,
            z_floor + 4.0,
            z_floor + r.cradle_height - 4.0,
        );
        s.push(block_step(0, false, "", &side_slot, "cut"));
    }

    if r.mount_base == "flat-m6" {
        for dx in [-15.0, 15.0] {
            s.push(cylinder_step(
                0,
                false,
                "",
                [cx + dx, 0.0, -common::OVERRUN],
                6.4,
                z_floor + 2.0 * common::OVERRUN,
                None,
                "cut",
            ));
        }
    }

    s
}

pub fn reply(r: &Request, name: &str) -> Value {
    json!({
        "body": name,
        "device": r.device,
        "inner_length_mm": r.inner_length,
        "inner_width_mm": r.inner_width,
    })
}
