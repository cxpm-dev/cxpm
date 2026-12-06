//! Turn dependency requests into a pinned, ordered set of packages.
//!
//! No filesystem or network access: the caller passes a `load` function that
//! fetches one package and reports its own dependencies, so tests use fakes.
//!
//! Phase 1 rules: sources are given directly (git, url, path), so there is no
//! version solving. Each name appears once; two different sources for the
//! same name is a conflict.

mod lockfile;
pub mod registry;

pub use lockfile::{FILE_NAME as LOCK_FILE_NAME, LockError, LockedPackage, Lockfile};
use std::collections::{BTreeMap, BTreeSet};

/// One dependency request. `spec` identifies the request (e.g.
/// `git+https://x/y?tag=v1`) and is all this crate compares; `source` is the
/// caller's own data, passed back to `load` untouched.
#[derive(Debug, Clone)]
pub struct Request<S> {
    pub name: String,
    pub spec: String,
    pub source: S,
}

/// What `load` returns for a package.
#[derive(Debug, Clone)]
pub struct Loaded<S> {
    /// Exact version that was fetched (git commit, tarball sha256), if any.
    pub pin: Option<String>,
    pub deps: Vec<Request<S>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub lock: Lockfile,
    /// Package names with dependents before their dependencies (link order).
    pub order: Vec<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ResolveError {
    #[error(
        "`{name}` is requested with two different sources:\n  {first_by}: {first}\n  {second_by}: {second}"
    )]
    Conflict {
        name: String,
        first_by: String,
        first: String,
        second_by: String,
        second: String,
    },
    #[error("{name}: {message}")]
    Load { name: String, message: String },
    #[error("dependency cycle involving: {0}")]
    Cycle(String),
}

const ROOT: &str = "your project";

/// How many packages are fetched at once.
const PARALLEL_LOADS: usize = 8;

/// Walk the dependency graph breadth-first from `root`, loading each level's
/// packages in parallel.
///
/// For each package, `load` receives the request and, when the previous
/// lockfile has the same name *and* the same spec, its pinned version, so
/// unchanged dependencies stay exactly as they were.
pub fn resolve<S: Clone + Send + Sync>(
    root: Vec<Request<S>>,
    previous: Option<&Lockfile>,
    load: impl Fn(&Request<S>, Option<&str>) -> Result<Loaded<S>, String> + Sync,
) -> Result<Resolution, ResolveError> {
    let mut wave: Vec<(String, Request<S>)> =
        root.into_iter().map(|r| (ROOT.to_string(), r)).collect();
    // name -> (spec, who asked first)
    let mut seen: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut packages: BTreeMap<String, LockedPackage> = BTreeMap::new();

    // Breadth-first, one wave (graph level) at a time: check conflicts in
    // order, then load the wave's new packages in parallel.
    while !wave.is_empty() {
        let mut todo: Vec<Request<S>> = Vec::new();
        for (requester, req) in wave {
            if let Some((spec, first_by)) = seen.get(&req.name) {
                if *spec != req.spec {
                    return Err(ResolveError::Conflict {
                        name: req.name,
                        first_by: first_by.clone(),
                        first: spec.clone(),
                        second_by: requester,
                        second: req.spec,
                    });
                }
                continue;
            }
            seen.insert(req.name.clone(), (req.spec.clone(), requester));
            todo.push(req);
        }

        let locked_pin = |req: &Request<S>| {
            previous
                .and_then(|l| l.find(&req.name))
                .filter(|p| p.source == req.spec)
                .and_then(|p| p.pin.as_deref())
        };
        let mut results = Vec::with_capacity(todo.len());
        for chunk in todo.chunks(PARALLEL_LOADS) {
            std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|req| scope.spawn(|| load(req, locked_pin(req))))
                    .collect();
                results.extend(
                    handles
                        .into_iter()
                        .map(|h| h.join().expect("load panicked")),
                );
            });
        }

        let mut next = Vec::new();
        for (req, result) in todo.into_iter().zip(results) {
            let loaded = result.map_err(|message| ResolveError::Load {
                name: req.name.clone(),
                message,
            })?;
            let mut dependencies: Vec<String> =
                loaded.deps.iter().map(|d| d.name.clone()).collect();
            dependencies.sort();
            dependencies.dedup();
            packages.insert(
                req.name.clone(),
                LockedPackage {
                    name: req.name.clone(),
                    source: req.spec.clone(),
                    pin: loaded.pin,
                    dependencies,
                },
            );
            next.extend(loaded.deps.into_iter().map(|d| (req.name.clone(), d)));
        }
        wave = next;
    }

    let order = dependents_first(&packages)?;
    Ok(Resolution {
        lock: Lockfile::new(packages.into_values().collect()),
        order,
    })
}

