//! Colours for people who see them differently.
//!
//! About one man in twelve cannot tell some reds from some greens, and a few people cannot tell blues from yellows or
//! see no colour at all. A map that says who owns what in twenty hues is of little use to them. This module changes
//! colours so that those that would look alike to a given kind of colour vision are pulled apart.
//!
//! The method is the usual one, daltonisation: take a colour, work out what a person with that vision would see of it
//! (the matrices of Machado, Oliveira and Fernandes, 2009, full severity, worked in linear light), take what they
//! would lose, and put it into the channels they can still tell apart. For no colour vision at all (achromatopsia)
//! there is nothing to pull apart by hue, so hue is turned into lightness instead: different colours become different
//! greys.
//!
//! The kind in use is one setting for the whole program ([`set`]); everything the map draws passes its colours
//! through [`adapt_linear`], so changing it changes the map the next time its colours are sent to the screen.

use std::sync::atomic::{AtomicU8, Ordering};

/// A kind of colour vision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Vision {
    /// Usual colour vision: colours are left as they are.
    #[default]
    Normal,
    /// No red cones (red looks dark, and red and green are confused).
    Protanopia,
    /// No green cones (red and green are confused).
    Deuteranopia,
    /// No blue cones (blue and green, and yellow and violet, are confused).
    Tritanopia,
    /// No colour: everything is grey.
    Achromatopsia,
}

impl Vision {
    /// The kinds that need something done, in the order to offer them.
    pub const ALL: [Vision; 4] = [
        Vision::Deuteranopia,
        Vision::Protanopia,
        Vision::Tritanopia,
        Vision::Achromatopsia,
    ];

    /// The name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Vision::Normal => "normal",
            Vision::Protanopia => "protanopia",
            Vision::Deuteranopia => "deuteranopia",
            Vision::Tritanopia => "tritanopia",
            Vision::Achromatopsia => "achromatopsia",
        }
    }

    pub fn from_key(key: &str) -> Option<Vision> {
        [Vision::Normal]
            .into_iter()
            .chain(Vision::ALL)
            .find(|vision| vision.key() == key)
    }

    /// What it is called on screen.
    pub fn name(self) -> &'static str {
        match self {
            Vision::Normal => "Usual colour vision",
            Vision::Protanopia => "Protanopia (no red)",
            Vision::Deuteranopia => "Deuteranopia (no green)",
            Vision::Tritanopia => "Tritanopia (no blue)",
            Vision::Achromatopsia => "Achromatopsia (no colour)",
        }
    }

    /// A line on what it is.
    pub fn blurb(self) -> &'static str {
        match self {
            Vision::Normal => "Colours are shown as they are.",
            Vision::Protanopia => "Reds look dark and are mistaken for greens and browns.",
            Vision::Deuteranopia => "The most common: reds and greens are mistaken for each other.",
            Vision::Tritanopia => "Blues and greens, and yellows and violets, are mistaken.",
            Vision::Achromatopsia => "No colour is seen; hues are shown as different greys.",
        }
    }

    /// A small number for each kind, for telling when it has changed.
    pub fn index(self) -> u8 {
        match self {
            Vision::Normal => 0,
            Vision::Protanopia => 1,
            Vision::Deuteranopia => 2,
            Vision::Tritanopia => 3,
            Vision::Achromatopsia => 4,
        }
    }

    fn from_index(index: u8) -> Vision {
        match index {
            1 => Vision::Protanopia,
            2 => Vision::Deuteranopia,
            3 => Vision::Tritanopia,
            4 => Vision::Achromatopsia,
            _ => Vision::Normal,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the kind of colour vision colours are adapted for.
pub fn set(vision: Vision) {
    CURRENT.store(vision.index(), Ordering::Relaxed);
}

/// The kind in use.
pub fn current() -> Vision {
    Vision::from_index(CURRENT.load(Ordering::Relaxed))
}

type Matrix = [[f32; 3]; 3];

/// What a person with each kind of vision sees, in linear light (Machado et al. 2009, full severity).
const PROTAN: Matrix = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const DEUTAN: Matrix = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];
const TRITAN: Matrix = [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.303900],
];

/// Where what is lost goes: for red-green, into the green and blue channels; for blue-yellow, into red and green.
const SHIFT_RED_GREEN: Matrix = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 1.0]];
const SHIFT_BLUE_YELLOW: Matrix = [[1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 0.0, 0.0]];

