//! Country identity and per-country simulation state.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::tech::{Research, TechId, TechSet};

/// A three-character country identifier, in the spirit of `ENG` or `USA`.
///
/// Stored inline as three bytes so it is `Copy`, allocation-free and cheap to
/// use as a map key — the simulation will compare and hash these constantly
/// once there is anything to simulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryTag([u8; 3]);

/// Why a string could not be used as a [`CountryTag`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TagError {
    #[error("country tag must be exactly 3 characters, got {0}")]
    WrongLength(usize),
    #[error("country tag must be ASCII letters or digits, got `{0}`")]
    InvalidCharacter(String),
}

impl CountryTag {
    /// Parses a tag, upper-casing ASCII letters so `usa` and `USA` are one tag.
    pub fn new(text: &str) -> Result<Self, TagError> {
        let bytes = text.as_bytes();
        if bytes.len() != 3 {
            return Err(TagError::WrongLength(text.chars().count()));
        }
        let mut tag = [0u8; 3];
        for (slot, &byte) in tag.iter_mut().zip(bytes) {
            if !byte.is_ascii_alphanumeric() {
                return Err(TagError::InvalidCharacter(text.to_owned()));
            }
            *slot = byte.to_ascii_uppercase();
        }
        Ok(Self(tag))
    }

    pub fn as_str(&self) -> &str {
        // Every byte was checked to be ASCII alphanumeric at construction.
        std::str::from_utf8(&self.0).expect("tag bytes are validated ASCII")
    }
}

impl fmt::Display for CountryTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CountryTag {
    type Err = TagError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::new(text)
    }
}

impl Serialize for CountryTag {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CountryTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        CountryTag::new(&text).map_err(serde::de::Error::custom)
    }
}

/// An 8-bit-per-channel colour, used for map fill and UI accents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color(pub [u8; 3]);

impl Color {
    /// Linear-space floats for the GPU.
    ///
    /// Colours are authored in sRGB, so converting to the linear space the
    /// renderer blends in requires the sRGB transfer function, not a plain
    /// divide by 255 — skipping it makes every fill read too bright.
    pub fn to_linear_rgb(self) -> [f32; 3] {
        self.0.map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    /// Deterministically derives a distinct colour from a tag.
    ///
    /// Placeholder until countries carry authored colours: the same tag always
    /// yields the same colour, so the map is stable across runs and saves.
    pub fn from_tag(tag: CountryTag) -> Self {
        // FNV-1a over the tag bytes, then spread the hash around the hue circle.
        let mut hash: u32 = 0x811c_9dc5;
        for byte in tag.0 {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        let hue = f32::from((hash & 0xffff) as u16) / 65535.0 * 360.0;
        // Muted saturation and lightness keep political colours legible under
        // the border and text overlays that will sit on top of them.
        hsl_to_color(hue, 0.42, 0.62)
    }
}

fn hsl_to_color(hue_degrees: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = (hue_degrees / 60.0).rem_euclid(6.0);
    let secondary = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let offset = lightness - chroma / 2.0;
    Color([
        (((r + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
        (((g + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
        (((b + offset) * 255.0).round()).clamp(0.0, 255.0) as u8,
    ])
}

/// Per-country simulation state.
///
/// Deliberately thin: it carries only what the framework needs to prove that
/// state survives a save/load round trip. Economy, population and politics
/// belong here as they are built.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Country {
    pub tag: CountryTag,
    pub name: String,
    pub color: Color,
    /// Head-count at the scenario start, seeded from the map data.
    pub population: u64,
    /// What the nation has to spend, in Global Standard Currency.
    ///
    /// `#[serde(default)]` so a save written before money existed loads with an
    /// empty treasury rather than refusing to open.
    #[serde(default)]
    pub treasury: crate::money::Money,
    /// Everything this nation has researched.
    ///
    /// Seeded at the scenario's start from how far along the tree the nation
    /// begins — see [`crate::tech::StartingLevels`] — and grown from there.
    #[serde(default, skip_serializing_if = "TechSet::is_empty")]
    pub technologies: TechSet,
    /// The province this nation is run from, by index. `None` for a country
    /// the map could not seat anywhere.
    #[serde(default)]
    pub capital: Option<u32>,
    /// This country's own market. Every country has one; nothing is traded
    /// between them yet, so for now a country's market is exactly what its own
    /// buildings make and its own people want.
    #[serde(default)]
    pub market: crate::market::Market,
    /// The taxes this government has set.
    #[serde(default)]
    pub tax_policy: crate::tax::Policy,
    /// How much construction labour the government leaves to the country's companies.
    #[serde(default)]
    pub company_building: crate::construction::Allocation,
    /// What it is working on, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research: Option<Research>,
}

impl Country {
    pub fn new(tag: CountryTag, name: impl Into<String>) -> Self {
        Self {
            tag,
            name: name.into(),
            color: Color::from_tag(tag),
            population: 0,
            treasury: crate::money::Money::ZERO,
            capital: None,
            tax_policy: Default::default(),
            company_building: Default::default(),
            technologies: TechSet::new(),
            market: crate::market::Market::taxing(crate::tax::Taxes::standard()),
            research: None,
        }
    }

    /// Whether this nation holds a technology.
    pub fn has(&self, tech: TechId) -> bool {
        self.technologies.contains(tech)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalises_tags() {
        assert_eq!(CountryTag::new("usa").unwrap().as_str(), "USA");
        assert_eq!(CountryTag::new("ENG").unwrap().as_str(), "ENG");
        assert_eq!(CountryTag::new("A1B").unwrap().as_str(), "A1B");
    }

    #[test]
    fn case_differences_produce_the_same_tag() {
        assert_eq!(
            CountryTag::new("usa").unwrap(),
            CountryTag::new("USA").unwrap()
        );
    }

    #[test]
    fn rejects_tags_the_simulation_cannot_store() {
        assert_eq!(CountryTag::new("US"), Err(TagError::WrongLength(2)));
        assert_eq!(CountryTag::new("USAA"), Err(TagError::WrongLength(4)));
        // Natural Earth uses `-99` for entities without an assigned code; it
        // must be rejected here so the map loader substitutes a real tag.
        assert!(matches!(
            CountryTag::new("-99"),
            Err(TagError::InvalidCharacter(_))
        ));
    }

    #[test]
    fn tag_roundtrips_through_serde() {
        let tag = CountryTag::new("FRA").unwrap();
        let json = serde_json::to_string(&tag).unwrap();
        assert_eq!(json, "\"FRA\"");
        assert_eq!(serde_json::from_str::<CountryTag>(&json).unwrap(), tag);
        assert!(serde_json::from_str::<CountryTag>("\"TOOLONG\"").is_err());
    }

    #[test]
    fn tag_colours_are_stable_and_distinct() {
        let usa = CountryTag::new("USA").unwrap();
        assert_eq!(Color::from_tag(usa), Color::from_tag(usa));
        assert_ne!(
            Color::from_tag(usa),
            Color::from_tag(CountryTag::new("FRA").unwrap())
        );
    }

    #[test]
    fn srgb_endpoints_convert_exactly() {
        assert_eq!(Color([0, 0, 0]).to_linear_rgb(), [0.0, 0.0, 0.0]);
        let white = Color([255, 255, 255]).to_linear_rgb();
        for channel in white {
            assert!((channel - 1.0).abs() < 1e-5, "expected 1.0, got {channel}");
        }
        // Mid grey must land near 0.216 in linear space, not 0.5.
        let grey = Color([128, 128, 128]).to_linear_rgb()[0];
        assert!((grey - 0.2159).abs() < 1e-3, "expected ~0.216, got {grey}");
    }
}
