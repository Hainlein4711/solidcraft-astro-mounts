use crate::common::{self, Block, PlanError, Step, block_step, cylinder_step, extruded_profile, polygon};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub tube_diameter: f64,
    pub ring_width: f64,
    pub wall_thickness: f64,
    pub foot_style: String,
    pub bolt_size: String,
    pub split_gap: f64,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    Ok(Request {
        tube_diameter: common::number(params, "tube_diameter", 90.0, (40.0, 180.0))?,
        ring_width: common::number(params, "ring_width", 20.0, (10.0, 45.0))?,
        wall_thickness: common::number(params, "wall_thickness", 6.0, (3.0, 14.0))?,
        foot_style: common::choice(
            params,
            "foot_style",
            "dual-top-bottom",
            &["flat-boss", "dual-top-bottom", "vixen-foot"],
        )?,
        bolt_size: common::choice(params, "bolt_size", "m5", &["m4", "m5", "m6"])?,
        split_gap: common::number(params, "split_gap", 3.0, (1.5, 8.0))?,
    })
}

pub fn steps(r: &Request, ox: f64) -> Vec<Step> {
    let outer_d = r.tube_diameter + 2.0 * r.wall_thickness;
    let outer_r = outer_d * 0.5;
    let foot_h = if r.foot_style == "vixen-foot" { 15.0 } else { 10.0 };
    let zc = foot_h + outer_r - 2.0;

    let mut s = vec![cylinder_step(
        0,
        true,
        "Tube Ring Clamp",
        [ox, 0.0, zc],
        outer_d,
        r.ring_width,
        Some([1.0, 0.0, 0.0]),
        "union",
    )];

    // Bottom foot
    if r.foot_style == "vixen-foot" {
        let foot_poly = [[-22.0, 0.0], [22.0, 0.0], [18.0, foot_h + 4.0], [-18.0, foot_h + 4.0]];
        s.extend(extruded_profile(
            0,
            "YZ",
            ox,
            polygon(&foot_poly),
            r.ring_width,
            0,
            false,
            "",
            "union",
        ));
    } else {
        let foot_w = (outer_d * 0.45).clamp(26.0, 48.0);
        let foot = Block::new(
            [ox, -foot_w * 0.5, 0.0],
            [ox + r.ring_width, foot_w * 0.5, foot_h + 4.0],
        );
        s.push(block_step(0, false, "", &foot, "union"));
    }

    if r.foot_style == "dual-top-bottom" {
        let top_boss = Block::new(
            [ox, -15.0, zc + outer_r - 4.0],
            [ox + r.ring_width, 15.0, zc + outer_r + 8.0],
        );
        s.push(block_step(0, false, "", &top_boss, "union"));
    }

    // Clamping ears on +Y
    let ear_h = 16.0 + r.split_gap;
    let ear_len = 18.0;
    let ear = Block::new(
        [ox, outer_r - 4.0, zc - ear_h * 0.5],
        [ox + r.ring_width, outer_r + ear_len, zc + ear_h * 0.5],
    );
    s.push(block_step(0, false, "", &ear, "union"));

    // Inner OTA bore
    s.push(cylinder_step(
        0,
        false,
        "",
        [ox - common::OVERRUN, 0.0, zc],
        r.tube_diameter,
        r.ring_width + 2.0 * common::OVERRUN,
        Some([1.0, 0.0, 0.0]),
        "cut",
    ));

    // Split gap cut
    let gap = Block::new(
        [ox - common::OVERRUN, r.tube_diameter * 0.5 - 1.0, zc - r.split_gap * 0.5],
        [ox + r.ring_width + common::OVERRUN, outer_r + ear_len + common::OVERRUN, zc + r.split_gap * 0.5],
    );
    s.push(block_step(0, false, "", &gap, "cut"));

    // Clamp bolt bore
    let bolt_d = match r.bolt_size.as_str() {
        "m4" => 4.4,
        "m6" => 6.5,
        _ => 5.5,
    };
    let bx = ox + r.ring_width * 0.5;
    let by = outer_r + ear_len * 0.55;
    s.push(cylinder_step(
        0,
        false,
        "",
        [bx, by, zc - ear_h * 0.5 - common::OVERRUN],
        bolt_d,
        ear_h + 2.0 * common::OVERRUN,
        None,
        "cut",
    ));

    // Foot mounting bore
    s.push(cylinder_step(
        0,
        false,
        "",
        [bx, 0.0, -common::OVERRUN],
        6.5,
        foot_h + 4.0,
        None,
        "cut",
    ));

    if r.foot_style == "dual-top-bottom" {
        s.push(cylinder_step(
            0,
            false,
            "",
            [bx, 0.0, zc + outer_r - 4.0],
            6.5,
            13.0,
            None,
            "cut",
        ));
    }

    s
}

pub fn reply(r: &Request, name: &str) -> Value {
    json!({
        "body": name,
        "tube_diameter_mm": r.tube_diameter,
        "foot_style": r.foot_style,
    })
}