/// Topological order with dependents before dependencies; ties broken by name
/// so the result is deterministic.
fn dependents_first(
    packages: &BTreeMap<String, LockedPackage>,
) -> Result<Vec<String>, ResolveError> {
    let mut incoming: BTreeMap<&str, usize> = packages.keys().map(|k| (k.as_str(), 0)).collect();
    for p in packages.values() {
        for d in &p.dependencies {
            *incoming
                .get_mut(d.as_str())
                .expect("every dependency was loaded") += 1;
        }
    }
    let mut ready: BTreeSet<&str> = incoming
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(k, _)| *k)
        .collect();
    let mut order = Vec::with_capacity(packages.len());
    while let Some(name) = ready.pop_first() {
        order.push(name.to_string());
        for d in &packages[name].dependencies {
            let n = incoming.get_mut(d.as_str()).unwrap();
            *n -= 1;
            if *n == 0 {
                ready.insert(d);
            }
        }
    }
    if order.len() != packages.len() {
        let stuck: Vec<&str> = incoming
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(k, _)| *k)
            .collect();
        return Err(ResolveError::Cycle(stuck.join(", ")));
    }
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn req(name: &str, spec: &str) -> Request<()> {
        Request {
            name: name.into(),
            spec: spec.into(),
            source: (),
        }
    }

    /// (pin, deps as (name, spec))
    type FakePackage = (&'static str, Vec<(&'static str, &'static str)>);

    /// A fake package world: name -> package.
    struct World(HashMap<&'static str, FakePackage>);

    impl World {
        fn load(&self, r: &Request<()>, locked: Option<&str>) -> Result<Loaded<()>, String> {
            let (pin, deps) = self.0.get(r.name.as_str()).ok_or("not found")?;
            Ok(Loaded {
                pin: Some(locked.unwrap_or(pin).to_string()),
                deps: deps.iter().map(|(n, s)| req(n, s)).collect(),
            })
        }
    }

    fn world() -> World {
        // app -> {text, math}; text -> greet; math -> greet  (a diamond)
        World(HashMap::from([
            ("text", ("t1", vec![("greet", "git+g")])),
            ("math", ("m1", vec![("greet", "git+g")])),
            ("greet", ("g1", vec![])),
        ]))
    }

    #[test]
    fn diamond_is_deduplicated_and_ordered() {
        let w = world();
        let r = resolve(
            vec![req("text", "git+t"), req("math", "git+m")],
            None,
            |r, l| w.load(r, l),
        )
        .unwrap();
        assert_eq!(r.order, ["math", "text", "greet"]);
        let names: Vec<_> = r.lock.packages.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["greet", "math", "text"]);
        assert_eq!(r.lock.find("text").unwrap().dependencies, ["greet"]);
    }

    #[test]
    fn each_package_is_loaded_once() {
        let w = world();
        let calls = std::sync::Mutex::new(Vec::new());
        resolve(
            vec![req("text", "git+t"), req("math", "git+m")],
            None,
            |r, l| {
                calls.lock().unwrap().push(r.name.clone());
                w.load(r, l)
            },
        )
        .unwrap();
        let mut calls = calls.into_inner().unwrap();
        calls.sort();
        assert_eq!(calls, ["greet", "math", "text"]);
    }

    #[test]
    fn conflicting_sources_are_an_error() {
        let w = World(HashMap::from([
            ("text", ("t1", vec![("greet", "git+other")])),
            ("greet", ("g1", vec![])),
        ]));
        let err = resolve(
            vec![req("greet", "git+g"), req("text", "git+t")],
            None,
            |r, l| w.load(r, l),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "`greet` is requested with two different sources:\n  your project: git+g\n  text: git+other"
        );
    }

    #[test]
    fn locked_pins_are_reused_only_when_the_spec_is_unchanged() {
        let w = world();
        let previous = Lockfile::new(vec![
            LockedPackage {
                name: "greet".into(),
                source: "git+g".into(),
                pin: Some("old-greet".into()),
                dependencies: vec![],
            },
            LockedPackage {
                name: "text".into(),
                source: "git+t?tag=v0".into(), // spec changed since
                pin: Some("old-text".into()),
                dependencies: vec!["greet".into()],
            },
        ]);
        let r = resolve(vec![req("text", "git+t")], Some(&previous), |r, l| {
            w.load(r, l)
        })
        .unwrap();
        assert_eq!(
            r.lock.find("greet").unwrap().pin.as_deref(),
            Some("old-greet")
        );
        assert_eq!(r.lock.find("text").unwrap().pin.as_deref(), Some("t1"));
    }

    #[test]
    fn load_errors_name_the_package() {
        let err = resolve(vec![req("nope", "git+n")], None, |_, _| {
            Err::<Loaded<()>, _>("boom".into())
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "nope: boom");
    }

    #[test]
    fn cycles_are_detected() {
        let w = World(HashMap::from([
            ("a", ("1", vec![("b", "git+b")])),
            ("b", ("2", vec![("a", "git+a")])),
        ]));
        let err = resolve(vec![req("a", "git+a")], None, |r, l| w.load(r, l)).unwrap_err();
        assert_eq!(err, ResolveError::Cycle("a, b".into()));
    }

    #[test]
    fn packages_on_the_same_level_load_in_parallel() {
        let names = ["a", "b", "c", "d"];
        let start = std::time::Instant::now();
        resolve(
            names.iter().map(|n| req(n, "git+x")).collect(),
            None,
            |_, _| {
                std::thread::sleep(std::time::Duration::from_millis(200));
                Ok(Loaded::<()> {
                    pin: None,
                    deps: vec![],
                })
            },
        )
        .unwrap();
        let took = start.elapsed();
        assert!(
            took < std::time::Duration::from_millis(600),
            "took {took:?}"
        );
    }

    #[test]
    fn no_dependencies_is_fine() {
        let r = resolve::<()>(vec![], None, |_, _| unreachable!()).unwrap();
        assert!(r.order.is_empty());
        assert!(r.lock.packages.is_empty());
    }
}
