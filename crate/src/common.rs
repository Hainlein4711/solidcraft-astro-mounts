use serde_json::{Value, json};

pub const OVERRUN: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

pub fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field {
        field,
        reason: reason.into(),
    }
}

pub fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

pub fn object(params: &Value) -> Result<(), PlanError> {
    if params.is_object() {
        Ok(())
    } else {
        Err(field("params", "must be an object"))
    }
}

pub fn number(
    params: &Value,
    key: &'static str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(n)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn integer(
    params: &Value,
    key: &'static str,
    default: u32,
    range: (u32, u32),
) -> Result<u32, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0)
                .ok_or_else(|| field(key, "must be a whole number"))?;
            if n >= f64::from(range.0) && n <= f64::from(range.1) {
                Ok(n as u32)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn boolean(params: &Value, key: &'static str, default: bool) -> Result<bool, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| field(key, "must be true or false")),
    }
}

pub fn choice(
    params: &Value,
    key: &'static str,
    default: &str,
    allowed: &[&str],
) -> Result<String, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| field(key, "must be a string"))?;
            if allowed.contains(&s) {
                Ok(s.to_string())
            } else {
                Err(field(
                    key,
                    format!("must be one of: {}", allowed.join(", ")),
                ))
            }
        }
    }
}

pub fn max_x(measure: &Value) -> Option<f64> {
    measure
        .get("bodies")?
        .as_array()?
        .iter()
        .filter_map(|b| b.get("bbox")?.get("max")?.get(0)?.as_f64())
        .reduce(f64::max)
}

pub fn origin_x(measure: &Value) -> f64 {
    round(max_x(measure).map(|x| x + 10.0).unwrap_or(0.0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Block {
    pub fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { min, max }
    }

    pub fn centred(cx: f64, cy: f64, sx: f64, sy: f64, z0: f64, z1: f64) -> Self {
        Self::new(
            [cx - sx / 2.0, cy - sy / 2.0, z0],
            [cx + sx / 2.0, cy + sy / 2.0, z1],
        )
    }

    pub fn size(&self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub part: usize,
    pub creates: bool,
}

pub const NO_BODY: usize = usize::MAX;
pub const SKETCH_CREATE: &str = "sketch.create";
const SKETCH_REF: &str = "$sketch";

fn with_body(mut params: Value, creates: bool, name: &str, op: &str) -> Value {
    if creates {
        params["body_name"] = json!(name);
    } else {
        params["operation"] = json!(op);
    }
    params
}

pub fn block_step(part: usize, creates: bool, name: &str, b: &Block, op: &str) -> Step {
    let s = b.size();
    let params = json!({
        "length": round(s[0]),
        "width": round(s[1]),
        "height": round(s[2]),
        "corner": b.min.map(round),
    });
    Step {
        command: "solid.box",
        params: with_body(params, creates, name, op),
        part,
        creates,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn cylinder_step(
    part: usize,
    creates: bool,
    name: &str,
    base: [f64; 3],
    diameter: f64,
    height: f64,
    axis: Option<[f64; 3]>,
    op: &str,
) -> Step {
    let mut params = json!({
        "base": base.map(round),
        "diameter": round(diameter),
        "height": round(height),
    });
    if let Some(ax) = axis {
        params["axis"] = json!(ax.map(round));
    }
    Step {
        command: "solid.cylinder",
        params: with_body(params, creates, name, op),
        part,
        creates,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn cone_step(
    part: usize,
    creates: bool,
    name: &str,
    base: [f64; 3],
    bottom_radius: f64,
    top_radius: f64,
    height: f64,
    axis: Option<[f64; 3]>,
    op: &str,
) -> Step {
    let mut params = json!({
        "base": base.map(round),
        "radius": round(bottom_radius),
        "top_radius": round(top_radius),
        "height": round(height),
    });
    if let Some(ax) = axis {
        params["axis"] = json!(ax.map(round));
    }
    Step {
        command: "solid.cone",
        params: with_body(params, creates, name, op),
        part,
        creates,
    }
}

pub fn sketch_step(command: &'static str, params: Value) -> Step {
    Step {
        command,
        params,
        part: NO_BODY,
        creates: false,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn extruded_profile(
    index: usize,
    plane: &str,
    offset: f64,
    drawing: Step,
    distance: f64,
    part: usize,
    creates: bool,
    name: &str,
    op: &str,
) -> [Step; 4] {
    let mut extrude_params = json!({
        "sketch": sketch_ref(index),
        "distance": round(distance),
    });
    extrude_params = with_body(extrude_params, creates, name, op);
    [
        sketch_step(SKETCH_CREATE, json!({"plane": plane, "offset": round(offset)})),
        drawing,
        sketch_step("sketch.finish", json!({})),
        Step {
            command: "solid.extrude",
            params: extrude_params,
            part,
            creates,
        },
    ]
}

pub fn rectangle(p0: [f64; 2], p1: [f64; 2], radius: f64) -> Step {
    if radius > 0.0 {
        sketch_step(
            "sketch.rectangle.rounded",
            json!({"p0": p0.map(round), "p1": p1.map(round), "radius": round(radius)}),
        )
    } else {
        sketch_step(
            "sketch.rectangle.two_point",
            json!({"p0": p0.map(round), "p1": p1.map(round)}),
        )
    }
}

pub fn polygon(points: &[[f64; 2]]) -> Step {
    let pts: Vec<[f64; 2]> = points.iter().map(|p| p.map(round)).collect();
    sketch_step("sketch.line", json!({"points": pts, "closed": true}))
}

pub fn sketch_ref(index: usize) -> Value {
    json!({ SKETCH_REF: index })
}

pub fn sketch_id(reply: &Value) -> Option<Value> {
    match reply.get("sketch")? {
        id @ (Value::Number(_) | Value::String(_)) => Some(id.clone()),
        _ => None,
    }
}

pub fn resolve_sketch_refs(params: &mut Value, sketches: &[Value]) -> Result<(), PlanError> {
    let wanted = params
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get(SKETCH_REF))
        .map(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));
    match wanted {
        Some(index) => {
            let id = index
                .and_then(|i| sketches.get(i))
                .ok_or_else(|| field("sketch", "refers to a sketch this entry has not made"))?;
            *params = id.clone();
            Ok(())
        }
        None => match params {
            Value::Array(items) => items
                .iter_mut()
                .try_for_each(|v| resolve_sketch_refs(v, sketches)),
            Value::Object(map) => map
                .values_mut()
                .try_for_each(|v| resolve_sketch_refs(v, sketches)),
            _ => Ok(()),
        },
    }
}