fn apply(matrix: &Matrix, rgb: [f32; 3]) -> [f32; 3] {
    [
        matrix[0][0] * rgb[0] + matrix[0][1] * rgb[1] + matrix[0][2] * rgb[2],
        matrix[1][0] * rgb[0] + matrix[1][1] * rgb[1] + matrix[1][2] * rgb[2],
        matrix[2][0] * rgb[0] + matrix[2][1] * rgb[1] + matrix[2][2] * rgb[2],
    ]
}

fn clamp(rgb: [f32; 3]) -> [f32; 3] {
    rgb.map(|channel| channel.clamp(0.0, 1.0))
}

/// What a person with this vision sees of a colour (linear light). Used to check the adaptation, and to show a
/// preview.
pub fn simulate_linear(vision: Vision, rgb: [f32; 3]) -> [f32; 3] {
    match vision {
        Vision::Normal => rgb,
        Vision::Protanopia => clamp(apply(&PROTAN, rgb)),
        Vision::Deuteranopia => clamp(apply(&DEUTAN, rgb)),
        Vision::Tritanopia => clamp(apply(&TRITAN, rgb)),
        Vision::Achromatopsia => {
            let grey = luminance(rgb);
            [grey, grey, grey]
        }
    }
}

fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// The hue of a colour, as a share of the way round the wheel from red (0 to 1), and how saturated it is (0 to 1).
fn hue_and_saturation(srgb: [f32; 3]) -> (f32, f32) {
    let [r, g, b] = srgb;
    let top = r.max(g).max(b);
    let bottom = r.min(g).min(b);
    let spread = top - bottom;
    if spread <= 1e-6 {
        return (0.0, 0.0);
    }
    let hue = if top == r {
        ((g - b) / spread).rem_euclid(6.0)
    } else if top == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    (hue / 6.0, spread / top.max(1e-6))
}

/// The colour a person with this vision is better shown in place of `rgb` (linear light).
pub fn adapt_linear_for(vision: Vision, rgb: [f32; 3]) -> [f32; 3] {
    match vision {
        Vision::Normal => rgb,
        Vision::Protanopia | Vision::Deuteranopia | Vision::Tritanopia => {
            let seen = simulate_linear(vision, rgb);
            let lost = [rgb[0] - seen[0], rgb[1] - seen[1], rgb[2] - seen[2]];
            let shift = if vision == Vision::Tritanopia {
                &SHIFT_BLUE_YELLOW
            } else {
                &SHIFT_RED_GREEN
            };
            let moved = apply(shift, lost);
            clamp([rgb[0] + moved[0], rgb[1] + moved[1], rgb[2] + moved[2]])
        }
        Vision::Achromatopsia => {
            // Hue becomes lightness, so that two colours that differ only in hue still differ. How much of it
            // depends on how colourful the colour is: a grey stays the grey it was.
            let srgb = rgb.map(linear_to_srgb);
            let (hue, saturation) = hue_and_saturation(srgb);
            let lightness = linear_to_srgb(luminance(rgb));
            // Held between a quarter and nine tenths of the way up, so that no hue goes to black or white.
            let by_hue = 0.25 + 0.65 * hue;
            let weight = (saturation * 1.5).min(1.0) * 0.95;
            let grey = srgb_to_linear(lightness * (1.0 - weight) + by_hue * weight);
            [grey, grey, grey]
        }
    }
}

/// The colour to show in place of `rgb` (linear light), for the kind of vision in use.
pub fn adapt_linear(rgb: [f32; 3]) -> [f32; 3] {
    match current() {
        Vision::Normal => rgb,
        vision => adapt_linear_for(vision, rgb),
    }
}

