# Publishing cxpm to package managers

Templates for each package manager live in `templates/`. After a release
(`git tag v1.0.0 && git push --tags` runs the "Release" workflow):

```sh
gh release download v1.0.0 --pattern '*.sha256' --dir /tmp/sums
scripts/package-manifests.sh 1.0.0 /tmp/sums packaging/out
```

Then submit `packaging/out/...`:

| Where | What | How |
|---|---|---|
| Scoop | `scoop/cxpm.json` | a bucket repo (`cxpm-dev/scoop-bucket`), or a PR to ScoopInstaller/Extras |
| winget | `winget/<version>/*.yaml` | `wingetcreate submit`, or a PR to microsoft/winget-pkgs under `manifests/c/cxpm-dev/cxpm/<version>/` |
| Homebrew | `homebrew/cxpm.rb` | a tap repo `cxpm-dev/homebrew-tap` (`Formula/cxpm.rb`); users run `brew install cxpm-dev/tap/cxpm` |
| AUR | `aur/PKGBUILD`, `aur/cxpm.sh` | the `cxpm-bin` AUR package (`makepkg --printsrcinfo > .SRCINFO`, then push) |

All of these need the repository and its releases to be public.

**AUR and the name clash:** libxpm owns `/usr/bin/cxpm` on Arch, so
`cxpm-bin` installs to `/opt/cxpm/bin` and adds it to the front of `PATH` in
`/etc/profile.d/cxpm.sh` (new login shells).

`scripts/check-packaging.sh` checks the templates with made-up checksums (CI runs it).
