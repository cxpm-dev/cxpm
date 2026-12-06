//! Version solving for registry packages.
//!
//! A small backtracking solver: for each package, try the highest version that
//! satisfies every requirement on it (the locked version first, if it still
//! fits), add that version's own requirements, and backtrack on conflicts.
//! One version per package. No I/O: the index is a trait.

pub use semver::{Version, VersionReq};
use std::collections::BTreeMap;

/// One published version of a package and what it requires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub version: Version,
    pub deps: Vec<(String, VersionReq)>,
}

pub trait Index {
    /// Every published version of `name`, in any order. None if unknown.
    fn versions(&self, name: &str) -> Option<Vec<Candidate>>;
}

/// "`by` needs `name` matching `req`".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub name: String,
    pub req: VersionReq,
    pub by: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SolveError {
    #[error("`{name}` is not in the registry (required by {by})")]
    Unknown { name: String, by: String },
    #[error("{}", no_match_message(.name, .reqs, .available))]
    NoMatch {
        name: String,
        /// (requirement, who asked)
        reqs: Vec<(String, String)>,
        available: Vec<String>,
    },
    #[error("dependency resolution gave up after {0} steps")]
    TooComplex(usize),
}

fn no_match_message(name: &str, reqs: &[(String, String)], available: &[String]) -> String {
    let mut s = format!("no version of `{name}` satisfies every requirement:");
    for (req, by) in reqs {
        s.push_str(&format!("\n  {req} (required by {by})"));
    }
    s.push_str(&format!("\n  available: {}", available.join(", ")));
    s
}

const MAX_STEPS: usize = 10_000;

/// Pick one version per package so every requirement holds.
pub fn solve(
    reqs: &[Requirement],
    index: &dyn Index,
    locked: &BTreeMap<String, Version>,
) -> Result<BTreeMap<String, Version>, SolveError> {
    let mut solver = Solver {
        index,
        locked,
        chosen: BTreeMap::new(),
        reqs: reqs.to_vec(),
        steps: 0,
    };
    solver.step()?;
    Ok(solver.chosen)
}

struct Solver<'a> {
    index: &'a dyn Index,
    locked: &'a BTreeMap<String, Version>,
    chosen: BTreeMap<String, Version>,
    reqs: Vec<Requirement>,
    steps: usize,
}

