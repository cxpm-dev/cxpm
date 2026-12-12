# cxpm.dev

- `index.html`: the landing page (cxpm.dev).
- `docs/`: the docs wiki (cxpm.dev/docs/), built with [mdBook](https://rust-lang.github.io/mdBook/).
  Pages are in `docs/src/`, the sidebar in `docs/src/SUMMARY.md`. Task pages
  show how to use cxpm, with examples; internals go in `docs/src/how-it-works/`.
  The library list page is generated from `registry/index/` at build time.
- `llms.txt`: a short guide for AI assistants.

`scripts/build-site.sh` builds everything into `target/site` (it adds
`install.sh`/`install.ps1` and a `_headers` file, and fetches mdBook if it
isn't installed). `scripts/check-site.sh` also checks every link (CI).

Preview: `scripts/build-site.sh && python3 -m http.server -d target/site`, then
open http://localhost:8000/docs/.

## Hosting: Cloudflare

A Worker that only serves these files (`wrangler.toml`), deployed by the
`site` workflow, which runs only when started by hand (Actions → site → Run
workflow). The site is public as soon as it runs. The first run creates the
Worker `cxpm` and attaches `cxpm.dev`; nothing to create in the dashboard.

One-time setup:

1. Cloudflare → API Tokens → Create Custom Token with only: Account →
   Workers Scripts: Edit, Account Settings: Read; Zone `cxpm.dev` → Workers
   Routes: Edit, Zone: Read, DNS: Edit. (Never an all-permissions token.)
2. GitHub repo → Settings → Secrets and variables → Actions: add
   `CLOUDFLARE_API_TOKEN` (the token) and `CLOUDFLARE_ACCOUNT_ID` (the long
   hex id in the dashboard's address, `dash.cloudflare.com/<id>/...`).