/// The same for a colour in ordinary 8-bit sRGB, as the interface uses.
pub fn adapt_srgb8_for(vision: Vision, rgb: [u8; 3]) -> [u8; 3] {
    if vision == Vision::Normal {
        return rgb;
    }
    let linear = rgb.map(|channel| srgb_to_linear(f32::from(channel) / 255.0));
    adapt_linear_for(vision, linear).map(|channel| (linear_to_srgb(channel) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 3] = [200, 40, 40];
    const GREEN: [u8; 3] = [40, 160, 60];
    const BLUE: [u8; 3] = [40, 80, 200];
    const YELLOW: [u8; 3] = [230, 210, 50];
    const SWATCHES: [[u8; 3]; 6] = [RED, GREEN, BLUE, YELLOW, [170, 60, 170], [60, 170, 170]];

    fn lin(rgb: [u8; 3]) -> [f32; 3] {
        rgb.map(|channel| srgb_to_linear(f32::from(channel) / 255.0))
    }

    fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    /// How different two colours look to a person with this vision.
    fn apart(vision: Vision, a: [f32; 3], b: [f32; 3]) -> f32 {
        distance(simulate_linear(vision, a), simulate_linear(vision, b))
    }

    #[test]
    fn usual_vision_changes_nothing() {
        for swatch in SWATCHES {
            assert_eq!(adapt_srgb8_for(Vision::Normal, swatch), swatch);
            assert_eq!(adapt_linear_for(Vision::Normal, lin(swatch)), lin(swatch));
        }
    }

    #[test]
    fn greys_stay_the_greys_they_were() {
        for vision in Vision::ALL {
            for level in [0_u8, 40, 128, 200, 255] {
                let adapted = adapt_srgb8_for(vision, [level, level, level]);
                for channel in adapted {
                    assert!(
                        (i16::from(channel) - i16::from(level)).abs() <= 2,
                        "{vision:?}: grey {level} became {adapted:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn red_and_green_are_pulled_apart_for_those_who_confuse_them() {
        for vision in [Vision::Protanopia, Vision::Deuteranopia] {
            let before = apart(vision, lin(RED), lin(GREEN));
            let after = apart(
                vision,
                adapt_linear_for(vision, lin(RED)),
                adapt_linear_for(vision, lin(GREEN)),
            );
            assert!(
                after > before * 1.3,
                "{vision:?}: red and green looked {before} apart and now {after}"
            );
        }
    }

    #[test]
    fn blue_and_green_are_pulled_apart_for_those_who_confuse_them() {
        let teal = [40, 150, 140];
        let vision = Vision::Tritanopia;
        let before = apart(vision, lin(BLUE), lin(teal));
        let after = apart(
            vision,
            adapt_linear_for(vision, lin(BLUE)),
            adapt_linear_for(vision, lin(teal)),
        );
        assert!(
            after > before,
            "blue and teal looked {before} apart and now {after}"
        );
    }

    #[test]
    fn without_colour_each_hue_is_a_different_grey() {
        let greys: Vec<f32> = SWATCHES
            .iter()
            .map(|swatch| adapt_linear_for(Vision::Achromatopsia, lin(*swatch))[0])
            .collect();
        for (i, a) in greys.iter().enumerate() {
            for b in &greys[i + 1..] {
                assert!(
                    (linear_to_srgb(*a) - linear_to_srgb(*b)).abs() > 0.04,
                    "two hues came out the same grey: {greys:?}"
                );
            }
        }
        // And it is grey: the three channels are alike.
        let [r, g, b] = adapt_linear_for(Vision::Achromatopsia, lin(RED));
        assert!(r == g && g == b);
    }

    #[test]
    fn what_comes_out_is_always_a_colour_that_can_be_shown() {
        for vision in Vision::ALL {
            for red in (0..=255).step_by(51) {
                for green in (0..=255).step_by(51) {
                    for blue in (0..=255).step_by(51) {
                        let out =
                            adapt_linear_for(vision, lin([red as u8, green as u8, blue as u8]));
                        assert!(out.iter().all(|channel| (0.0..=1.0).contains(channel)));
                    }
                }
            }
        }
        // Black and white stay put.
        for vision in Vision::ALL {
            assert_eq!(adapt_srgb8_for(vision, [0, 0, 0]), [0, 0, 0]);
            let white = adapt_srgb8_for(vision, [255, 255, 255]);
            assert!(
                white.iter().all(|channel| *channel >= 253),
                "{vision:?}: {white:?}"
            );
        }
    }

    #[test]
    fn the_kinds_are_named_and_come_back_by_name() {
        for vision in [Vision::Normal].into_iter().chain(Vision::ALL) {
            assert_eq!(Vision::from_key(vision.key()), Some(vision));
            assert!(!vision.name().is_empty() && !vision.blurb().is_empty());
            assert_eq!(Vision::from_index(vision.index()), vision);
        }
        assert_eq!(Vision::from_key("nonsense"), None);
    }
}
