//! The fonts for every script the game may be shown in.
//!
//! Inter and Caladea (with Noto Sans and Noto Serif behind them) are built into the program and cover Latin, Greek and
//! Cyrillic, including the rarer Latin letters (Icelandic, Vietnamese, Turkish, Maltese, Welsh, Sami, the African
//! alphabets...). Every other script has a Noto font in `assets/fonts/scripts/`, listed in `fonts.tsv` under an ISO 15924
//! key (`arab`, `deva`, `hans`...). A language names the scripts it is written in in the last column of
//! `assets/lang/languages.tsv`; when it is chosen, those fonts are read and put behind the built-in ones, so a phrase in
//! that language draws. The files are read when needed rather than built in because the Chinese, Japanese and Korean
//! fonts alone are about 30 MB.
//!
//! i18n-exempt: font and script names are for developers (the manifest), not shown to a player.

use std::path::Path;

/// One font in `assets/fonts/scripts/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    /// The ISO 15924 code of the script (`arab`), or a variant of it (`hant_hk`).
    pub key: String,
    /// The file in `assets/fonts/scripts/`.
    pub file: String,
    /// The script's name in English.
    pub script: String,
    /// Whether the script is written right to left.
    pub right_to_left: bool,
    /// The languages that use it.
    pub used_for: String,
    /// Letters the font must have, to tell it is the right file.
    pub sample: String,
}

/// Reads `fonts.tsv`: `key`, file, script, direction (`ltr` or `rtl`), used for, sample letters.
pub fn parse_manifest(text: &str) -> Vec<Face> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let key = fields.next()?.trim().to_owned();
            let file = fields.next()?.trim().to_owned();
            let script = fields.next()?.trim().to_owned();
            let right_to_left = fields.next()?.trim() == "rtl";
            let used_for = fields.next()?.trim().to_owned();
            let sample = fields.next().unwrap_or("").trim().to_owned();
            (!key.is_empty() && !file.is_empty()).then_some(Face {
                key,
                file,
                script,
                right_to_left,
                used_for,
                sample,
            })
        })
        .collect()
}

/// The folder the script fonts are in.
pub fn folder(assets: &Path) -> std::path::PathBuf {
    assets.join("fonts").join("scripts")
}

/// Every font the game has, from the manifest. Empty if the manifest cannot be read.
pub fn manifest(assets: &Path) -> Vec<Face> {
    std::fs::read_to_string(folder(assets).join("fonts.tsv"))
        .map(|text| parse_manifest(&text))
        .unwrap_or_default()
}

