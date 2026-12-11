# cxpm.dev

A single static page (`index.html`) plus `llms.txt` (a short guide for AI
assistants). No build step.

Hosting is the owner's decision. The domain is on Cloudflare, so Cloudflare
Pages is the simplest: create a Pages project from this repository with the
output directory `site`, no build command, and add `cxpm.dev` as a custom
domain. To serve `https://cxpm.dev/install.sh` (the address install.sh's header
mentions), copy `install.sh` and `install.ps1` into `site/` at deploy time, or
add redirects to the GitHub copies.
