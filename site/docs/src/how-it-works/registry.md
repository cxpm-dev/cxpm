# The registry

- **Versions** follow Cargo/npm rules: `"11"` = `"^11"` = at least 11.0.0,
  below 12. cxpm picks the newest versions that satisfy everyone, preferring
  the ones in `cxpm.lock`.
- **The registry** is a set of recipes in [`registry/index/`](https://github.com/cxpm-dev/cxpm/tree/main/registry/index).
  Each one names an upstream download and its checksum. A recipe's
  dependencies can only be other registry recipes.
- **The registry updates itself.** cxpm has a built-in copy, and also
  downloads `registry/index/` from this repository (a shallow, sparse git
  checkout of only that folder, under 1 MB) into `$CXPM_HOME/index`. `cxpm add`,
  `cxpm search` and templates download it again when it's over an hour old;
  `cxpm update` always does; builds don't, unless a recipe the lockfile needs
  is missing (a lockfile from a newer list), then they download once and retry.
  The two copies are merged: the more recently changed one wins, and old
  versions only one copy has stay available, so old lockfiles keep working.
  Offline, or if the download fails, cxpm says so once and uses what it has.
  Recipes that use fields this cxpm doesn't know are skipped (the built-in
  copy, if any, is used; `cxpm add` says to update cxpm).
  `CXPM_INDEX_URL` points the download at another git repository (empty: never
  download); `CXPM_REGISTRY` replaces the registry with a folder of recipes.
