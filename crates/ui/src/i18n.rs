//! The texts the UI shows, by language. Each language is one `locales/<code>.json` in the
//! i18next JSON v4 format that Weblate reads, embedded at build time (`build.rs`). English
//! (`en.json`) is the source and the fallback: every language sits on top of it, so a text a
//! language lacks shows in English. A language is offered once `MIN_TRANSLATED_PERCENT` of
//! English's texts are translated. See `docs/TRANSLATING.md`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// How much of English a language must translate, in percent, to be offered.
pub const MIN_TRANSLATED_PERCENT: usize = 95;

/// The embedded `locales/*.json`: (language code, file text), in file-name order.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// One file's texts by dotted key (`first_run.space`).
pub type Texts = HashMap<String, String>;

/// Reads a locale file: nested objects become dotted keys; every leaf must be a string.
pub fn flatten(json: &str) -> Result<Texts, String> {
    fn walk(prefix: &str, value: &serde_json::Value, out: &mut Texts) -> Result<(), String> {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    let key = if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    };
                    walk(&key, v, out)?;
                }
                Ok(())
            }
            // Weblate may keep an untranslated text as "": that is no translation.
            serde_json::Value::String(s) if s.is_empty() => Ok(()),
            serde_json::Value::String(s) => {
                out.insert(prefix.to_string(), s.clone());
                Ok(())
            }
            _ => Err(format!("`{prefix}` is not a text")),
        }
    }
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if !value.is_object() {
        return Err("not a JSON object".into());
    }
    let mut out = Texts::new();
    walk("", &value, &mut out)?;
    Ok(out)
}

/// `key_one` -> `key`, for every plural form but `_other`.
pub fn plural_base(key: &str) -> Option<&str> {
    ["_zero", "_one", "_two", "_few", "_many"]
        .iter()
        .find_map(|s| key.strip_suffix(s))
}

/// At least `MIN_TRANSLATED_PERCENT` of English's texts are in `own`; a plural family counts
/// as one text, translated when its `_other` form is.
pub fn qualifies(en: &Texts, own: &Texts) -> bool {
    let texts: Vec<&String> = en
        .keys()
        .filter(|k| !plural_base(k).is_some_and(|b| en.contains_key(&format!("{b}_other"))))
        .collect();
    let done = texts.iter().filter(|k| own.contains_key(**k)).count();
    done * 100 >= texts.len() * MIN_TRANSLATED_PERCENT
}

/// `own` on top of English. English plural forms of a family the language translated are
/// dropped, so a form the language doesn't give falls back to its own `_other`, not to English.
pub fn overlay(en: &Texts, own: &Texts) -> Texts {
    let mut map = en.clone();
    map.retain(|k, _| !plural_base(k).is_some_and(|b| own.contains_key(&format!("{b}_other"))));
    map.extend(own.iter().map(|(k, v)| (k.clone(), v.clone())));
    map
}

/// Puts each `("name", value)` where the text says `{{name}}`.
pub fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{{{name}}}}}"), value);
    }
    out
}

/// The plural form for `n` in language `code`, for the languages known to use English's rule
/// ("one" for 1, "other" for the rest). Any other language gets "other".
pub fn plural_form(code: &str, n: u64) -> &'static str {
    const ENGLISH_RULE: &[&str] = &[
        "en", "bg", "ca", "da", "de", "el", "eo", "es", "et", "fi", "hu", "it", "nb", "nl", "nn",
        "no", "sv",
    ];
    let primary = code.split('-').next().unwrap_or(code);
    if ENGLISH_RULE.contains(&primary) && n == 1 {
        "one"
    } else {
        "other"
    }
}

/// One offered language.
pub struct Language {
    /// The file's name, `pt-BR` for `pt_BR.json`.
    pub code: String,
    /// What the Language box shows: the file's `language_name`.
    pub name: String,
    /// Its texts, with English underneath.
    texts: Texts,
}

/// The offered languages: English first, then the others by code.
pub struct Catalog {
    languages: Vec<Language>,
}

