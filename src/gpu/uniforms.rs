//! Shared schema and packing for shader surface and post-effect manifests.
use crate::{Color, Theme};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Debug, Deserialize)]
pub struct Uniform {
    #[serde(rename = "type")]
    pub kind: String,
    pub slot: usize,
    #[serde(default)]
    pub component: usize,
    pub default: Value,
    pub min: Option<f32>,
    pub max: Option<f32>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct Uniforms(pub BTreeMap<String, Uniform>);
impl Uniforms {
    pub fn pack<const N: usize>(&self, theme: Theme, params: &Value) -> Result<[[f32; 4]; N]> {
        let mut out = [[0.; 4]; N];
        let mut used = [[false; 4]; N];
        ensure!(
            params.is_null() || params.is_object(),
            "expected a JSON object for uniforms"
        );
        if let Some(values) = params.as_object() {
            for k in values.keys() {
                ensure!(self.0.contains_key(k), "unknown uniform {k}");
            }
        }
        for (name, u) in &self.0 {
            let (s, i) = (u.slot, u.component);
            ensure!(
                s < N && i < 4,
                "uniform {name} is outside the parameter block"
            );
            let v = params.get(name).unwrap_or(&u.default);
            match u.kind.as_str() {
                "number" => {
                    ensure!(!used[s][i], "overlap at {name}");
                    let (lo, hi) = (u.min.unwrap_or(f32::MIN), u.max.unwrap_or(f32::MAX));
                    let x = v
                        .as_f64()
                        .with_context(|| format!("{name} must be a number"))?
                        as f32;
                    ensure!(
                        lo <= hi && x.is_finite(),
                        "invalid range or value for {name}"
                    );
                    out[s][i] = x.clamp(lo, hi);
                    used[s][i] = true;
                }
                "color" => {
                    ensure!(
                        i == 0 && !used[s].contains(&true),
                        "invalid color slot {name}"
                    );
                    let c: Color = theme
                        .color(v.as_str().unwrap_or(""))
                        .with_context(|| format!("invalid color for {name}"))?;
                    out[s] = c.0;
                    used[s] = [true; 4];
                }
                _ => anyhow::bail!("unknown uniform type {}", u.kind),
            }
        }
        Ok(out)
    }
}
pub fn params(s: &str) -> Result<Value> {
    if s.trim().is_empty() {
        Ok(Value::Null)
    } else {
        Ok(serde_json::from_str(s)?)
    }
}
#[test]
fn rejects_overlap_and_bad_slots() {
    let u:Uniforms=serde_json::from_str(r#"{"x":{"type":"number","default":0,"slot":1},"y":{"type":"color","default":"fg","slot":1}}"#).unwrap();
    assert!(u.pack::<2>(Theme::dark(), &Value::Null).is_err());
    assert!(u.pack::<1>(Theme::dark(), &Value::Null).is_err());
}
