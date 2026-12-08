//! Metadata LiterArthur will ask for at import, kept in the Project so a later hand-off needs no
//! retyping. Every field is optional; the enums only take LiterArthur's values.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::project::SharedMetadata;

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

/// A number typed by the user: finite, `.` as decimal separator, exponent allowed (`1e-3`).
pub fn parse_value(text: &str) -> Result<f64, String> {
    let t = text.trim().replace('\u{2212}', "-");
    if t.is_empty() {
        return Err("Type a number.".into());
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("`{}` is not a finite number.", text.trim())),
    }
}

/// Snap-x values typed as a comma-separated list: `1, 10, 1e2`. Empty items are ignored, so
/// blank text is no values.
pub fn parse_snap_x(text: &str) -> Result<Vec<f64>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| parse_value(s).map_err(|_| format!("snap-x: `{s}` is not a finite number")))
        .collect()
}

/// Snap-x values as the field shows them: `1, 10, 0.5`.
pub fn format_snap_x(values: &[f64]) -> String {
    values
        .iter()
        .map(f64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A field of the metadata panel. Serialised as the `Metadata` field name (`record_type`,
/// `x_unit`, `snap_x`...), which is what an agent's `set_metadata` Operation uses; [`MetaField::key`]
/// is the different, shorter key the GUI's panel sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetaField {
    Paper,
    Page,
    Source,
    Figure,
    RecordType,
    XCondition,
    XUnit,
    YUnit,
    Note,
    SnapX,
}

/// The choice of an enum field that leaves it unset.
pub const UNSET: &str = "(unset)";

impl MetaField {
    pub const ALL: [MetaField; 10] = [
        MetaField::Paper,
        MetaField::Page,
        MetaField::Source,
        MetaField::Figure,
        MetaField::RecordType,
        MetaField::XCondition,
        MetaField::XUnit,
        MetaField::YUnit,
        MetaField::Note,
        MetaField::SnapX,
    ];

    /// The fields edited as text (the others are combo boxes).
    pub const TEXT: [MetaField; 7] = [
        MetaField::Paper,
        MetaField::Page,
        MetaField::Figure,
        MetaField::XUnit,
        MetaField::YUnit,
        MetaField::Note,
        MetaField::SnapX,
    ];

    /// The key the UI sends with an edit.
    pub fn key(self) -> &'static str {
        match self {
            MetaField::Paper => "paper",
            MetaField::Page => "page",
            MetaField::Source => "source",
            MetaField::Figure => "figure",
            MetaField::RecordType => "type",
            MetaField::XCondition => "x",
            MetaField::XUnit => "x-unit",
            MetaField::YUnit => "y-unit",
            MetaField::Note => "note",
            MetaField::SnapX => "snap-x",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The choices of an enum field, [`UNSET`] first; empty for a text field.
    pub fn choices(self) -> Vec<&'static str> {
        let values: Vec<&'static str> = match self {
            MetaField::Source => Source::ALL.iter().map(|v| v.as_str()).collect(),
            MetaField::RecordType => RecordType::ALL.iter().map(|v| v.as_str()).collect(),
            MetaField::XCondition => XCondition::ALL.iter().map(|v| v.as_str()).collect(),
            _ => return Vec::new(),
        };
        std::iter::once(UNSET).chain(values).collect()
    }
}

/// The text a field shows for the metadata (an enum field: its value, or [`UNSET`]).
pub fn field_text(m: &Metadata, field: MetaField) -> String {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    match field {
        MetaField::Paper => text(&m.paper),
        MetaField::Page => m.page.map(|p| p.to_string()).unwrap_or_default(),
        MetaField::Source => m.source.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::Figure => text(&m.figure),
        MetaField::RecordType => m.record_type.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::XCondition => m.x_condition.map_or(UNSET, |v| v.as_str()).into(),
        MetaField::XUnit => text(&m.x_unit),
        MetaField::YUnit => text(&m.y_unit),
        MetaField::Note => text(&m.note),
        MetaField::SnapX => format_snap_x(&m.snap_x),
    }
}

/// Set a field from the text the user typed or chose. Text is trimmed; blank (or [`UNSET`])
/// unsets the field. Refused, leaving the metadata unchanged, for a page that is not a whole
/// number, a snap-x list with a non-number, or a value an enum field does not take.
pub fn set_field(m: &mut Metadata, field: MetaField, text: &str) -> Result<(), String> {
    let t = text.trim();
    let opt = || (!t.is_empty()).then(|| t.to_string());
    let unset = t.is_empty() || t == UNSET;
    match field {
        MetaField::Paper => m.paper = opt(),
        MetaField::Page => {
            m.page = if t.is_empty() {
                None
            } else {
                Some(
                    t.parse::<u32>()
                        .map_err(|_| format!("page: `{t}` is not a whole number (0 or more)"))?,
                )
            }
        }
        MetaField::Source => m.source = if unset { None } else { Some(t.parse()?) },
        MetaField::Figure => m.figure = opt(),
        MetaField::RecordType => m.record_type = if unset { None } else { Some(t.parse()?) },
        MetaField::XCondition => m.x_condition = if unset { None } else { Some(t.parse()?) },
        MetaField::XUnit => m.x_unit = opt(),
        MetaField::YUnit => m.y_unit = opt(),
        MetaField::Note => m.note = opt(),
        MetaField::SnapX => m.snap_x = parse_snap_x(t)?,
    }
    Ok(())
}

/// The fields a Project's Shared metadata holds: Paper, Source, Record type, X condition, X unit
/// and Y unit. A new Figure copies them; the other fields (page, figure name, note, snap-x) are
/// per Figure.
pub const SHARED_FIELDS: [MetaField; 6] = [
    MetaField::Paper,
    MetaField::Source,
    MetaField::RecordType,
    MetaField::XCondition,
    MetaField::XUnit,
    MetaField::YUnit,
];

impl MetaField {
    /// True for the six fields of the Shared metadata (see [`SHARED_FIELDS`]).
    pub fn is_shared(self) -> bool {
        SHARED_FIELDS.contains(&self)
    }
}

impl SharedMetadata {
    /// The Shared metadata as a Figure's [`Metadata`] with the other fields empty.
    pub fn to_metadata(&self) -> Metadata {
        Metadata {
            paper: self.paper.clone(),
            source: self.source,
            record_type: self.record_type,
            x_condition: self.x_condition,
            x_unit: self.x_unit.clone(),
            y_unit: self.y_unit.clone(),
            ..Metadata::default()
        }
    }

    /// The text a field shows (see [`field_text`]); `None` for a field that is not shared.
    pub fn field_text(&self, field: MetaField) -> Option<String> {
        field
            .is_shared()
            .then(|| field_text(&self.to_metadata(), field))
    }

    /// Set a shared field from text, by the rules of [`set_field`]. Refused, leaving the Shared
    /// metadata unchanged, for a field that is not shared or text the field does not take.
    pub fn set_field(&mut self, field: MetaField, text: &str) -> Result<(), String> {
        if !field.is_shared() {
            return Err(format!("`{}` is not a Shared metadata field", field.key()));
        }
        let mut m = self.to_metadata();
        set_field(&mut m, field, text)?;
        *self = Self {
            paper: m.paper,
            source: m.source,
            record_type: m.record_type,
            x_condition: m.x_condition,
            x_unit: m.x_unit,
            y_unit: m.y_unit,
        };
        Ok(())
    }

    /// Copy one shared field into a Figure's metadata; false (nothing copied) for a field that
    /// is not shared.
    pub fn copy_field_to(&self, field: MetaField, to: &mut Metadata) -> bool {
        match field {
            MetaField::Paper => to.paper = self.paper.clone(),
            MetaField::Source => to.source = self.source,
            MetaField::RecordType => to.record_type = self.record_type,
            MetaField::XCondition => to.x_condition = self.x_condition,
            MetaField::XUnit => to.x_unit = self.x_unit.clone(),
            MetaField::YUnit => to.y_unit = self.y_unit.clone(),
            _ => return false,
        }
        true
    }

    /// Copy all six shared fields into a Figure's metadata; its other fields are left alone.
    pub fn copy_to(&self, to: &mut Metadata) {
        for field in SHARED_FIELDS {
            self.copy_field_to(field, to);
        }
    }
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

    #[test]
    fn numbers_and_snap_x() {
        assert_eq!(parse_value(" 1.5e-3 "), Ok(0.0015));
        assert_eq!(parse_value("\u{2212}2"), Ok(-2.0));
        assert!(parse_value("").is_err());
        assert!(parse_value("1,5").is_err());
        assert!(parse_value("inf").is_err());
        assert!(parse_value("NaN").is_err());
        assert_eq!(parse_snap_x("1, 10,100 ,"), Ok(vec![1.0, 10.0, 100.0]));
        assert_eq!(parse_snap_x("  "), Ok(vec![]));
        let err = parse_snap_x("1, ten").unwrap_err();
        assert!(err.contains("`ten`"), "{err}");
        assert_eq!(format_snap_x(&[1.0, 0.5, 1e-7]), "1, 0.5, 0.0000001");
        assert_eq!(
            parse_snap_x(&format_snap_x(&[1.0, 0.5, 1e-7])),
            Ok(vec![1.0, 0.5, 1e-7])
        );
    }

    #[test]
    fn metadata_fields_round_trip_and_validate() {
        let mut m = Metadata::default();
        for f in MetaField::ALL {
            assert_eq!(MetaField::from_key(f.key()), Some(f));
        }
        assert_eq!(MetaField::from_key("pages"), None);
        set_field(&mut m, MetaField::Paper, " Doe_2020 ").unwrap();
        set_field(&mut m, MetaField::Page, "3").unwrap();
        set_field(&mut m, MetaField::Source, "si").unwrap();
        set_field(&mut m, MetaField::Figure, "Fig. 1").unwrap();
        set_field(&mut m, MetaField::RecordType, "gvalue").unwrap();
        set_field(&mut m, MetaField::XCondition, "dose_rate").unwrap();
        set_field(&mut m, MetaField::XUnit, "Gy/s").unwrap();
        set_field(&mut m, MetaField::YUnit, "molecules/100 eV").unwrap();
        set_field(&mut m, MetaField::Note, "±5 %").unwrap();
        set_field(&mut m, MetaField::SnapX, "1, 10").unwrap();
        assert_eq!(m.paper.as_deref(), Some("Doe_2020"));
        assert_eq!(m.page, Some(3));
        assert_eq!(m.source, Some(Source::Si));
        assert_eq!(m.record_type, Some(RecordType::Gvalue));
        assert_eq!(m.x_condition, Some(XCondition::DoseRate));
        assert_eq!(m.snap_x, [1.0, 10.0]);
        for f in MetaField::ALL {
            // The shown text sets the same value back.
            let mut again = m.clone();
            set_field(&mut again, f, &field_text(&m, f)).unwrap();
            assert_eq!(again, m, "{f:?}");
        }

        // Refusals leave the metadata unchanged.
        let before = m.clone();
        assert!(set_field(&mut m, MetaField::Page, "3.5").is_err());
        assert!(set_field(&mut m, MetaField::Page, "-1").is_err());
        assert!(set_field(&mut m, MetaField::SnapX, "1, x").is_err());
        assert!(set_field(&mut m, MetaField::Source, "supplementary").is_err());
        assert_eq!(m, before);

        // Blank text and the unset choice clear a field.
        set_field(&mut m, MetaField::Paper, "  ").unwrap();
        set_field(&mut m, MetaField::Page, "").unwrap();
        set_field(&mut m, MetaField::Source, UNSET).unwrap();
        set_field(&mut m, MetaField::SnapX, "").unwrap();
        assert_eq!((m.paper.clone(), m.page, m.source), (None, None, None));
        assert!(m.snap_x.is_empty());
        assert_eq!(field_text(&m, MetaField::Source), UNSET);
    }

    #[test]
    fn enum_choices_start_with_unset() {
        assert_eq!(MetaField::Source.choices(), [UNSET, "main", "si"]);
        assert_eq!(MetaField::RecordType.choices().len(), 5);
        assert_eq!(MetaField::XCondition.choices().len(), 10);
        assert!(MetaField::Note.choices().is_empty());
        for f in MetaField::TEXT {
            assert!(f.choices().is_empty(), "{f:?}");
        }
    }
}
