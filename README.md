# kabl — website branch

The source of kabl's website, <https://kostavukicevic.com/kabl/>. This is an orphan branch:
it shares no history with `master` and holds only the site.

- Plain Vite, no framework, one dev dependency. `npm install && npm run dev` to work on it,
  `npm run build` for `dist/`.
- `.github/workflows/deploy-website.yml` builds and deploys it to this repository's GitHub
  Pages on every push to `website` (Settings → Pages → Source: "GitHub Actions").
- Base path: `/kabl/` by default (`vite.config.js`). For a custom domain, set the repository
  variable `BASE_PATH` to `/`, add `public/CNAME`, and update `url` in `publication.json`.
- `publication.json` is the only file stcksmsh.github.io reads from this branch (its project
  index links here). `visibility: "unlisted"` hides kabl from that index without taking the
  site down.
- Content comes from the README at the tag of the published release (now `v1.0.0-rc.2`), not
  from `master`, which can be ahead of what people can download. Update the page, the download
  links and the module list in `src/main.js` when a release is published.
- Images in `public/media/` are copies from that tag's `docs/readme-v1/` and
  `packaging/linux/logo/` (licences in its `ASSET-LICENSES.md`). `og.png` (1200 x 630, the
  link preview) is composed from the lockup and the rack screenshot.
