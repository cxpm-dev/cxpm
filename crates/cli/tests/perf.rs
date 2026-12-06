//! Phase 3 gate: the warm paths must stay fast. Limits are generous (debug
//! binary, slow CI machines); the point is to catch accidental regressions
//! such as rebuilding or refetching when nothing changed.

mod common;

use common::*;
use std::time::{Duration, Instant};

/// Fastest of `n` runs, which filters out noise from other processes.
fn fastest(n: usize, mut f: impl FnMut()) -> Duration {
    (0..n)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
fn no_op_build_with_dependencies_is_fast() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let app = w.app("app_with_deps");
    assert_ok(&w.cxpm(&app, &["build"]));
    let took = fastest(5, || assert_ok(&w.cxpm(&app, &["build"])));
    assert!(
        took < Duration::from_millis(200),
        "no-op build took {took:?}"
    );
}

#[test]
fn install_from_a_lockfile_with_a_warm_store_is_fast() {
    if !have(TOOLS) {
        return;
    }
    let w = World::new();
    let first = w.app("app_with_deps");
    assert_ok(&w.cxpm(&first, &["build"]));

    // A teammate's checkout: same cxpm.toml and cxpm.lock, no build dir.
    let took = fastest(3, || {
        let copy = tempfile::tempdir_in(&w.root).unwrap();
        for file in ["cxpm.toml", "cxpm.lock"] {
            std::fs::copy(first.join(file), copy.path().join(file)).unwrap();
        }
        assert_ok(&w.cxpm(copy.path(), &["install"]));
    });
    assert!(took < Duration::from_secs(1), "warm install took {took:?}");
}
