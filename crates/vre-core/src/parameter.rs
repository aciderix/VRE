//! Named numeric controls of a VCL document.
//!
//! A control is either a bare number, as in the first examples, or an
//! object that also states its unit, valid range and purpose. Agents read
//! the declaration to choose sensible values; VRE rejects values outside the
//! declared range instead of silently clamping them.
use crate::{Error, Result};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::json;
use std::borrow::Cow;
use std::fmt;

/// What a control measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Unit {
    /// Length in metres.
    #[serde(rename = "m")]
    Metre,
    /// Angle in degrees.
    #[serde(rename = "deg")]
    Degree,
    /// Dimensionless factor, such as a height multiplier.
    #[serde(rename = "ratio")]
    Ratio,
    /// A whole number of elements, such as the stones of an arch.
    #[serde(rename = "count")]
    Count,
}

impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Metre => "m",
            Self::Degree => "deg",
            Self::Ratio => "ratio",
            Self::Count => "count",
        }
    }
}

/// A numeric control and its optional declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub value: f32,
    pub unit: Option<Unit>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub description: Option<String>,
}

/// Longest accepted description, in bytes.
pub const MAX_DESCRIPTION: usize = 512;

impl Parameter {
    /// An undeclared control, serialized as a bare number.
    pub fn bare(value: f32) -> Self {
        Self {
            value,
            unit: None,
            min: None,
            max: None,
            description: None,
        }
    }

    fn declared(&self) -> bool {
        self.unit.is_some()
            || self.min.is_some()
            || self.max.is_some()
            || self.description.is_some()
    }

    /// The declared range as text, for messages: `[0.01, 0.04] m`.
    pub fn range_text(&self) -> String {
        let bound = |b: Option<f32>, open: &str| b.map_or(open.to_owned(), |v| v.to_string());
        let unit = self
            .unit
            .map_or(String::new(), |u| format!(" {}", u.symbol()));
        format!(
            "[{}, {}]{unit}",
            bound(self.min, "-inf"),
            bound(self.max, "+inf")
        )
    }

    /// Check the declaration itself: finite bounds in order and a short description.
    pub fn validate_declaration(&self, key: &str) -> Result<()> {
        if !self.value.is_finite() {
            return Err(Error::range(format!("non-finite value for {key}")).with_target(key));
        }
        if self.min.is_some_and(|v| !v.is_finite()) || self.max.is_some_and(|v| !v.is_finite()) {
            return Err(Error::range(format!("non-finite bound for {key}")).with_target(key));
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(
                Error::range(format!("{key}: min {min} exceeds max {max}")).with_target(key)
            );
        }
        if self.unit == Some(Unit::Count)
            && [Some(self.value), self.min, self.max]
                .into_iter()
                .flatten()
                .any(|v| v.fract() != 0.0)
        {
            return Err(Error::range(format!(
                "{key} counts elements: its value and bounds must be whole numbers"
            ))
            .with_target(key));
        }
        if let Some(text) = &self.description
            && (text.trim().is_empty() || text.len() > MAX_DESCRIPTION)
        {
            return Err(Error::document(format!(
                "{key}: description must be 1..{MAX_DESCRIPTION} bytes of nonblank text"
            ))
            .with_target(key));
        }
        Ok(())
    }

    /// Check that `value` respects the declared range.
    pub fn check(&self, key: &str, value: f32) -> Result<()> {
        if !value.is_finite() {
            return Err(Error::range(format!("non-finite value for {key}")).with_target(key));
        }
        if self.unit == Some(Unit::Count) && value.fract() != 0.0 {
            return Err(Error::range(format!(
                "{key} counts elements and must be a whole number, not {value}"
            ))
            .with_target(key)
            .with_details(json!({"value": value, "unit": "count"})));
        }
        let below = self.min.is_some_and(|min| value < min);
        let above = self.max.is_some_and(|max| value > max);
        if below || above {
            return Err(Error::range(format!(
                "{key} = {value} is outside its declared range {}",
                self.range_text()
            ))
            .with_target(key)
            .with_hint("choose a value inside the range, or widen it with a describe change")
            .with_details(json!({"value": value, "min": self.min, "max": self.max,
                "unit": self.unit.map(Unit::symbol)})));
        }
        Ok(())
    }
}

/// The object form of a declared control.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Declared {
    value: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unit: Option<Unit>,
    /// Smallest valid value, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min: Option<f32>,
    /// Largest valid value, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<f32>,
    /// What the control changes, in a sentence an agent can act on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

impl Serialize for Parameter {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        if !self.declared() {
            return serializer.serialize_f32(self.value);
        }
        Declared {
            value: self.value,
            unit: self.unit,
            min: self.min,
            max: self.max,
            description: self.description.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Parameter {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Either;
        impl<'de> Visitor<'de> for Either {
            type Value = Parameter;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number or {\"value\", \"unit\", \"min\", \"max\", \"description\"}")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Parameter, E> {
                Ok(Parameter::bare(v as f32))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Parameter, E> {
                Ok(Parameter::bare(v as f32))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Parameter, E> {
                Ok(Parameter::bare(v as f32))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                map: A,
            ) -> std::result::Result<Parameter, A::Error> {
                let d = Declared::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(Parameter {
                    value: d.value,
                    unit: d.unit,
                    min: d.min,
                    max: d.max,
                    description: d.description,
                })
            }
        }
        deserializer.deserialize_any(Either)
    }
}

impl JsonSchema for Parameter {
    fn schema_name() -> Cow<'static, str> {
        "Parameter".into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let declared = generator.subschema_for::<Declared>();
        json_schema!({
            "description": "A numeric control: a bare number, or an object declaring its unit, inclusive range and purpose.",
            "anyOf": [{"type": "number"}, declared]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_numbers_round_trip_unchanged_and_declarations_keep_their_fields() {
        let bare: Parameter = serde_json::from_value(json!(0.021)).unwrap();
        assert_eq!(bare, Parameter::bare(0.021));
        assert_eq!(serde_json::to_value(&bare).unwrap(), json!(0.021f32));
        let text =
            json!({"value":0.021,"unit":"m","min":0.01,"max":0.03,"description":"Stone radius"});
        let declared: Parameter = serde_json::from_value(text.clone()).unwrap();
        assert_eq!(declared.unit, Some(Unit::Metre));
        let again: Parameter =
            serde_json::from_value(serde_json::to_value(&declared).unwrap()).unwrap();
        assert_eq!(again, declared);
        assert!(serde_json::from_value::<Parameter>(json!({"value":1,"units":"m"})).is_err());
        assert!(serde_json::from_value::<Parameter>(json!("1")).is_err());
    }

    #[test]
    fn ranges_are_checked_and_reported_with_details() {
        let p = Parameter {
            min: Some(0.01),
            max: Some(0.03),
            unit: Some(Unit::Metre),
            ..Parameter::bare(0.02)
        };
        assert!(p.check("jewel", 0.03).is_ok());
        let error = p.check("jewel", 0.5).unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::OutOfRange);
        assert_eq!(error.target.as_deref(), Some("jewel"));
        assert_eq!(error.details.unwrap()["unit"], "m");
        assert!(error.message.contains("[0.01, 0.03] m"));
        let inverted = Parameter {
            min: Some(2.),
            max: Some(1.),
            ..Parameter::bare(1.5)
        };
        assert!(inverted.validate_declaration("x").is_err());
    }
}
