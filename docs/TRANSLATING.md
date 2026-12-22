# Translating kabl

## Translate on Weblate

Translations are made on Weblate, in the browser, with nothing to install:
<https://hosted.weblate.org/projects/kabl/>.

1. Open the [translation page](https://hosted.weblate.org/projects/kabl/app/) and sign
   in with GitHub or an email address.
2. Pick your language, or add it if it is not there yet.
3. Translate. Weblate sends the changes to kabl as a pull request.

Please follow the rules below.

## Rules for translations

- Every text lives in `locales/`, one JSON file per language, in the i18next
  JSON format that Weblate reads.
- `locales/en.json` is the source. Anything not yet translated shows in
  English.
- `{{name}}` is filled in by kabl. Keep it exactly as it is, and keep every
  one of them; you may move it within the sentence.
- Keys ending in `_one` and `_other` are plural forms of the same text
  (`_one` for one item, `_other` for any other count).
- Plain text only: no HTML, no Markdown.
- `language_name` is the name of your language, written in your language
  ("Svenska", "Français"). Translate it first: it is what the Language box
  shows.
- `cargo test` checks that every other locale file has only keys that exist
  in English, with the same `{{…}}` placeholders.

## When a language shows up

A language shows up in kabl by itself once about 95% of the English keys are
translated, with no code change. A plural text counts once, through its
`_other` form. It is listed in Settings, in the Language box, by its
`language_name`.

kabl follows the computer's language when it matches one that is offered,
until a language is picked in the Language box. A missing plural form falls
back to `_other`. A language whose plural rules differ from English needs its
rule added to `plural_form()` in `crates/ui/src/i18n.rs`.

## Maintainers

The Weblate component uses file format "i18next JSON file v4", file mask
`locales/*.json` and monolingual base language file `locales/en.json`. It
pushes changes as pull requests, and the repository has the GitHub webhook
`https://hosted.weblate.org/hooks/github/` so Weblate picks up new English
texts. Project and component:
[`kabl/app`](https://hosted.weblate.org/projects/kabl/app/).
