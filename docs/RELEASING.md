# Releasing kabl

## Cut a release

1. Bump the workspace version in `Cargo.toml`, add its section to `CHANGELOG.md`, merge.
2. Tag the merge commit and push the tag: `git tag v1.0.0 && git push origin v1.0.0`.
   A release candidate is `v1.0.0-rc.1`: the base `1.0.0` must equal the workspace version, and
   any tag with a `-` is published as a GitHub pre-release.

`.github/workflows/release.yml` then runs, and publishes only if every job passes:

| job | what | `needs` |
|---|---|---|
| `prepare` | tag matches the workspace version | |
| `linux` | workspace release tests, `packaging/linux/package.sh` | `prepare` |
| `windows` | `windows-package.yml`: `kabl.vst3` build and validation, installer, zip, install tests | `prepare` |
| `publish` | one `SHA256SUMS` over all files, then `gh release create` | `prepare`, `linux`, `windows` |

Files a release publishes (for tag `vX`, `V` = tag without `v`):

- `kabl-V-linux-<arch>.tar.gz`
- `kabl-V-windows-x64-setup.exe`
- `kabl-V-windows-x64.zip`
- `SHA256SUMS` (the three above)

Notes come from `CHANGELOG.md` plus the ASIO notice. Nothing is signed (OD-W3: unsigned first), so
Windows SmartScreen warns on the installer. The Windows build steps live once, in
`.github/workflows/windows-package.yml`; `ci.yml` calls the same workflow on every PR.

Re-running `publish` for a tag whose release exists fails at `gh release create`; delete the
release (`gh release delete vX`) and re-run. A failed run publishes nothing.

## Dry run

Actions, "Release", Run workflow on any branch. It builds everything and prints the file list and
`SHA256SUMS`, uploads the files as the `release-dry-run` artifact, and creates no release.

## VST logo and trademark (OD-W6)

Checked 2026-12-03 against Steinberg's VST 3 usage guidelines
(<https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/Usage+guidelines.html>)
and the licence page (`.../VST3+License.html`).

- The VST 3 SDK is MIT-licensed since 3.8; no agreement or fee. The logo is optional; if used,
  the guidelines apply. Non-compliance does not affect the MIT rights but may infringe the trademark.
- Required wording: the first use of "VST" in product material carries the registered mark, and
  product credits and documentation carry "VST is a registered trademark of Steinberg Media
  Technologies GmbH." Not "VSTi" or other derived terms; "VST" not in a company name or logo.
- Logo: the "VST Compatible" artwork is in the SDK under `VST3_SDK/vst3_doc/artwork`. It must
  appear on every web page that promotes the product (a footer alone is not enough), in
  documentation and marketing, and should appear in the About box. Minimum print size
  20 x 18.7 mm or 15 x 10 mm depending on the variant.
- Where kabl stands: it uses no logo yet. The attribution sentence is in `THIRD-PARTY-NOTICES.md`
  (shipped with the installer and zip). The README does not mention VST. OD-W6 chose to use
  the logo, so a follow-up must add it to the website pages that mention kabl's VST3, the
  README and the About box, each with the attribution line and the registered-mark symbol on
  the first "VST". This slice does not add the artwork.
- Not confirmed from the pages: logo colour and modification rules, and wording for "VST3".
  Ask reception@steinberg.de if in doubt.
