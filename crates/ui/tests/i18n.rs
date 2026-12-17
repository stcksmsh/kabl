//! The translation catalog: every key the code asks for is in English, every other locale
//! file fits English, and the offering threshold, fallbacks and language choice behave.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use kabl_ui::i18n::{fill, flatten, plural_base, Catalog, Texts};

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

fn english() -> Texts {
    let text = fs::read_to_string(locales_dir().join("en.json")).expect("read locales/en.json");
    flatten(&text).expect("locales/en.json flattens")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read source dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The literal first argument of every `t(`, `t_args(` and `t_count(` call in `source`, with
/// whether it came from `t_count` (which looks up the `_other` form).
fn called_keys(source: &str) -> Vec<(String, bool)> {
    let bytes = source.as_bytes();
    let mut keys = Vec::new();
    for (name, counted) in [("t(", false), ("t_args(", false), ("t_count(", true)] {
        let mut from = 0;
        while let Some(at) = source[from..].find(name) {
            let start = from + at;
            from = start + name.len();
            let before = start.checked_sub(1).map(|i| bytes[i]);
            if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
                continue;
            }
            let rest = source[from..].trim_start();
            let Some(rest) = rest.strip_prefix('"') else {
                continue;
            };
            let end = rest.find('"').expect("closed key literal");
            keys.push((rest[..end].to_string(), counted));
        }
    }
    keys
}

#[test]
fn every_key_the_code_asks_for_is_in_english() {
    let en = english();
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut asked = 0;
    let mut missing = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("read source");
        for (key, counted) in called_keys(&source) {
            asked += 1;
            let key = if counted { format!("{key}_other") } else { key };
            if !en.contains_key(&key) {
                missing.push(format!("{}: {key}", file.display()));
            }
        }
    }
    assert!(asked > 0, "the scan found no calls");
    assert!(missing.is_empty(), "keys missing from en.json: {missing:?}");
}

#[test]
fn the_scan_reads_call_shapes() {
    let source = "let a = i18n::t(\"x.a\"); print(\"no\"); t_args(\n    \"x.b\", &[]); t_count(\"x.c\", 2, &[]);";
    let keys = called_keys(source);
    assert!(keys.contains(&("x.a".into(), false)));
    assert!(keys.contains(&("x.b".into(), false)));
    assert!(keys.contains(&("x.c".into(), true)));
    assert_eq!(keys.len(), 3);
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start + 2..].find("}}") else {
            break;
        };
        found.insert(rest[start + 2..start + 2 + end].trim().to_string());
        rest = &rest[start + 2 + end + 2..];
    }
    found
}

#[test]
fn english_names_itself() {
    assert_eq!(
        english().get("language_name").map(String::as_str),
        Some("English")
    );
}

/// What is wrong with a locale against English: keys English lacks, and placeholders that
/// differ. A plural form English has no use for (`_few` in Polish) belongs to English's
/// family when English has that family's `_other`, and is held to its placeholders.
fn locale_problems(en: &Texts, own: &Texts) -> Vec<String> {
    let mut problems = Vec::new();
    for (key, value) in own {
        let english = en
            .get(key)
            .or_else(|| plural_base(key).and_then(|base| en.get(&format!("{base}_other"))));
        match english {
            None => problems.push(format!("{key} is not in en.json")),
            Some(english) if placeholders(english) != placeholders(value) => {
                problems.push(format!("{key} placeholders differ from en.json"))
            }
            Some(_) => {}
        }
    }
    problems.sort();
    problems
}

