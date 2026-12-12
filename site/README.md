# cxpm.dev

A single static page (`index.html`) plus `llms.txt` (a short guide for AI
assistants). No build step: `scripts/build-site.sh` copies them, `install.sh`
and `install.ps1` (served as `https://cxpm.dev/install.sh` and `/install.ps1`)
and a `_headers` file into one folder. `scripts/check-site.sh` checks it (CI).

## Hosting: Cloudflare Pages

Deployed by the `site` workflow, which only runs when started by hand
(Actions → site → Run workflow). The site is public as soon as it runs.

One-time setup:

1. Cloudflare dashboard → Workers & Pages → Create → Pages → "Use direct
   upload", project name `cxpm` (upload any small folder; the workflow
   replaces it).
2. The project → Custom domains → add `cxpm.dev` (the domain is already on
   Cloudflare, so DNS is set up for you).
3. My Profile → API Tokens → Create token → "Edit Cloudflare Workers"
   template, or a custom token with Account → Cloudflare Pages → Edit.
4. GitHub repo → Settings → Secrets and variables → Actions: add
   `CLOUDFLARE_API_TOKEN` (the token) and `CLOUDFLARE_ACCOUNT_ID` (shown on the
   right of the dashboard's Workers & Pages overview).

Preview locally: `scripts/build-site.sh && python3 -m http.server -d target/site`.
