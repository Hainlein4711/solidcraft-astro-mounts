#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod bahtinov_mask;
#[allow(dead_code)]
mod common;
mod host;
#[cfg(test)]
mod probe;
mod dovetail_bar;
mod finder_shoe_cradle;
mod focuser_bracket;
mod tube_ring_clamp;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, PlanError, Step};
    use crate::host::commands;
    use crate::{
        bahtinov_mask, dovetail_bar, finder_shoe_cradle, focuser_bracket, tube_ring_clamp,
    };

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            commands::start();
            run_entry(&entry, &params).map_err(|e| commands::name_field(&entry, e))
        }
    }

    fn run_entry(entry: &str, params: &str) -> Result<String, PluginError> {
        let params: Value =
            serde_json::from_str(params).map_err(|e| invalid("params", e.to_string()))?;
        common::object(&params).map_err(from_plan)?;
        let preview = params
            .get("preview")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let result = match entry {
            "bahtinov-mask" => run_bahtinov(&params),
            "dovetail-bar" => run_dovetail(&params),
            "tube-ring-clamp" => run_tube_ring(&params),
            "finder-shoe-cradle" => run_finder_cradle(&params),
            "focuser-bracket" => run_focuser_bracket(&params),
            other => Err(invalid("entry", format!("unknown entry: {other}"))),
        };
        if result.is_ok() && !preview {
            let _ = commands::run("view.fit", "{}");
        }
        result
    }

    fn run_steps(steps: &[Step], mut names: Vec<String>) -> Result<Vec<String>, PluginError> {
        let mut sketches: Vec<Value> = Vec::new();
        for step in steps {
            let mut call = step.params.clone();
            common::resolve_sketch_refs(&mut call, &sketches).map_err(from_plan)?;
            if !step.creates
                && let Some(target) = names.get(step.part)
            {
                call["targets"] = json!([target]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&parse(&reply)?)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            if step.creates
                && let Some(slot) = names.get_mut(step.part)
            {
                *slot = created(&reply, slot);
            }
        }
        Ok(names)
    }

    fn origin() -> Result<f64, PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        Ok(common::origin_x(&measure))
    }

    fn first(names: &[String]) -> &str {
        names.first().map(String::as_str).unwrap_or_default()
    }

    fn run_bahtinov(params: &Value) -> Result<String, PluginError> {
        let r = bahtinov_mask::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&bahtinov_mask::steps(&r, x), vec!["Bahtinov Mask".into()])?;
        Ok(bahtinov_mask::reply(&r, first(&names)).to_string())
    }

    fn run_dovetail(params: &Value) -> Result<String, PluginError> {
        let r = dovetail_bar::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&dovetail_bar::steps(&r, x), vec!["Dovetail Bar".into()])?;
        Ok(dovetail_bar::reply(&r, first(&names)).to_string())
    }

    fn run_tube_ring(params: &Value) -> Result<String, PluginError> {
        let r = tube_ring_clamp::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(
            &tube_ring_clamp::steps(&r, x),
            vec!["Tube Ring Clamp".into()],
        )?;
        Ok(tube_ring_clamp::reply(&r, first(&names)).to_string())
    }

    fn run_finder_cradle(params: &Value) -> Result<String, PluginError> {
        let r = finder_shoe_cradle::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(
            &finder_shoe_cradle::steps(&r, x),
            vec!["Finder Cradle".into()],
        )?;
        Ok(finder_shoe_cradle::reply(&r, first(&names)).to_string())
    }

    fn run_focuser_bracket(params: &Value) -> Result<String, PluginError> {
        let r = focuser_bracket::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(
            &focuser_bracket::steps(&r, x),
            vec!["Focuser Bracket".into()],
        )?;
        Ok(focuser_bracket::reply(&r, first(&names)).to_string())
    }

    fn created(reply: &str, fallback: &str) -> String {
        serde_json::from_str::<Value>(reply)
            .ok()
            .and_then(|v| v.get("created_bodies")?.get(0)?.as_str().map(str::to_owned))
            .unwrap_or_else(|| fallback.to_string())
    }

    fn parse(raw: &str) -> Result<Value, PluginError> {
        serde_json::from_str(raw).map_err(|e| invalid("reply", e.to_string()))
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    fn from_plan(e: PlanError) -> PluginError {
        match e {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_entries_plan_with_defaults() {
        let p = json!({});
        assert!(!bahtinov_mask::steps(&bahtinov_mask::request(&p).unwrap(), 0.0).is_empty());
        assert!(!dovetail_bar::steps(&dovetail_bar::request(&p).unwrap(), 0.0).is_empty());
        assert!(!tube_ring_clamp::steps(&tube_ring_clamp::request(&p).unwrap(), 0.0).is_empty());
        assert!(!finder_shoe_cradle::steps(&finder_shoe_cradle::request(&p).unwrap(), 0.0).is_empty());
        assert!(!focuser_bracket::steps(&focuser_bracket::request(&p).unwrap(), 0.0).is_empty());
    }

    #[test]
    fn bahtinov_rejects_oversized_aperture() {
        let p = json!({"outer_diameter": 80.0, "aperture_diameter": 79.0});
        assert!(bahtinov_mask::request(&p).is_err());
    }
}