impl Solver<'_> {
    fn step(&mut self) -> Result<(), SolveError> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(SolveError::TooComplex(MAX_STEPS));
        }
        // Next undecided package, by name, so results are deterministic.
        let Some(name) = self
            .reqs
            .iter()
            .map(|r| r.name.clone())
            .filter(|n| !self.chosen.contains_key(n))
            .min()
        else {
            return Ok(());
        };

        let mut versions = self
            .index
            .versions(&name)
            .ok_or_else(|| SolveError::Unknown {
                name: name.clone(),
                by: self
                    .reqs
                    .iter()
                    .find(|r| r.name == name)
                    .unwrap()
                    .by
                    .clone(),
            })?;
        versions.sort_by(|a, b| b.version.cmp(&a.version));
        if let Some(locked) = self.locked.get(&name)
            && let Some(i) = versions.iter().position(|c| &c.version == locked)
        {
            let c = versions.remove(i);
            versions.insert(0, c);
        }

        let candidates: Vec<Candidate> = versions
            .iter()
            .filter(|c| self.reqs_on(&name).all(|r| r.req.matches(&c.version)))
            .cloned()
            .collect();
        if candidates.is_empty() {
            return Err(self.no_match(&name, &versions, None));
        }

        let mut last_err = None;
        for c in candidates {
            let by = format!("{name} {}", c.version);
            let new: Vec<Requirement> = c
                .deps
                .iter()
                .map(|(n, req)| Requirement {
                    name: n.clone(),
                    req: req.clone(),
                    by: by.clone(),
                })
                .collect();
            // A new requirement on an already-chosen package must still hold.
            if let Some(bad) = new
                .iter()
                .find(|r| self.chosen.get(&r.name).is_some_and(|v| !r.req.matches(v)))
            {
                let all = self.index.versions(&bad.name).unwrap_or_default();
                last_err = Some(self.no_match(&bad.name, &all, Some(bad)));
                continue;
            }

            let saved = self.reqs.len();
            self.chosen.insert(name.clone(), c.version.clone());
            self.reqs.extend(new);
            match self.step() {
                Ok(()) => return Ok(()),
                Err(e @ SolveError::TooComplex(_)) => return Err(e),
                Err(e) => last_err = Some(e),
            }
            self.reqs.truncate(saved);
            self.chosen.remove(&name);
        }
        Err(last_err.expect("at least one candidate was tried"))
    }

    fn reqs_on<'b>(&'b self, name: &'b str) -> impl Iterator<Item = &'b Requirement> {
        self.reqs.iter().filter(move |r| r.name == name)
    }

    fn no_match(
        &self,
        name: &str,
        versions: &[Candidate],
        extra: Option<&Requirement>,
    ) -> SolveError {
        let mut reqs: Vec<(String, String)> = self
            .reqs_on(name)
            .chain(extra)
            .map(|r| (r.req.to_string(), r.by.clone()))
            .collect();
        reqs.dedup();
        let mut available: Vec<&Version> = versions.iter().map(|c| &c.version).collect();
        available.sort_by(|a, b| b.cmp(a));
        SolveError::NoMatch {
            name: name.to_string(),
            reqs,
            available: available.iter().map(|v| v.to_string()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// (version, [(dep, req)])
    type FakeVersion = (&'static str, Vec<(&'static str, &'static str)>);

    /// name -> versions
    struct Fake(HashMap<&'static str, Vec<FakeVersion>>);

    impl Index for Fake {
        fn versions(&self, name: &str) -> Option<Vec<Candidate>> {
            self.0.get(name).map(|vs| {
                vs.iter()
                    .map(|(v, deps)| Candidate {
                        version: Version::parse(v).unwrap(),
                        deps: deps
                            .iter()
                            .map(|(n, r)| (n.to_string(), VersionReq::parse(r).unwrap()))
                            .collect(),
                    })
                    .collect()
            })
        }
    }

    fn req(name: &str, r: &str) -> Requirement {
        Requirement {
            name: name.into(),
            req: VersionReq::parse(r).unwrap(),
            by: "your project".into(),
        }
    }

    fn solved(s: &BTreeMap<String, Version>) -> Vec<String> {
        s.iter().map(|(n, v)| format!("{n} {v}")).collect()
    }

    fn index() -> Fake {
        Fake(HashMap::from([
            (
                "fmt",
                vec![("10.2.1", vec![]), ("11.0.2", vec![]), ("11.1.0", vec![])],
            ),
            (
                "spdlog",
                vec![
                    ("1.13.0", vec![("fmt", "^10")]),
                    ("1.14.1", vec![("fmt", "^11")]),
                ],
            ),
            ("json", vec![("3.11.3", vec![])]),
        ]))
    }

    #[test]
    fn picks_highest_matching_versions() {
        let s = solve(
            &[req("spdlog", "*"), req("json", "^3")],
            &index(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(solved(&s), ["fmt 11.1.0", "json 3.11.3", "spdlog 1.14.1"]);
    }

    #[test]
    fn caret_is_the_default() {
        let s = solve(&[req("fmt", "10.0")], &index(), &BTreeMap::new()).unwrap();
        assert_eq!(solved(&s), ["fmt 10.2.1"]);
    }

    #[test]
    fn backtracks_to_an_older_version() {
        // fmt is pinned to 10, so spdlog must drop to 1.13.0.
        let s = solve(
            &[req("fmt", "^10"), req("spdlog", "*")],
            &index(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(solved(&s), ["fmt 10.2.1", "spdlog 1.13.0"]);
    }

    #[test]
    fn prefers_the_locked_version_when_it_still_fits() {
        let locked = BTreeMap::from([("fmt".to_string(), Version::parse("11.0.2").unwrap())]);
        let s = solve(&[req("fmt", "^11")], &index(), &locked).unwrap();
        assert_eq!(solved(&s), ["fmt 11.0.2"]);

        let s = solve(&[req("fmt", "^10")], &index(), &locked).unwrap();
        assert_eq!(solved(&s), ["fmt 10.2.1"], "locked version no longer fits");
    }

    #[test]
    fn conflicts_explain_who_asked_for_what() {
        let err = solve(
            &[req("fmt", "~11.0"), req("spdlog", "<1.14")],
            &index(),
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "no version of `fmt` satisfies every requirement:\n  \
             ~11.0 (required by your project)\n  \
             ^10 (required by spdlog 1.13.0)\n  \
             available: 11.1.0, 11.0.2, 10.2.1"
        );
    }

    #[test]
    fn unknown_packages_name_the_requester() {
        let mut fake = index();
        fake.0.insert("app", vec![("1.0.0", vec![("nope", "*")])]);
        let err = solve(&[req("app", "*")], &fake, &BTreeMap::new()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`nope` is not in the registry (required by app 1.0.0)"
        );
    }

    #[test]
    fn no_requirements_is_an_empty_solution() {
        assert!(solve(&[], &index(), &BTreeMap::new()).unwrap().is_empty());
    }
}
