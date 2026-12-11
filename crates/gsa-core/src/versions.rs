//! Conservative component-family comparison; never order commits or floating labels.

use std::cmp::Ordering;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::ComponentFamily;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("pattern" = "^[0-9a-f]{40}$")))]
pub struct Revision(String);

impl Revision {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Revision {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 40
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("revision must be an exact 40-character lowercase Git commit");
        }
        Ok(Self(value))
    }
}

impl From<Revision> for String {
    fn from(value: Revision) -> Self {
        value.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedChannel {
    ValveStable,
    Ge,
    Experimental,
    CachyosSlr,
    CachyosSarek,
}

impl ParsedChannel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ValveStable => "stable",
            Self::Ge => "ge",
            Self::Experimental => "experimental",
            Self::CachyosSlr => "slr",
            Self::CachyosSarek => "sarek",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedVersion {
    pub family: ComponentFamily,
    pub channel: ParsedChannel,
    pub components: Vec<u32>,
    pub raw: String,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("maxLength" = 128)))]
pub enum VersionLabel {
    Parsed(ParsedVersion),
    #[default]
    Unparsed,
}

impl VersionLabel {
    pub fn new(label: &str) -> Result<Self, &'static str> {
        if label.len() > 128 {
            return Err("version label exceeds 128 bytes");
        }
        Ok(parse_any_version(label).map_or(Self::Unparsed, Self::Parsed))
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Parsed(v) => &v.raw,
            Self::Unparsed => "unknown",
        }
    }

    pub fn family(&self) -> Option<ComponentFamily> {
        match self {
            Self::Parsed(v) => Some(v.family),
            Self::Unparsed => None,
        }
    }

    pub fn is_parsed(&self) -> bool {
        matches!(self, Self::Parsed(_))
    }

    pub fn compare(
        &self,
        family: ComponentFamily,
        other: &Self,
        other_family: ComponentFamily,
    ) -> Option<Ordering> {
        if family != other_family {
            return None;
        }
        let (Self::Parsed(left), Self::Parsed(right)) = (self, other) else {
            return None;
        };
        (left.family == family && right.family == other_family && left.channel == right.channel)
            .then(|| left.components.cmp(&right.components))
    }
}

fn parse_any_version(label: &str) -> Option<ParsedVersion> {
    parse_for_family(label, ComponentFamily::ValveProton)
        .or_else(|| parse_for_family(label, ComponentFamily::ProtonExperimental))
        .or_else(|| parse_for_family(label, ComponentFamily::CachyosProton))
        .or_else(|| parse_for_family(label, ComponentFamily::GeProton))
}

fn parse_for_family(label: &str, family: ComponentFamily) -> Option<ParsedVersion> {
    match family {
        ComponentFamily::ValveProton => {
            let (release, update) = label.split_once('-')?;
            if release.split('.').count() != 2
                || !release.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                || !update.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let mut components: Vec<u32> = release
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            components.push(update.parse().ok()?);
            Some(ParsedVersion {
                family,
                channel: ParsedChannel::ValveStable,
                components,
                raw: label.to_owned(),
            })
        }
        ComponentFamily::GeProton => {
            let rest = label.strip_prefix("GE-Proton")?;
            let (major, minor) = rest.split_once('-')?;
            if major.is_empty()
                || minor.is_empty()
                || !major.bytes().all(|b| b.is_ascii_digit())
                || !minor.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            Some(ParsedVersion {
                family,
                channel: ParsedChannel::Ge,
                components: vec![major.parse().ok()?, minor.parse().ok()?],
                raw: label.to_owned(),
            })
        }
        ComponentFamily::ProtonExperimental => {
            let rest = label.strip_prefix("experimental-")?;
            let (release, date_str) = rest.split_once('-')?;
            if release.split('.').count() != 2
                || !release.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                || date_str.len() != 8
                || !date_str.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let date: u32 = date_str.parse().ok()?;
            if !valid_yyyymmdd(date) {
                return None;
            }
            let mut components: Vec<u32> = release
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            components.push(date);
            Some(ParsedVersion {
                family,
                channel: ParsedChannel::Experimental,
                components,
                raw: label.to_owned(),
            })
        }
        ComponentFamily::CachyosProton => {
            let (numbers, channel_str) = label.split_once('-')?;
            let channel = match channel_str {
                "slr" => ParsedChannel::CachyosSlr,
                "sarek" => ParsedChannel::CachyosSarek,
                _ => return None,
            };
            if numbers.split('.').count() != 3
                || !numbers.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            {
                return None;
            }
            let components: Vec<u32> = numbers
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            if !valid_yyyymmdd(components[2]) {
                return None;
            }
            Some(ParsedVersion {
                family,
                channel,
                components,
                raw: label.to_owned(),
            })
        }
        _ => None,
    }
}

impl TryFrom<String> for VersionLabel {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl From<VersionLabel> for String {
    fn from(value: VersionLabel) -> Self {
        match value {
            VersionLabel::Parsed(v) => v.raw,
            VersionLabel::Unparsed => "unknown".to_owned(),
        }
    }
}

impl std::fmt::Debug for VersionLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

fn valid_yyyymmdd(date: u32) -> bool {
    let (year, month, day) = (date / 10000, date / 100 % 100, date % 100);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (2000..=9999).contains(&year) && day > 0 && day <= days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ge_proton_and_proton_experimental_labels() {
        let ge1 = VersionLabel::new("GE-Proton9-27").unwrap();
        let ge2 = VersionLabel::new("GE-Proton10-4").unwrap();
        assert_eq!(
            ge1.compare(ComponentFamily::GeProton, &ge2, ComponentFamily::GeProton),
            Some(Ordering::Less)
        );
        assert_eq!(String::from(ge2), "GE-Proton10-4");

        let exp1 = VersionLabel::new("experimental-10.0-20261015").unwrap();
        let exp2 = VersionLabel::new("experimental-10.0-20261101").unwrap();
        assert_eq!(
            exp1.compare(
                ComponentFamily::ProtonExperimental,
                &exp2,
                ComponentFamily::ProtonExperimental
            ),
            Some(Ordering::Less)
        );
        assert_eq!(String::from(exp2), "experimental-10.0-20261101");

        let bad_date = VersionLabel::new("experimental-10.0-20260230").unwrap();
        assert_eq!(bad_date, VersionLabel::Unparsed);
        assert_eq!(String::from(bad_date), "unknown");

        let raw_secret = VersionLabel::new("/home/private/secret").unwrap();
        assert_eq!(raw_secret, VersionLabel::Unparsed);
        assert_eq!(serde_json::to_string(&raw_secret).unwrap(), "\"unknown\"");
        let roundtrip: VersionLabel = serde_json::from_str("\"GE-Proton10-4\"").unwrap();
        assert!(matches!(roundtrip, VersionLabel::Parsed(_)));
        assert_eq!(
            serde_json::to_string(&roundtrip).unwrap(),
            "\"GE-Proton10-4\""
        );
    }
}
