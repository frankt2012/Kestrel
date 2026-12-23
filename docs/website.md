# Kestrel website (scaffold — not published yet)

Source: [`site/`](../site/). Deployment workflow: [`.github/workflows/pages.yml`](../.github/workflows/pages.yml).

Static landing page for Kestrel. It is self-contained: no build step, no
external fonts, no trackers, and no JavaScript beyond copy-to-clipboard for the
macOS install command.

**Status:** scaffolded and intentionally unpublished while the Windows release
finishes. GitHub Pages is not enabled by this folder or the workflow.

## Preview locally

```bash
python3 -m http.server 8000 --directory site
# open http://localhost:8000
```

## Publish when ready

1. Confirm the latest GitHub Release has both the macOS DMG and Windows x64
   NSIS installer. Both download buttons currently point at
   `https://github.com/frankt2012/Kestrel/releases/latest`.
2. Review the download copy in `site/index.html`:
   - macOS: update the notarization wording if a Developer ID build ships.
   - Windows: update the SmartScreen wording if Authenticode signing ships.
   - Update `og:image` and canonical/social URLs if a custom domain is added.
3. In GitHub repository settings → **Pages** → **Build and deployment**, set
   **Source** to **GitHub Actions**.
4. Run the **pages** workflow manually once
   (`Actions → pages → Run workflow`) or add a branch push trigger to
   `.github/workflows/pages.yml` after deciding who should deploy.
   The site deploys at `https://frankt2012.github.io/Kestrel/`.
5. After verification, optionally add a website link near the top of
   `README.md` and add a custom domain (`site/CNAME`) if desired.

## Files

- `index.html` — single-page landing site: hero, features, screenshots,
  platform downloads, footer.
- `styles.css` — dark theme matching the app; responsive down to mobile widths.
- `assets/icon-256.png`, `favicon.png`, `apple-touch-icon.png` — app icon
  derivatives.
- `assets/screenshots/*-800.webp` / `*-1600.webp` — optimized WebP versions of
  the current app screenshots from `docs/screenshots/`.
- [`.github/workflows/pages.yml`](../.github/workflows/pages.yml) — manual Pages deployment workflow (not push-triggered).
