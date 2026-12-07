//! Metadata LiterArthur will ask for at import, kept in the Project so a later hand-off needs no
//! retyping. Every field is optional; the enums only take LiterArthur's values.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Where in the paper the figure is (`--source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Main,
    Si,
}

/// LiterArthur record type (`--type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordType {
    Amount,
    Beam,
    Gvalue,
    Rate,
}

/// LiterArthur condition the x axis stands for (`--x`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum XCondition {
    #[serde(rename = "dose")]
    Dose,
    #[serde(rename = "dose_rate")]
    DoseRate,
    #[serde(rename = "dpp")]
    Dpp,
    #[serde(rename = "pulse_length")]
    PulseLength,
    #[serde(rename = "frequency")]
    Frequency,
    #[serde(rename = "o2")]
    O2,
    #[serde(rename = "ph")]
    Ph,
    #[serde(rename = "temperature")]
    Temperature,
    #[serde(rename = "time")]
    Time,
}

macro_rules! str_enum {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            /// Every value, in LiterArthur's order.
            pub const ALL: &'static [$ty] = &[$($ty::$variant),+];

            /// The exact text LiterArthur's command line takes.
            pub fn as_str(self) -> &'static str {
                match self { $($ty::$variant => $text),+ }
            }
        }

        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $ty {
            type Err = String;

            fn from_str(s: &str) -> Result<Self, String> {
                match s {
                    $($text => Ok($ty::$variant),)+
                    _ => Err(format!(
                        "unknown {} `{s}` (expected one of: {})",
                        stringify!($ty),
                        [$($text),+].join(", ")
                    )),
                }
            }
        }
    };
}

str_enum!(Source { Main => "main", Si => "si" });
str_enum!(RecordType { Amount => "amount", Beam => "beam", Gvalue => "gvalue", Rate => "rate" });
str_enum!(XCondition {
    Dose => "dose",
    DoseRate => "dose_rate",
    Dpp => "dpp",
    PulseLength => "pulse_length",
    Frequency => "frequency",
    O2 => "o2",
    Ph => "ph",
    Temperature => "temperature",
    Time => "time",
});

/// Project metadata for the hand-off to `literarthur digitise`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    /// Paper key or folder in the base.
    pub paper: Option<String>,
    /// PDF page index (`--page`).
    pub page: Option<u32>,
    pub source: Option<Source>,
    /// Figure name, e.g. `Fig. 35`.
    pub figure: Option<String>,
    pub record_type: Option<RecordType>,
    pub x_condition: Option<XCondition>,
    pub x_unit: Option<String>,
    pub y_unit: Option<String>,
    /// Read-off uncertainty, goes in the record `note`.
    pub note: Option<String>,
    /// Nominal x values to snap to (`--snap-x`).
    pub snap_x: Vec<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fields_optional() {
        let m: Metadata = serde_json::from_str("{}").unwrap();
        assert_eq!(m, Metadata::default());
        assert!(m.paper.is_none() && m.source.is_none() && m.snap_x.is_empty());
    }

    #[test]
    fn enums_take_only_literarthur_values() {
        assert_eq!(Source::ALL.len(), 2);
        assert_eq!(RecordType::ALL.len(), 4);
        assert_eq!(XCondition::ALL.len(), 9);
        for c in XCondition::ALL {
            assert_eq!(c.as_str().parse::<XCondition>().unwrap(), *c);
            let json = serde_json::to_string(c).unwrap();
            assert_eq!(json, format!("\"{}\"", c.as_str()));
            assert_eq!(serde_json::from_str::<XCondition>(&json).unwrap(), *c);
        }
        for t in RecordType::ALL {
            assert_eq!(serde_json::to_string(t).unwrap(), format!("\"{t}\""));
            assert_eq!(t.as_str().parse::<RecordType>().unwrap(), *t);
        }
        for s in Source::ALL {
            assert_eq!(serde_json::to_string(s).unwrap(), format!("\"{s}\""));
        }
        assert_eq!(
            XCondition::ALL
                .iter()
                .map(|c| c.as_str())
                .collect::<Vec<_>>(),
            [
                "dose",
                "dose_rate",
                "dpp",
                "pulse_length",
                "frequency",
                "o2",
                "ph",
                "temperature",
                "time"
            ]
        );
        assert!("supplementary".parse::<Source>().is_err());
        assert!("energy".parse::<RecordType>().is_err());
        assert!("Dose".parse::<XCondition>().is_err());
        assert!(serde_json::from_str::<Source>("\"supplementary\"").is_err());
        assert!(serde_json::from_str::<RecordType>("\"g\"").is_err());
        assert!(serde_json::from_str::<XCondition>("\"pressure\"").is_err());
        assert!(serde_json::from_str::<Metadata>(r#"{"source":"other"}"#).is_err());
    }

    #[test]
    fn metadata_round_trip() {
        let m = Metadata {
            paper: Some("Smith2020".into()),
            page: Some(7),
            source: Some(Source::Si),
            figure: Some("Fig. 35".into()),
            record_type: Some(RecordType::Gvalue),
            x_condition: Some(XCondition::DoseRate),
            x_unit: Some("Gy/s".into()),
            y_unit: Some("molecules/100 eV".into()),
            note: Some("+-2 %".into()),
            snap_x: vec![1.0, 10.0],
        };
        let back: Metadata = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }
}
