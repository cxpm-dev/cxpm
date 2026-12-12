//! The downloadable package list: `$CXPM_INDEX_URL` points at a local git
//! repository laid out like cxpm's (`registry/index/*.toml`), so no network.

mod common;

use common::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

const SHA: &str = "6cb1e6d37bdcb756dbbe59be438790db409cdb4868c66e888d5df9f13f7c027f";

fn recipe(name: &str, extra: &str) -> String {
    format!(
        "name = \"{name}\"\ndescription = \"The {name} library\"\n\n[[version]]\n\
         version = \"1.0.0\"\nurl = \"file:///nonexistent-cxpm-test/{name}.tgz\"\nsha256 = \"{SHA}\"\n{extra}"
    )
}

struct Upstream {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    home: PathBuf,
    work: PathBuf,
}

impl Upstream {
    /// A repository with `registry/index/<name>.toml` for each package.
    fn new(packages: &[(&str, String)]) -> Upstream {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("upstream");
        fs::create_dir_all(repo.join("registry/index")).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/main.rs"), "// not part of the index\n").unwrap();
        let up = Upstream {
            home: tmp.path().join("home"),
            work: tmp.path().join("work"),
            repo,
            _tmp: tmp,
        };
        fs::create_dir_all(&up.work).unwrap();
        for (name, text) in packages {
            up.write(name, text);
        }
        git_init_commit(&up.repo);
        up
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.repo.join(format!("registry/index/{name}.toml")), text).unwrap();
    }

    fn commit(&self) {
        git(&self.repo, &["add", "."]);
        git(&self.repo, &["commit", "-q", "-m", "update"]);
    }

    fn cxpm_at(&self, url: &str, dir: &Path, args: &[&str]) -> Output {
        cxpm_with_env(
            dir,
            &[
                ("CXPM_HOME", &self.home),
                ("CXPM_INDEX_URL", Path::new(url)),
            ],
            args,
        )
    }

    fn cxpm(&self, args: &[&str]) -> Output {
        self.cxpm_at(&file_url(&self.repo), &self.work, args)
    }
}

#[test]
fn search_sees_packages_from_the_downloaded_list() {
    if !have(&["git"]) {
        return;
    }
    let up = Upstream::new(&[("zz-newlib", recipe("zz-newlib", ""))]);

    let o = up.cxpm(&["search", "zz-"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("zz-newlib"), "{}", stdout(&o));
    assert!(!stderr(&o).contains("note:"), "{}", stderr(&o));
    // Only the index folder is checked out.
    let index = up.home.join("index");
    assert!(index.join("registry/index/zz-newlib.toml").is_file());
    assert!(!index.join("src").exists());

    // Built-in packages are still there.
    let o = up.cxpm(&["search", "fmt"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("fmt"), "{}", stdout(&o));

    // Within the hour, the list isn't downloaded again.
    up.write("zz-second", &recipe("zz-second", ""));
    up.commit();
    let o = up.cxpm(&["search", "zz-"]);
    assert_ok(&o);
    assert!(!stdout(&o).contains("zz-second"), "{}", stdout(&o));
}

#[test]
fn update_downloads_the_list_again() {
    if !have(&["git"]) {
        return;
    }
    let up = Upstream::new(&[("zz-newlib", recipe("zz-newlib", ""))]);
    assert_ok(&up.cxpm(&["search"]));

    up.write("zz-second", &recipe("zz-second", ""));
    up.commit();
    // A project whose lockfile names a version only the new list has: the
    // build downloads the list again instead of failing.
    let app = up.work.join("app");
    assert_ok(&up.cxpm_at("", &up.work, &["init", "app"]));
    let toml = fs::read_to_string(app.join("cxpm.toml")).unwrap();
    let toml = toml.replace("[dependencies]", "[dependencies]\nzz-second = \"1.0.0\"");
    fs::write(app.join("cxpm.toml"), toml).unwrap();

    let o = up.cxpm_at(&file_url(&up.repo), &app, &["install"]);
    // The made-up URL can't be downloaded, but the recipe was found.
    let err = stderr(&o);
    assert!(!err.contains("not in the registry"), "{err}");
    assert!(err.contains("nonexistent-cxpm-test/zz-second.tgz"), "{err}");
    assert!(
        up.home
            .join("index/registry/index/zz-second.toml")
            .is_file()
    );
}

#[test]
fn offline_uses_the_built_in_list() {
    if !have(&["git"]) {
        return;
    }
    let up = Upstream::new(&[]);
    let missing = file_url(&up.work.join("no-such-repo"));
    let o = up.cxpm_at(&missing, &up.work, &["search", "fmt"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("fmt"), "{}", stdout(&o));
    assert!(
        stderr(&o).contains("note: couldn't update the package list"),
        "{}",
        stderr(&o)
    );
    assert!(
        stderr(&o).contains("the list built into cxpm"),
        "{}",
        stderr(&o)
    );

    // Turned off: no note.
    let o = up.cxpm_at("", &up.work, &["search", "fmt"]);
    assert_ok(&o);
    assert!(!stderr(&o).contains("note:"), "{}", stderr(&o));
}

#[test]
fn recipes_for_a_newer_cxpm_are_skipped() {
    if !have(&["git"]) {
        return;
    }
    let future = "future-field = true\n";
    let up = Upstream::new(&[
        ("zz-future", recipe("zz-future", future)),
        // A built-in package whose new recipe this cxpm can't read: the
        // built-in copy still serves it.
        ("fmt", recipe("fmt", future)),
    ]);
    let o = up.cxpm(&["search", "fmt"]);
    assert_ok(&o);
    assert!(stdout(&o).contains("fmt"), "{}", stdout(&o));

    assert_ok(&up.cxpm_at("", &up.work, &["init", "app"]));
    let o = up.cxpm_at(
        &file_url(&up.repo),
        &up.work.join("app"),
        &["add", "zz-future"],
    );
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("`zz-future` needs a newer cxpm"),
        "{}",
        stderr(&o)
    );
}
