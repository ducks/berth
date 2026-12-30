# Berth landing page

The port authority lettering, paired harbor and wide terminal follow the
approved Berth-Landing.zip. The site covers the published CLI and upcoming work.
The browser never runs a shell or contacts a peer. Anchors, controls, text,
accessible fallback and node diagrams live in src/. The examples use the
repository's five-node manifest. The production Pages build adds the shared GPD loader for stats.getmoist.dev. Local builds remain untracked.

From the repository root with Node 24, npm and Python 3

    npm ci --prefix site
    make site-dev

Open http://127.0.0.1:4173/ . Stop with Ctrl-C. Make site-build recreates
site/dist/ for a static domain root. No original proof or reference image
enters the build. GitHub Pages serves https://berth.getmoist.dev/ from site/dist.
The Pages workflow runs on main when Cargo.toml, the site, example manifest or workflow
changes. The github-pages environment supplies SHIPS_WHISTLE_BOLD_WOFF2
as base64. The build requires this input for production. Never commit the
font or generated site. To republish, run Publish Berth site on main.

## Routes

Overview lives at /, Docs at /docs/ and Roadmap at /roadmap/. The build
combines src/layout.html with the three page bodies and writes an index.html
per route. Serve dist/ at the site root with directory indexes enabled.
The page list in build.mjs supplies navigation and page metadata. GitHub
links directly to the project repository.

## Artwork and type

* art/assets/ contains the supplied wordmark (340×48), mark (88×48),
  peers (500×150) and palette/masks. Use these only for Berth.
* art/harbor-{day,night}.webp are transparent lossless 1200×580 cutouts.
  To regenerate, copy the original 1536×1024 day.png and night.png from
  Berth/references/ into site/art/references/ and run make site-assets.
  The mask includes the upper crosshair, stars and dock lights, with a notch
  to clear the arrow. See site/proofs/edge-*.png at twice source scale.
* Inter and JetBrains Mono come from the pinned Fontsource packages with
  their licenses. Ships Whistle Bold is supplied privately at
  site/private/ShipsWhistle-Bold.woff2, from the owner's Ships-Whistle.zip.
  Only use an authorized webfont. The local build copies it into ignored
  dist/. Do not share that folder without checking embedding rights.
  OPEN_FONTS_ONLY=1 make site-build uses Roboto Condensed instead, as does
  a checkout without the private file. The commercial file is excluded from Git.
* build.mjs composes a 1200×630 sharing image from the night scene and vectors.

## Review

If needed, install matching browsers with
`cd site && npx playwright install chromium firefox`. Run make site-test
from the project root. CHROMIUM_PATH and FIREFOX_PATH may point at compatible
executables (Firefox requires Playwright's build). The test server uses
ephemeral loopback and shuts down automatically.

Chromium and Firefox 159 passed both shifts at 1536, 1440, 1280, 1024,
900, 768, 390 and 320 CSS pixels. The harness checks 200% equivalent layout,
large type, reduced motion, missing storage, disabled scripts, clipboard
failure, keyboard navigation, theme persistence and topology. Axe checks
in Chromium covered both themes on desktop and phone. No automated test
certifies screen-reader behavior. GitHub destinations resolved and the
crate was verified through the registry API (direct curl returned 403).

For 1536×1024, Chromium measured the wordmark at (32,16), period (532,370),
CTA (32,500), harbor (336,93), terminal (24,673) and diagram (896,737).
Compare proofs/*-pair.png, *-overlay.png and measurements.json. Day includes
the requested switch. The font contours, paper grain and supplied vector
geometry vary slightly from the raster. Typography and controls are live.

## Release and terminal recording

The header links to the version in Cargo.toml. The Nix and Cargo install
panels share src/install.html. Publish the crate before pushing its version
to main so the link resolves when GitHub Pages rebuilds.

Run python3 site/record.py from the repository root with Bash, Python 3,
the desired berth binary and runtime dependencies on PATH. It sends scripted
keystrokes to a real terminal in a disposable project. It checks all five
nodes with ps, runs down --volumes and saves timestamped terminal output
in site/startup.json. Review the recording before committing. The temporary
directory and supervisor PID are omitted. The recording keeps its own
version when the CLI changes. Playback is opt-in and shows the complete
transcript immediately when reduced motion is requested.
