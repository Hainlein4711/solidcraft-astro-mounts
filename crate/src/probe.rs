//! Test-only solid model: answers "is there material at this point?" for a list of planned steps,
//! so unit tests can check what a part does instead of how many steps it has.

use serde_json::Value;

use crate::common::Step;

type P3 = [f64; 3];

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn vec3(v: &Value) -> P3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `p + d * t`.
pub fn along(p: P3, d: P3, t: f64) -> P3 {
    [p[0] + d[0] * t, p[1] + d[1] * t, p[2] + d[2] * t]
}

fn axis(v: Option<&Value>) -> P3 {
    match v {
        Some(Value::String(s)) if s == "X" => [1.0, 0.0, 0.0],
        Some(Value::String(s)) if s == "Y" => [0.0, 1.0, 0.0],
        Some(a @ Value::Array(_)) => {
            let a = vec3(a);
            let n = dot(a, a).sqrt();
            [a[0] / n, a[1] / n, a[2] / n]
        }
        _ => [0.0, 0.0, 1.0],
    }
}

enum Loop {
    Polygon(Vec<[f64; 2]>),
    Rounded([f64; 2], [f64; 2], f64),
}

impl Loop {
    fn contains(&self, x: f64, y: f64) -> bool {
        match self {
            Loop::Polygon(pts) => {
                let mut inside = false;
                let mut j = pts.len() - 1;
                for i in 0..pts.len() {
                    let ([xi, yi], [xj, yj]) = (pts[i], pts[j]);
                    if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                inside
            }
            Loop::Rounded(p0, p1, r) => {
                let dx = (p0[0] + r - x).max(x - p1[0] + r).max(0.0);
                let dy = (p0[1] + r - y).max(y - p1[1] + r).max(0.0);
                let within = x > p0[0] && x < p1[0] && y > p0[1] && y < p1[1];
                within && (dx == 0.0 || dy == 0.0 || dx.hypot(dy) < *r)
            }
        }
    }
}

struct Sketch {
    origin: P3,
    x: P3,
    y: P3,
    normal: P3,
    loops: Vec<Loop>,
}

enum Shape {
    Block(P3, P3),
    Cone { base: P3, axis: P3, r0: f64, r1: f64, height: f64 },
    Prism(usize, f64),
}

pub struct Model {
    shapes: Vec<(Shape, bool)>,
    sketches: Vec<Sketch>,
}

impl Model {
    /// The body `part` as the steps build it.
    pub fn new(steps: &[Step], part: usize) -> Self {
        let mut m = Model { shapes: Vec::new(), sketches: Vec::new() };
        for s in steps {
            let p = &s.params;
            let shape = match s.command {
                "sketch.create" => {
                    let (origin, x, y, normal) = match p["plane"].as_str() {
                        Some("XY") => ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                        Some("XZ") => ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
                        Some("YZ") => ([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
                        _ => {
                            let (x, y) = (vec3(&p["plane"]["x_dir"]), vec3(&p["plane"]["y_dir"]));
                            let n = [
                                x[1] * y[2] - x[2] * y[1],
                                x[2] * y[0] - x[0] * y[2],
                                x[0] * y[1] - x[1] * y[0],
                            ];
                            (vec3(&p["plane"]["origin"]), x, y, n)
                        }
                    };
                    let offset = p.get("offset").map_or(0.0, num);
                    m.sketches.push(Sketch { origin: along(origin, normal, offset), x, y, normal, loops: Vec::new() });
                    continue;
                }
                "sketch.line" => {
                    let pts = p["points"].as_array().unwrap().iter().map(|q| [num(&q[0]), num(&q[1])]).collect();
                    m.sketches.last_mut().unwrap().loops.push(Loop::Polygon(pts));
                    continue;
                }
                "sketch.rectangle.rounded" | "sketch.rectangle.two_point" => {
                    let c = |k: &str| [num(&p[k][0]), num(&p[k][1])];
                    let r = p.get("radius").map_or(0.0, num);
                    m.sketches.last_mut().unwrap().loops.push(Loop::Rounded(c("p0"), c("p1"), r));
                    continue;
                }
                "sketch.finish" => continue,
                "solid.box" => {
                    let c = vec3(&p["corner"]);
                    let size = [num(&p["length"]), num(&p["width"]), num(&p["height"])];
                    Shape::Block(c, [c[0] + size[0], c[1] + size[1], c[2] + size[2]])
                }
                "solid.cylinder" => {
                    let r = num(&p["diameter"]) / 2.0;
                    Shape::Cone { base: vec3(&p["base"]), axis: axis(p.get("axis")), r0: r, r1: r, height: num(&p["height"]) }
                }
                "solid.cone" => {
                    let r0 = p.get("bottom_radius").or(p.get("radius")).map_or(f64::NAN, num);
                    Shape::Cone { base: vec3(&p["base"]), axis: axis(p.get("axis")), r0, r1: num(&p["top_radius"]), height: num(&p["height"]) }
                }
                "solid.extrude" => Shape::Prism(m.sketches.len() - 1, num(&p["distance"])),
                other => panic!("the test model does not know {other}"),
            };
            if s.part == part {
                let cut = p.get("operation").and_then(Value::as_str) == Some("cut");
                m.shapes.push((shape, cut));
            }
        }
        m
    }

    pub fn solid(&self, p: P3) -> bool {
        self.shapes.iter().fold(false, |state, (shape, cut)| {
            let inside = match shape {
                Shape::Block(a, b) => (0..3).all(|i| p[i] > a[i] && p[i] < b[i]),
                Shape::Cone { base, axis, r0, r1, height } => {
                    let d = sub(p, *base);
                    let t = dot(d, *axis);
                    let radial = sub(d, along([0.0; 3], *axis, t));
                    t > 0.0 && t < *height && dot(radial, radial).sqrt() < r0 + (r1 - r0) * t / height
                }
                Shape::Prism(i, distance) => {
                    let s = &self.sketches[*i];
                    let d = sub(p, s.origin);
                    let t = dot(d, s.normal) * distance.signum();
                    let (x, y) = (dot(d, s.x), dot(d, s.y));
                    t > 0.0 && t < distance.abs() && s.loops.iter().filter(|l| l.contains(x, y)).count() % 2 == 1
                }
            };
            if *cut { state && !inside } else { state || inside }
        })
    }

    /// Solid stretches `(start, end)` met on the way from `p` along the unit vector `d`.
    pub fn runs(&self, p: P3, d: P3, length: f64) -> Vec<(f64, f64)> {
        const STEP: f64 = 0.02;
        let mut out = Vec::new();
        let mut start = None;
        let n = (length / STEP) as usize;
        for i in 0..=n {
            let t = i as f64 * STEP + 0.003;
            match (self.solid(along(p, d, t)), start) {
                (true, None) => start = Some(t),
                (false, Some(s)) => {
                    out.push((s, t));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            out.push((s, length));
        }
        out
    }

    /// Empty stretches between the solid ones of `runs`.
    pub fn gaps(&self, p: P3, d: P3, length: f64) -> Vec<(f64, f64)> {
        self.runs(p, d, length).windows(2).map(|w| (w[0].1, w[1].0)).collect()
    }

    pub fn clear(&self, p: P3, d: P3, length: f64) -> bool {
        self.runs(p, d, length).is_empty()
    }

    /// No material anywhere in the box spanned by `half` along the three directions around `c`.
    pub fn clear_box(&self, c: P3, dirs: [P3; 3], half: P3) -> bool {
        const N: i32 = 12;
        let f = |i: i32| f64::from(i) / f64::from(N);
        (-N..=N).all(|i| {
            (-N..=N).all(|j| {
                (-N..=N).all(|k| {
                    let p = along(c, dirs[0], f(i) * half[0]);
                    let p = along(p, dirs[1], f(j) * half[1]);
                    !self.solid(along(p, dirs[2], f(k) * half[2]))
                })
            })
        })
    }
}

pub const X: P3 = [1.0, 0.0, 0.0];
pub const Y: P3 = [0.0, 1.0, 0.0];
pub const Z: P3 = [0.0, 0.0, 1.0];
