# cxpm.dev

A single static page (`index.html`) plus `llms.txt` (a short guide for AI
assistants). No build step: `scripts/build-site.sh` copies them, `install.sh`
and `install.ps1` (served as `https://cxpm.dev/install.sh` and `/install.ps1`)
and a `_headers` file into one folder. `scripts/check-site.sh` checks it (CI).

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

Preview locally: `scripts/build-site.sh && python3 -m http.server -d target/site`.
