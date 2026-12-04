//! Conservative component-family comparison; never order commits or floating labels.

use std::cmp::Ordering;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::ComponentFamily;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("pattern" = "^[0-9a-f]{40}$"))]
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

#[derive(Clone, Default, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String", extend("maxLength" = 128))]
pub struct VersionLabel(String);

impl VersionLabel {
    pub fn new(label: &str) -> Result<Self, &'static str> {
        if label.len() > 128 {
            return Err("version label exceeds 128 bytes");
        }
        Ok(Self(label.to_owned()))
    }

    fn parsed(&self, family: ComponentFamily) -> Option<(Vec<u32>, &str)> {
        let (numbers, channel) = match family {
            ComponentFamily::ValveProton => {
                let (release, update) = self.0.split_once('-')?;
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
                return Some((components, "stable"));
            }
            ComponentFamily::GeProton => {
                let rest = self.0.strip_prefix("GE-Proton")?;
                let (major, minor) = rest.split_once('-')?;
                if major.is_empty()
                    || minor.is_empty()
                    || !major.bytes().all(|b| b.is_ascii_digit())
                    || !minor.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                return Some((vec![major.parse().ok()?, minor.parse().ok()?], "ge"));
            }
            ComponentFamily::ProtonExperimental => {
                let rest = self.0.strip_prefix("experimental-")?;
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
                return Some((components, "experimental"));
            }
            ComponentFamily::CachyosProton => self.0.split_once('-')?,
            _ => return None,
        };
        if !matches!(channel, "slr" | "sarek")
            || numbers.split('.').count() != 3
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
        Some((components, channel))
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
        let (left, channel) = self.parsed(family)?;
        let (right, other_channel) = other.parsed(other_family)?;
        (channel == other_channel).then(|| left.cmp(&right))
    }

    fn public_label(&self) -> String {
        if self.parsed(ComponentFamily::ValveProton).is_some()
            || self.parsed(ComponentFamily::ProtonExperimental).is_some()
            || self.parsed(ComponentFamily::CachyosProton).is_some()
            || self.parsed(ComponentFamily::GeProton).is_some()
        {
            self.0.clone()
        } else {
            "unknown".to_owned()
        }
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
        value.public_label()
    }
}

impl std::fmt::Debug for VersionLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.public_label().fmt(f)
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
        assert_eq!(String::from(bad_date), "unknown");
    }
}