/// The fonts for these script keys, in the order given: `(name, bytes)`. A key the manifest lacks, or a file that cannot
/// be read, is skipped (and logged), so the game still starts and shows the rest.
pub fn read(assets: &Path, keys: &[String]) -> Vec<(String, Vec<u8>)> {
    let faces = manifest(assets);
    let mut out = Vec::new();
    for key in keys {
        let Some(face) = faces.iter().find(|face| &face.key == key) else {
            log::warn!("no font for the script `{key}` in assets/fonts/scripts/fonts.tsv");
            continue;
        };
        match std::fs::read(folder(assets).join(&face.file)) {
            Ok(bytes) => out.push((face.file.clone(), bytes)),
            Err(error) => log::warn!("could not read the font {}: {error}", face.file),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn covers(font: &ttf_parser::Face, text: &str) -> Vec<char> {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .filter(|c| font.glyph_index(*c).is_none())
            .collect()
    }

    fn file(name: &str) -> Vec<u8> {
        std::fs::read(assets().join("fonts").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn every_font_in_the_manifest_exists_has_its_script_and_is_licensed() {
        let faces = manifest(&assets());
        assert!(faces.len() > 60, "only {} fonts", faces.len());
        let mut keys = std::collections::HashSet::new();
        for face in &faces {
            assert!(
                keys.insert(face.key.clone()),
                "{} is listed twice",
                face.key
            );
            let bytes = std::fs::read(folder(&assets()).join(&face.file))
                .unwrap_or_else(|e| panic!("{}: {e}", face.file));
            let font = ttf_parser::Face::parse(&bytes, 0)
                .unwrap_or_else(|e| panic!("{} is not a font: {e}", face.file));
            assert!(!face.sample.is_empty(), "{} has no sample", face.key);
            let missing = covers(&font, &face.sample);
            assert!(missing.is_empty(), "{} lacks {missing:?}", face.file);
        }
        // Every file in the folder is in the manifest (nothing is shipped unused or unlisted).
        for entry in std::fs::read_dir(folder(&assets())).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != "fonts.tsv" {
                assert!(
                    faces.iter().any(|face| face.file == name),
                    "{name} is not in fonts.tsv"
                );
            }
        }
        assert!(assets().join("fonts/LICENSE-Noto.txt").exists());
        assert!(assets().join("fonts/LICENSE-Noto-CJK.txt").exists());
    }

    #[test]
    fn the_major_scripts_have_a_font() {
        let faces = manifest(&assets());
        for key in [
            "arab", "aran", "hebr", "deva", "beng", "guru", "gujr", "orya", "taml", "telu", "knda",
            "mlym", "sinh", "thai", "laoo", "khmr", "mymr", "tibt", "geor", "armn", "ethi", "mong",
            "thaa", "syrc", "nkoo", "tfng", "cher", "cans", "hans", "hant", "hant_hk", "jpan",
            "kore", "zsym", "zsy2", "zmth",
        ] {
            assert!(
                faces.iter().any(|face| face.key == key),
                "no font for {key}"
            );
        }
    }

    #[test]
    fn the_right_to_left_scripts_are_marked() {
        let faces = manifest(&assets());
        for key in ["arab", "aran", "hebr", "thaa", "syrc", "nkoo", "adlm"] {
            let face = faces.iter().find(|face| face.key == key).unwrap();
            assert!(face.right_to_left, "{key} is right to left");
        }
        for key in ["deva", "hans", "jpan", "thai"] {
            let face = faces.iter().find(|face| face.key == key).unwrap();
            assert!(!face.right_to_left, "{key} is left to right");
        }
    }

    #[test]
    fn a_language_font_is_read_and_a_missing_one_is_skipped() {
        let got = read(&assets(), &["thai".into(), "nope".into(), "hebr".into()]);
        let names: Vec<&str> = got.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            ["NotoSansThai-Regular.ttf", "NotoSansHebrew-Regular.ttf"]
        );
    }

    /// The letters of the Latin-script languages that are not in plain English, each set by the language that needs it.
    /// Inter or Noto Sans (the built-in sans faces) must draw every one; Caladea or Noto Serif the serif faces.
    const LATIN: &[(&str, &str)] = &[
        ("Icelandic", "ÁáÐðÉéÍíÓóÚúÝýÞþÆæÖö"),
        ("Faroese", "ÁáÐðÍíÓóÚúÝýÆæØø"),
        (
            "Vietnamese",
            "ĂăÂâĐđÊêÔôƠơƯư\
             ÀàÁáÃãẠạẢả ẰằẮắẲẳẴẵẶặ ẦầẤấẨẩẪẫẬậ ÈèÉéẼẽẸẹẺẻ ỀềẾếỂểỄễỆệ ÌìÍíĨĩỊịỈỉ \
             ÒòÓóÕõỌọỎỏ ỒồỐốỔổỖỗỘộ ỜờỚớỞởỠỡỢợ ÙùÚúŨũỤụỦủ ỪừỨứỬửỮữỰự ỲỳÝýỸỹỴỵỶỷ",
        ),
        ("Turkish and Azerbaijani", "ĞğİıŞşÇçÖöÜüƏə"),
        ("Polish", "ĄąĆćĘęŁłŃńÓóŚśŹźŻż"),
        (
            "Czech and Slovak",
            "ÁáČčĎďÉéĚěÍíŇňÓóŘřŠšŤťÚúŮůÝýŽžĹĺĽľŔŕÔôÄä",
        ),
        ("Hungarian", "ŐőŰűÖöÜü"),
        ("Romanian", "ĂăÂâÎîȘșȚț"),
        ("Croatian, Serbian and Slovene", "ĆćČčĐđŠšŽž"),
        ("Latvian and Lithuanian", "ĀāČčĒēĢģĪīĶķĻļŅņŠšŪūŽžĖėĮįŲų"),
        ("Estonian and Finnish", "ÄäÖöÕõÜüŠšŽž"),
        ("Maltese", "ĊċĠġĦħŻż"),
        ("Welsh", "ŴŵŶŷẀẁẂẃẄẅỲỳ"),
        ("Sami", "ÁáČčĐđŊŋŠšŦŧŽž"),
        ("Esperanto", "ĈĉĜĝĤĥĴĵŜŝŬŭ"),
        ("Albanian", "ËëÇç"),
        ("Catalan", "ÀàÈèÉéÍíÒòÓóÚúÇçÏïÜü·Ŀŀ"),
        ("Portuguese and Spanish", "ÃãÕõÂâÊêÔôÁáÉéÍíÓóÚúÇçÑñ¿¡"),
        ("French", "ÀàÂâÆæÇçÉéÈèÊêËëÎîÏïÔôŒœÙùÛûÜüŸÿ«»"),
        ("German", "ÄäÖöÜüẞß"),
        ("Scandinavian", "ÅåÄäÖöÆæØø"),
        ("Hawaiian and Maori", "ĀāĒēĪīŌōŪūʻ"),
        (
            "Pinyin",
            "ĀāÁáǍǎÀàĒēÉéĚěÈèĪīÍíǏǐÌìŌōÓóǑǒÒòŪūÚúǓǔÙùǕǖǗǘǙǚǛǜÜü",
        ),
        (
            "African alphabets",
            "ƁɓƊɗƐɛƔɣƖɩƗɨƜɯƝɲŊŋƆɔƉɖƘƙƤƥƬƭƲʋƳƴƷʒ\
             ẸẹỌọṢṣ",
        ),
        ("Navajo and Athabaskan", "ĄąĮįǪǫŁłʼ"),
        ("Phonetics", "ʃʒθðɑɪʊəɜɐɔɛŋɲʔʕʰʷˈˌːˑ"),
        ("Currencies", "€£¥₹₽₺₩₪₫₴₦₱₵₡₭₮₲₼₾฿¢"),
        ("Typography", "–—‘’“”„‚…•·×÷±≈≠≤≥°′″№©®™§¶†‡‰←→↑↓↔"),
    ];

    #[test]
    fn the_sans_faces_draw_every_latin_alphabet_with_noto_sans_behind_inter() {
        let inter = file("Inter-Regular.otf");
        let semibold = file("Inter-SemiBold.otf");
        let noto = file("NotoSans-Regular.ttf");
        let inter = ttf_parser::Face::parse(&inter, 0).unwrap();
        let semibold = ttf_parser::Face::parse(&semibold, 0).unwrap();
        let noto = ttf_parser::Face::parse(&noto, 0).unwrap();
        for (language, letters) in LATIN {
            // What Inter lacks, Noto Sans has: the chain is Inter, Noto Sans.
            for font in [&inter, &semibold] {
                let still_missing: Vec<char> = covers(font, letters)
                    .into_iter()
                    .filter(|c| noto.glyph_index(*c).is_none())
                    .collect();
                assert!(
                    still_missing.is_empty(),
                    "{language}: neither Inter nor Noto Sans has {still_missing:?}"
                );
            }
        }
    }

    #[test]
    fn the_serif_faces_draw_every_latin_alphabet_with_noto_serif_behind_caladea() {
        let caladea = file("Caladea-Regular.ttf");
        let bold = file("Caladea-Bold.ttf");
        let noto = file("NotoSerif-Regular.ttf");
        let noto_bold = file("NotoSerif-Bold.ttf");
        let caladea = ttf_parser::Face::parse(&caladea, 0).unwrap();
        let bold = ttf_parser::Face::parse(&bold, 0).unwrap();
        let noto = ttf_parser::Face::parse(&noto, 0).unwrap();
        let noto_bold = ttf_parser::Face::parse(&noto_bold, 0).unwrap();
        for (language, letters) in LATIN {
            for (font, behind) in [(&caladea, &noto), (&bold, &noto_bold)] {
                let still_missing: Vec<char> = covers(font, letters)
                    .into_iter()
                    .filter(|c| behind.glyph_index(*c).is_none())
                    .collect();
                // Currency and phonetic signs may fall to the symbol fonts, so only the letters are required here.
                if *language != "Currencies"
                    && *language != "Typography"
                    && *language != "Phonetics"
                {
                    assert!(
                        still_missing.is_empty(),
                        "{language}: neither Caladea nor Noto Serif has {still_missing:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_names_in_the_game_data_draw_in_the_built_in_fonts() {
        // Every letter outside ASCII in the province, state, region, culture and language names.
        let mut letters = std::collections::BTreeSet::new();
        for file in [
            "map/provinces.csv",
            "map/states.csv",
            "map/regions.csv",
            "culture/cultures.csv",
            "culture/languages.csv",
        ] {
            let text = std::fs::read_to_string(assets().join(file)).unwrap();
            letters.extend(text.chars().filter(|c| !c.is_ascii() && c.is_alphabetic()));
        }
        let inter = file("Inter-Regular.otf");
        let noto = file("NotoSans-Regular.ttf");
        let inter = ttf_parser::Face::parse(&inter, 0).unwrap();
        let noto = ttf_parser::Face::parse(&noto, 0).unwrap();
        let text: String = letters.iter().collect();
        let missing: Vec<char> = covers(&inter, &text)
            .into_iter()
            .filter(|c| noto.glyph_index(*c).is_none())
            .collect();
        assert!(missing.is_empty(), "the game's own names need {missing:?}");
    }

    #[test]
    fn languages_name_only_fonts_the_manifest_has() {
        let text = std::fs::read_to_string(assets().join("lang/languages.tsv")).unwrap();
        let faces = manifest(&assets());
        for info in moc_core::i18n::parse_languages(&text) {
            for key in &info.fonts {
                assert!(
                    faces.iter().any(|face| &face.key == key),
                    "{} names the font {key}, which fonts.tsv lacks",
                    info.code
                );
            }
        }
    }
}
