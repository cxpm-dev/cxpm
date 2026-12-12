# Stability and limitations

## Stability

From version 1.0, `cxpm.toml` and `cxpm.lock` stay readable by every later 1.x
version: new settings are only ever added, never renamed or removed. If a 2.0
ever changes them, cxpm will tell you what to change.

Until 1.0 (the current beta), they may still change; cxpm will say so.

## Limitations

- One version of each library per project (C++ can't link two).
- Windows: clang or MinGW's gcc, not Microsoft's `cl.exe` yet.
- Libraries are compiled on your machine (once), not downloaded prebuilt.
- HTTPS libraries (`curl`, `cpr`) don't build on macOS yet.
