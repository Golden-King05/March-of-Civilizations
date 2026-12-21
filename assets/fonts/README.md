# Fonts

## Built into the program (`crates/moc-app/src/ui/theme.rs`)

- **Inter** (Regular, SemiBold): the interface text and the Modern theme's headings. SIL Open Font License 1.1
  and Apache-2.0; see `LICENSE-Inter.txt`.
- **Caladea** (Regular, Bold, Italic): the serif used for headings in the Brass & ink and Parchment themes.
  SIL Open Font License 1.1; see `LICENSE-Caladea.txt`.
- **Noto Sans**, **Noto Serif** (Regular, Bold): stand behind Inter and Caladea. They have the letters those two lack, so
  Latin, Greek and Cyrillic are complete: Icelandic and Faroese (Þ Ð Æ), Vietnamese (every tone-marked vowel), Turkish,
  Polish, Czech, Hungarian, Romanian, Maltese, Welsh, Sami, Esperanto, Pinyin, Hawaiian, the African alphabets (Ɓ Ɗ Ɛ Ɔ
  Ŋ), Navajo, IPA and every currency sign. SIL Open Font License 1.1; see `LICENSE-Noto.txt`.

## One font for every other script (`scripts/`)

`scripts/fonts.tsv` lists each file under its ISO 15924 key (`arab`, `deva`, `hans`...), with the script, whether it runs
right to left, the languages that use it and sample letters the font must have. There are 85 fonts, about 37 MB, all
**Noto**, all SIL Open Font License 1.1 (`LICENSE-Noto.txt`; the Chinese, Japanese and Korean fonts are Noto Sans CJK,
`LICENSE-Noto-CJK.txt`). They are read from disk when a language that needs them is chosen, not built in.

Living scripts: Arabic (Naskh-style Sans, and Nastaliq for Urdu), Hebrew, Syriac, Thaana, N'Ko, Adlam, Samaritan,
Mandaic, Hanifi Rohingya; Devanagari, Bengali, Gurmukhi, Gujarati, Odia, Tamil, Telugu, Kannada, Malayalam, Sinhala,
Ol Chiki, Meetei Mayek, Newa, Sylheti Nagri, Saurashtra, Lepcha, Limbu, Sunuwar, Sora Sompeng, Masaram and Gunjala Gondi,
Nag Mundari, Wancho, Tangsa; Thai, Lao, Khmer, Myanmar, Tai Tham, Tai Viet, Tai Le, New Tai Lue, Cham, Javanese,
Balinese, Sundanese, Batak, Rejang, Buginese, Tagalog, Buhid, Hanunoo, Tagbanwa; Tibetan, Mongolian, Yi, Lisu, Miao,
Pahawh Hmong, Mro, Kayah Li; Georgian, Armenian, Ethiopic, Tifinagh, Vai, Bamum, Bassa Vah, Medefaidrin, Osage,
Cherokee, Canadian Aboriginal Syllabics, Osmanya; Coptic, Glagolitic, Grantha (liturgical and scholarly use); and four
Han fonts, one for each way of writing Chinese and Japanese and Korean (`hans`, `hant`, `hant_hk`, `jpan`, `kore`), plus
symbols and mathematics (`zsym`, `zsy2`, `zmth`).

Scripts nobody writes today (cuneiform, runic, Brahmi, Phoenician, shorthands and the like) were left out on purpose;
add one with the steps below if a use turns up.

**Adding or replacing a font:** put the file in `scripts/`, add its line to `fonts.tsv`, and run
`cargo test -p moc-app -- ui::fonts` (it opens every font, checks the sample letters, and fails on a file that is not in
the manifest). Fonts came from <https://github.com/notofonts/notofonts.github.io> (hinted TTF, Regular) and
<https://github.com/notofonts/noto-cjk> (`Sans/SubsetOTF`).

A language picks its fonts in the last column of `assets/lang/languages.tsv`; see `docs/translation.md`.