impl Catalog {
    /// Builds the catalog from (code, file text) pairs; one must be `en`. A file that doesn't
    /// read, or translates less than `MIN_TRANSLATED_PERCENT`, is left out.
    pub fn new(files: &[(&str, &str)]) -> Catalog {
        let en = files
            .iter()
            .find(|(code, _)| *code == "en")
            .and_then(|(_, text)| flatten(text).ok())
            .unwrap_or_default();
        let mut others: Vec<(&str, Texts)> = files
            .iter()
            .filter(|(code, _)| *code != "en")
            .filter_map(|(code, text)| Some((*code, flatten(text).ok()?)))
            .filter(|(_, own)| qualifies(&en, own))
            .collect();
        others.sort_by(|a, b| a.0.cmp(b.0));
        let language = |code: &str, texts: Texts| Language {
            code: code.to_string(),
            name: texts.get("language_name").cloned().unwrap_or(code.into()),
            texts,
        };
        let mut languages = vec![language("en", en.clone())];
        languages.extend(
            others
                .into_iter()
                .map(|(code, own)| language(code, overlay(&en, &own))),
        );
        Catalog { languages }
    }

    /// (code, `language_name`) of each offered language, English first.
    pub fn languages(&self) -> Vec<(&str, &str)> {
        self.languages
            .iter()
            .map(|l| (l.code.as_str(), l.name.as_str()))
            .collect()
    }

    fn get(&self, code: &str) -> &Language {
        self.languages
            .iter()
            .find(|l| l.code == code)
            .unwrap_or(&self.languages[0])
    }

    /// The text for `key` in `code` (English where `code` lacks it, or isn't offered).
    pub fn text(&self, code: &str, key: &str) -> Option<&str> {
        self.get(code).texts.get(key).map(String::as_str)
    }

    /// The plural form of `key` for `n` in `code`; `key_other` when that form is missing.
    pub fn plural(&self, code: &str, key: &str, n: u64) -> Option<&str> {
        let l = self.get(code);
        let form = plural_form(&l.code, n);
        l.texts
            .get(&format!("{key}_{form}"))
            .or_else(|| l.texts.get(&format!("{key}_other")))
            .map(String::as_str)
    }

    /// The language to use: the saved choice if offered, else the computer's language (or just
    /// its primary subtag, `sv` for `sv-SE`) if offered, else English.
    pub fn choose(&self, saved: Option<&str>, system: Option<&str>) -> &str {
        let offered = |code: &str| {
            self.languages
                .iter()
                .find(|l| l.code.eq_ignore_ascii_case(code))
                .map(|l| l.code.as_str())
        };
        if let Some(code) = saved.and_then(offered) {
            return code;
        }
        if let Some(system) = system {
            // `sv_SE.UTF-8` and `sv-SE` both mean `sv-SE`.
            let tag = system
                .split(['.', '@'])
                .next()
                .unwrap_or(system)
                .replace('_', "-");
            let primary = tag.split('-').next().unwrap_or(&tag);
            if let Some(code) = offered(&tag).or_else(|| offered(primary)) {
                return code;
            }
        }
        "en"
    }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| Catalog::new(FILES))
}

static CURRENT: RwLock<&'static str> = RwLock::new("en");

/// (code, `language_name`) of each offered language, English first.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    catalog().languages()
}

/// Sets the current language from the saved setting (`None`: follow the computer).
pub fn set_language(saved: Option<&str>) {
    let system = sys_locale::get_locale();
    let code = catalog().choose(saved, system.as_deref());
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = code;
}

/// The current language's code.
pub fn language() -> &'static str {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

/// The text for `key` in the current language. A key English lacks shows as the key itself
/// (the i18n tests fail on it).
pub fn t(key: &'static str) -> &'static str {
    catalog().text(language(), key).unwrap_or(key)
}

/// [`t`] with each `{{name}}` filled.
pub fn t_args(key: &'static str, args: &[(&str, &str)]) -> String {
    fill(t(key), args)
}

/// The plural form of `key` for `n` (`key_one`, `key_other`), with `{{count}}` and each
/// `{{name}}` filled.
pub fn t_count(key: &'static str, n: u64, args: &[(&str, &str)]) -> String {
    let text = catalog().plural(language(), key, n).unwrap_or(key);
    let count = n.to_string();
    let mut all = vec![("count", count.as_str())];
    all.extend_from_slice(args);
    fill(text, &all)
}