#[test]
fn other_locales_fit_english() {
    let en = english();
    let mut problems = Vec::new();
    for entry in fs::read_dir(locales_dir()).expect("read locales") {
        let path = entry.expect("dir entry").path();
        if path.extension().is_none_or(|e| e != "json") || path.ends_with("en.json") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read locale");
        match flatten(&text) {
            Ok(own) => problems.extend(
                locale_problems(&en, &own)
                    .into_iter()
                    .map(|p| format!("{}: {p}", path.display())),
            ),
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_locale_that_does_not_fit_english_is_caught() {
    let en = flatten(
        r#"{"hi": "Hi {{name}}", "files_one": "{{count}} file", "files_other": "{{count}} files"}"#,
    )
    .unwrap();
    let fits = flatten(
        r#"{"hi": "Zdravo {{name}}", "files_one": "{{count}} fajl", "files_few": "{{count}} fajla", "files_other": "{{count}} fajlova"}"#,
    )
    .unwrap();
    assert_eq!(locale_problems(&en, &fits), Vec::<String>::new());
    let wrong = flatten(
        r#"{"hi": "Zdravo {{ime}}", "bye": "Zbogom", "files_few": "fajla", "x_few": "{{count}}"}"#,
    )
    .unwrap();
    assert_eq!(
        locale_problems(&en, &wrong),
        [
            "bye is not in en.json",
            "files_few placeholders differ from en.json",
            "hi placeholders differ from en.json",
            "x_few is not in en.json",
        ]
    );
}

#[test]
fn an_empty_text_counts_as_untranslated() {
    let own = flatten(r#"{"a": "", "b": {"c": "C"}}"#).unwrap();
    assert!(!own.contains_key("a"));
    assert_eq!(own.get("b.c").map(String::as_str), Some("C"));
}

/// English with 99 plain texts and one plural family (100 texts), and a language that
/// translates the first `plain` plain texts and, when `plural`, the family's `_other`.
fn files(plain: usize, plural: bool) -> (String, String) {
    let mut en = vec![r#""language_name": "English""#.to_string()];
    en.extend((1..99).map(|i| format!(r#""k{i}": "text {i}""#)));
    en.push(r#""files_one": "{{count}} file""#.into());
    en.push(r#""files_other": "{{count}} files""#.into());
    let mut own = vec![r#""language_name": "Test""#.to_string()];
    own.extend((1..plain).map(|i| format!(r#""k{i}": "tekst {i}""#)));
    if plural {
        own.push(r#""files_other": "{{count}} filer""#.into());
    }
    (
        format!("{{{}}}", en.join(",")),
        format!("{{{}}}", own.join(",")),
    )
}

fn offered(catalog: &Catalog) -> Vec<String> {
    catalog
        .languages()
        .iter()
        .map(|(code, _)| code.to_string())
        .collect()
}

#[test]
fn a_language_is_offered_from_95_percent() {
    // language_name, k1..k93 and the plural family: 95 of 100.
    let (en, own) = files(94, true);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(offered(&catalog), ["en", "xx"]);
    assert_eq!(catalog.languages()[1].1, "Test");

    // One text fewer: 94 of 100.
    let (en, own) = files(93, true);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(offered(&catalog), ["en"]);
}

#[test]
fn a_plural_family_counts_once_via_other() {
    // 95 plain texts and no plural: 95 of 100, so the family's two English keys count once.
    let (en, own) = files(95, false);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(offered(&catalog), ["en", "xx"]);

    // 94 plain texts and only the family's `_one`: still 94 of 100.
    let (en, own) = files(94, false);
    let own = own.replacen('{', r#"{"files_one": "{{count}} fil","#, 1);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(offered(&catalog), ["en"]);
}

#[test]
fn only_english_offers_only_english() {
    let (en, _) = files(0, false);
    let catalog = Catalog::new(&[("en", &en)]);
    assert_eq!(catalog.languages(), [("en", "English")]);
}

#[test]
fn a_missing_text_falls_back_to_english() {
    let (en, own) = files(96, true);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(catalog.text("xx", "k1"), Some("tekst 1"));
    assert_eq!(catalog.text("xx", "k98"), Some("text 98"));
    assert_eq!(catalog.text("zz", "k1"), Some("text 1"));
    assert_eq!(catalog.text("xx", "nope"), None);
}

#[test]
fn plurals_use_the_english_rule_and_fall_back_to_other() {
    let (en, own) = files(96, true);
    let catalog = Catalog::new(&[("en", &en), ("xx", &own)]);
    assert_eq!(catalog.plural("en", "files", 1), Some("{{count}} file"));
    assert_eq!(catalog.plural("en", "files", 2), Some("{{count}} files"));
    assert_eq!(catalog.plural("en", "files", 0), Some("{{count}} files"));
    // No known rule for xx, and it gives no `_one`: its own `_other`, never English's `_one`.
    assert_eq!(catalog.plural("xx", "files", 1), Some("{{count}} filer"));
    assert_eq!(catalog.plural("xx", "files", 5), Some("{{count}} filer"));
}

#[test]
fn a_missing_plural_form_falls_back_to_other() {
    let en = r#"{"language_name": "English", "files_other": "{{count}} files"}"#;
    let catalog = Catalog::new(&[("en", en)]);
    assert_eq!(catalog.plural("en", "files", 1), Some("{{count}} files"));
}

#[test]
fn placeholders_are_filled_by_name() {
    assert_eq!(
        fill(
            "{{count}} of {{name}}, {{name}}",
            &[("name", "kabl"), ("count", "3")]
        ),
        "3 of kabl, kabl"
    );
    assert_eq!(fill("{{other}} stays", &[("name", "x")]), "{{other}} stays");
}

#[test]
fn the_language_comes_from_the_setting_then_the_computer_then_english() {
    let (en, own) = files(96, true);
    let catalog = Catalog::new(&[("en", &en), ("pt-BR", &own), ("sv", &own)]);
    assert_eq!(catalog.choose(Some("sv"), Some("pt_BR.UTF-8")), "sv");
    assert_eq!(catalog.choose(Some("de"), Some("pt_BR.UTF-8")), "pt-BR");
    assert_eq!(catalog.choose(None, Some("sv_SE.UTF-8")), "sv");
    assert_eq!(catalog.choose(None, Some("de-DE")), "en");
    assert_eq!(catalog.choose(None, None), "en");
}

#[test]
fn nested_keys_flatten_with_dots() {
    let texts = flatten(r#"{"a": {"b": "x", "c": {"d": "y"}}}"#).expect("flattens");
    assert_eq!(texts.get("a.b").map(String::as_str), Some("x"));
    assert_eq!(texts.get("a.c.d").map(String::as_str), Some("y"));
    assert!(flatten(r#"{"a": 1}"#).is_err());
}
