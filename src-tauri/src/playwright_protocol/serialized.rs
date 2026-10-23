//! Playwright's `SerializedValue` / `SerializedArgument` (Stage 12B).
//!
//! Playwright does not send plain JSON across the channel: it sends a compact
//! representation that can express `undefined`, `NaN`, `-0`, `Date`, `URL`,
//! `BigInt`, regular expressions, typed arrays, errors, and handles.
//!
//! Keres' Automation API speaks plain JSON, so this module is the boundary:
//! plain JSON in, `SerializedValue` out (and back again for the arguments a
//! client passes to `evaluate`).
//!
//! The wire shape is defined by Playwright's `packages/protocol/spec/serialized.yml`
//! (Apache-2.0).

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The special values JSON cannot express.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialValue {
    #[serde(rename = "null")]
    Null,
    #[serde(rename = "undefined")]
    Undefined,
    #[serde(rename = "NaN")]
    NaN,
    #[serde(rename = "Infinity")]
    Infinity,
    #[serde(rename = "-Infinity")]
    NegInfinity,
    #[serde(rename = "-0")]
    NegZero,
}

/// A value in Playwright's serialized form.
///
/// Exactly one field is populated. The field names are Playwright's
/// single-letter wire names, not Keres' naming.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SerializedValue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<SpecialValue>,
    /// String representation of a `Date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
    /// String representation of a `URL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub u: Option<String>,
    /// String representation of a `BigInt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bi: Option<String>,
    /// A serialized error (`{ m, n, s }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<SerializedErrorValue>,
    /// A regular expression (`{ p, f }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<SerializedRegExp>,
    /// An array of values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<Vec<SerializedValue>>,
    /// An object: an ordered list of `{ k, v }` entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub o: Option<Vec<SerializedEntry>>,
    /// An index into the argument's `handles` array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<i64>,
}

/// One key/value pair of a serialized object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedEntry {
    pub k: String,
    pub v: SerializedValue,
}

/// A serialized error value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedErrorValue {
    pub m: String,
    pub n: String,
    pub s: String,
}

/// A serialized regular expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SerializedRegExp {
    pub p: String,
    pub f: String,
}

/// The argument shape Playwright passes to `evaluate` and friends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SerializedArgument {
    #[serde(default)]
    pub value: SerializedValue,
    #[serde(default)]
    pub handles: Vec<Value>,
}

impl SerializedValue {
    /// Converts plain JSON into Playwright's serialized form.
    pub fn from_json(value: &Value) -> Self {
        match value {
            Value::Null => Self {
                v: Some(SpecialValue::Null),
                ..Default::default()
            },
            Value::Bool(boolean) => Self {
                b: Some(*boolean),
                ..Default::default()
            },
            Value::Number(number) => {
                let raw = number.as_f64().unwrap_or(0.0);
                Self {
                    n: Some(raw),
                    ..Default::default()
                }
            }
            Value::String(text) => Self {
                s: Some(text.clone()),
                ..Default::default()
            },
            Value::Array(items) => Self {
                a: Some(items.iter().map(SerializedValue::from_json).collect()),
                ..Default::default()
            },
            Value::Object(map) => Self {
                o: Some(
                    map.iter()
                        .map(|(key, item)| SerializedEntry {
                            k: key.clone(),
                            v: SerializedValue::from_json(item),
                        })
                        .collect(),
                ),
                ..Default::default()
            },
        }
    }

    /// Converts Playwright's serialized form back into plain JSON.
    ///
    /// Values JSON cannot express degrade to `null` — Keres' Automation API
    /// has no representation for them, and inventing one would be a lie.
    pub fn to_json(&self) -> Value {
        if let Some(number) = self.n {
            // Playwright's wire format has no integer type, but keeping whole
            // numbers whole means a Keres round trip does not turn `1` into
            // `1.0` and change the JSON the caller sees.
            if number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_992.0 {
                return json!(number as i64);
            }
            return json!(number);
        }
        if let Some(boolean) = self.b {
            return json!(boolean);
        }
        if let Some(text) = &self.s {
            return json!(text);
        }
        if let Some(special) = self.v {
            return match special {
                SpecialValue::Null => Value::Null,
                SpecialValue::Undefined => Value::Null,
                SpecialValue::NaN => json!(f64::NAN),
                SpecialValue::Infinity => json!(f64::INFINITY),
                SpecialValue::NegInfinity => json!(f64::NEG_INFINITY),
                SpecialValue::NegZero => json!(-0.0),
            };
        }
        if let Some(date) = &self.d {
            return json!(date);
        }
        if let Some(url) = &self.u {
            return json!(url);
        }
        if let Some(bigint) = &self.bi {
            return json!(bigint);
        }
        if let Some(error) = &self.e {
            return json!({ "message": error.m, "name": error.n, "stack": error.s });
        }
        if let Some(regexp) = &self.r {
            return json!({ "pattern": regexp.p, "flags": regexp.f });
        }
        if let Some(items) = &self.a {
            return Value::Array(items.iter().map(SerializedValue::to_json).collect());
        }
        if let Some(entries) = &self.o {
            let mut map = Map::new();
            for entry in entries {
                map.insert(entry.k.clone(), entry.v.to_json());
            }
            return Value::Object(map);
        }
        if let Some(index) = self.h {
            // A handle reference: Keres has no handle table, so the value is
            // unknown rather than wrong.
            return json!({ "handle": index });
        }
        Value::Null
    }
}

impl SerializedArgument {
    /// Reads the argument's plain value.
    pub fn to_json(&self) -> Value {
        self.value.to_json()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_scalars_map_onto_playwrights_single_letter_fields() {
        assert_eq!(
            serde_json::to_value(SerializedValue::from_json(&json!(1.5))).unwrap(),
            json!({ "n": 1.5 })
        );
        assert_eq!(
            serde_json::to_value(SerializedValue::from_json(&json!(true))).unwrap(),
            json!({ "b": true })
        );
        assert_eq!(
            serde_json::to_value(SerializedValue::from_json(&json!("hi"))).unwrap(),
            json!({ "s": "hi" })
        );
        assert_eq!(
            serde_json::to_value(SerializedValue::from_json(&Value::Null)).unwrap(),
            json!({ "v": "null" })
        );
    }

    #[test]
    fn arrays_and_objects_preserve_shape() {
        let value = SerializedValue::from_json(&json!({ "a": [1, "two"], "b": false }));
        let wire = serde_json::to_value(&value).unwrap();
        assert_eq!(wire["o"][0]["k"], "a");
        assert_eq!(wire["o"][0]["v"]["a"][0]["n"], 1.0);
        assert_eq!(wire["o"][0]["v"]["a"][1]["s"], "two");
        assert_eq!(wire["o"][1]["v"]["b"], false);
    }

    #[test]
    fn round_trip_preserves_plain_json() {
        let original = json!({ "n": 1, "s": "x", "b": true, "a": [1, 2], "z": null });
        let serialized = SerializedValue::from_json(&original);
        assert_eq!(serialized.to_json(), original);
    }

    #[test]
    fn undefined_degrades_to_null_rather_than_lying() {
        let serialized = SerializedValue {
            v: Some(SpecialValue::Undefined),
            ..Default::default()
        };
        assert_eq!(serialized.to_json(), Value::Null);
    }

    #[test]
    fn argument_reads_its_plain_value() {
        let argument = SerializedArgument {
            value: SerializedValue::from_json(&json!("hello")),
            handles: vec![],
        };
        assert_eq!(argument.to_json(), json!("hello"));
    }
}
