use crate::common::{self, Block, PlanError, Step, block_step, cylinder_step, extruded_profile, polygon, rectangle};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub motor_preset: String,
    pub bolt_pitch: f64,
    pub pilot_diameter: f64,
    pub arm_length: f64,
    pub bracket_width: f64,
    pub thickness: f64,
    pub gussets: bool,
}

pub fn request(params: &Value) -> Result<Request, PlanError> {
    let motor_preset = common::choice(
        params,
        "motor_preset",
        "eaf-standard",
        &["eaf-standard", "nema17", "custom"],
    )?;
    let (bolt_pitch, pilot_diameter) = match motor_preset.as_str() {
        "nema17" => (31.0, 22.5),
        "eaf-standard" => (34.0, 16.0),
        _ => (
            common::number(params, "bolt_pitch", 34.0, (18.0, 55.0))?,
            common::number(params, "pilot_diameter", 16.0, (8.0, 32.0))?,
        ),
    };
    let r = Request {
        motor_preset,
        bolt_pitch,
        pilot_diameter,
        arm_length: common::number(params, "arm_length", 58.0, (35.0, 120.0))?,
        bracket_width: common::number(params, "bracket_width", 48.0, (34.0, 80.0))?,
        thickness: common::number(params, "thickness", 4.5, (2.5, 10.0))?,
        gussets: common::boolean(params, "gussets", true)?,
    };
    let edge = if r.gussets { gusset_width(&r) - 1.5 } else { (r.bracket_width - r.bolt_pitch) * 0.5 - 3.7 };
    if edge < 0.0 {
        return Err(common::field(
            "bracket_width",
            format!("must be at least {} for this bolt pitch", common::round(r.bracket_width - 2.0 * edge)),
        ));
    }
    Ok(r)
}

/// The gussets stand beside the M4 screw heads of the motor (7 mm, with play), however thick the plate is.
fn gusset_width(r: &Request) -> f64 {
    r.thickness.min((r.bracket_width - r.bolt_pitch) * 0.5 - 3.8)
}

pub fn steps(r: &Request, ox: f64) -> Vec<Step> {
    let hw = r.bracket_width * 0.5;
    let flange_h = (r.bolt_pitch + 20.0).max(46.0);
    let base = Block::new([ox, -hw, 0.0], [ox + r.arm_length, hw, r.thickness]);
    let flange = Block::new([ox, -hw, 0.0], [ox + r.thickness, hw, flange_h]);

    let mut s = vec![
        block_step(0, true, "Focuser Bracket", &base, "union"),
        block_step(0, false, "", &flange, "union"),
    ];
    let mut idx = 0_usize;

    if r.gussets {
        let g_len = (r.arm_length * 0.55).min(flange_h * 0.65);
        let tri = [
            [ox + r.thickness - 0.2, 0.2 - r.thickness],
            [ox + r.thickness + g_len, 0.2 - r.thickness],
            [ox + r.thickness - 0.2, -(r.thickness + g_len)],
        ];
        let width = gusset_width(r);
        // Sketch Y on the XZ plane points down, along -Z.
        for y in [-hw, hw - width] {
            s.extend(extruded_profile(
                idx,
                "XZ",
                y,
                polygon(&tri),
                width,
                0,
                false,
                "",
                "union",
            ));
            idx += 1;
        }
    }

    // Two OTA mounting slots along horizontal base
    let slot_x0 = ox + r.thickness + 10.0;
    let slot_x1 = (ox + r.arm_length - 7.0).max(slot_x0 + 8.0);
    for sy in [-hw * 0.45, hw * 0.45] {
        s.extend(extruded_profile(
            idx,
            "XY",
            -common::OVERRUN,
            rectangle([slot_x0, sy - 2.3], [slot_x1, sy + 2.3], 2.2),
            r.thickness + 2.0 * common::OVERRUN,
            0,
            false,
            "",
            "cut",
        ));
        idx += 1;
    }

    // Vertical flange pilot bore & 4x M4 motor bores
    let zc = r.thickness + (flange_h - r.thickness) * 0.52;
    s.push(cylinder_step(
        0,
        false,
        "",
        [ox - common::OVERRUN, 0.0, zc],
        r.pilot_diameter,
        r.thickness + 2.0 * common::OVERRUN,
        Some([1.0, 0.0, 0.0]),
        "cut",
    ));
    let hp = r.bolt_pitch * 0.5;
    for dy in [-hp, hp] {
        for dz in [-hp, hp] {
            s.push(cylinder_step(
                0,
                false,
                "",
                [ox - common::OVERRUN, dy, zc + dz],
                4.3,
                r.thickness + 2.0 * common::OVERRUN,
                Some([1.0, 0.0, 0.0]),
                "cut",
            ));
        }
    }

    s
}

pub fn reply(r: &Request, name: &str) -> Value {
    json!({
        "body": name,
        "motor_preset": r.motor_preset,
        "bolt_pitch_mm": r.bolt_pitch,
    })
}

#[cfg(test)]
mod function_tests {
    use super::*;
    use crate::probe::{Model, X, Y, Z};

    #[test]
    fn gussets_brace_the_inner_corner() {
        for p in [json!({}), json!({"motor_preset": "nema17", "bracket_width": 60.0, "thickness": 8.0}), json!({"arm_length": 120.0})] {
            let r = request(&p).unwrap();
            let m = Model::new(&steps(&r, 0.0), 0);
            let hw = r.bracket_width / 2.0;
            for y in [-hw + 0.5, hw - 0.5] {
                assert!(m.solid([r.thickness + 3.0, y, r.thickness + 3.0]), "{p}: no gusset at {y}");
            }
            // The bracket still stands flat on its base plate.
            for i in 0..40 {
                let x = r.arm_length * f64::from(i) / 40.0 + 0.1;
                for y in [-hw + 0.5, 0.0, hw - 0.5] {
                    assert!(m.clear([x, y, -60.0], Z, 59.9), "{p}: material below the base at {x}, {y}");
                }
            }
        }
    }

    /// M4 heads (7 mm) of the motor screws fit between the gussets.
    #[test]
    fn motor_screws_clear_the_gussets() {
        for p in [json!({}), json!({"thickness": 10.0}), json!({"motor_preset": "nema17", "bracket_width": 42.0})] {
            let r = request(&p).unwrap();
            let m = Model::new(&steps(&r, 0.0), 0);
            let flange_h = (r.bolt_pitch + 20.0).max(46.0);
            let zc = r.thickness + (flange_h - r.thickness) * 0.52;
            for y in [-r.bolt_pitch / 2.0, r.bolt_pitch / 2.0] {
                for (dy, dz) in [(3.5, 0.0), (-3.5, 0.0), (0.0, 3.5)] {
                    let from = [r.thickness + 0.02, y + dy, zc - r.bolt_pitch / 2.0 + dz];
                    assert!(m.clear(from, X, 100.0), "{p}: head blocked at {from:?}");
                }
            }
            assert!(!m.clear([r.thickness + 2.0, -100.0, r.thickness + 2.0], Y, 200.0), "{p}: gussets are gone");
        }
    }

    #[test]
    fn rejects_a_bolt_pattern_wider_than_the_bracket() {
        assert!(request(&json!({"motor_preset": "custom", "bolt_pitch": 55.0, "bracket_width": 48.0})).is_err());
        assert!(request(&json!({"motor_preset": "custom", "bolt_pitch": 55.0, "bracket_width": 48.0, "gussets": false})).is_err());
    }
}
