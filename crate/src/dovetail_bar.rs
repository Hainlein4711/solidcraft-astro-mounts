use crate::common::{self, PlanError, Step, cylinder_step, extruded_profile, polygon, rectangle};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub standard: String,
    pub top_width: f64,
    pub bottom_width: f64,
    pub height: f64,
    pub length: f64,
    pub slot_count: u32,
    pub safety_stop: bool,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    let standard = common::choice(
        params,
        "standard",
        "vixen",
        &["vixen", "losmandy", "finder-shoe", "custom"],
    )?;
    let (def_top, def_bot, def_h) = match standard.as_str() {
        "losmandy" => (75.0, 66.0, 15.0),
        "finder-shoe" => (33.5, 24.0, 11.0),
        "vixen" => (44.0, 36.0, 15.0),
        _ => (
            common::number(params, "top_width", 44.0, (20.0, 100.0))?,
            common::number(params, "bottom_width", 36.0, (16.0, 92.0))?,
            common::number(params, "height", 15.0, (8.0, 30.0))?,
        ),
    };
    if def_bot >= def_top {
        return Err(common::field(
            "bottom_width",
            "must be narrower than top width for dovetail bevel",
        ));
    }
    Ok(Request {
        standard,
        top_width: def_top,
        bottom_width: def_bot,
        height: def_h,
        length: common::number(params, "length", 180.0, (50.0, 350.0))?,
        slot_count: common::integer(params, "slot_count", 2, (0, 4))?,
        safety_stop: common::boolean(params, "safety_stop", true)?,
    })
}

pub fn steps(r: &Request, ox: f64) -> Vec<Step> {
    let ht = r.top_width * 0.5;
    let hb = r.bottom_width * 0.5;
    let profile = [[-ht, r.height], [ht, r.height], [hb, 0.0], [-hb, 0.0]];
    let mut s = Vec::new();
    let mut idx = 0_usize;

    s.extend(extruded_profile(
        idx,
        "YZ",
        ox,
        polygon(&profile),
        r.length,
        0,
        true,
        "Dovetail Bar",
        "union",
    ));
    idx += 1;

    if r.slot_count > 0 {
        let usable = (r.length - 36.0).max(24.0);
        let pitch = usable / f64::from(r.slot_count);
        let slot_len = (pitch * 0.56).clamp(12.0, 28.0);
        for i in 0..r.slot_count {
            let cx = ox + 18.0 + (f64::from(i) + 0.5) * pitch;
            s.extend(extruded_profile(
                idx,
                "XY",
                -common::OVERRUN,
                rectangle([cx - slot_len * 0.5, -3.3], [cx + slot_len * 0.5, 3.3], 3.2),
                r.height + 2.0 * common::OVERRUN,
                0,
                false,
                "",
                "cut",
            ));
            idx += 1;

            s.extend(extruded_profile(
                idx,
                "XY",
                -common::OVERRUN,
                rectangle([cx - slot_len * 0.5, -5.6], [cx + slot_len * 0.5, 5.6], 5.4),
                5.5 + common::OVERRUN,
                0,
                false,
                "",
                "cut",
            ));
            idx += 1;
        }
    }

    if r.safety_stop {
        for x in [ox + 8.0, ox + r.length - 8.0] {
            s.push(cylinder_step(
                0,
                false,
                "",
                [x, 0.0, -common::OVERRUN],
                4.3,
                r.height + 2.0 * common::OVERRUN,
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
        "standard": r.standard,
        "length_mm": r.length,
    })
}
