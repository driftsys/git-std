//! Which tag prefixes of the root and of the packages stop `git std bump`.

mod version_file_support;

use std::path::Path;
use version_file_support::*;

fn assert_stops(repo: &Path, message: &str) {
    let output = std_command(repo, &["bump", "--dry-run"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error = with_slashes(&text(&output.stderr));
    assert!(error.contains(message), "{error}");
}

/// Two packages, each with its scheme, whose tags have no separator.
fn joined_tags(prefix: &str, format: &str, packages: [(&str, &str); 2]) -> tempfile::TempDir {
    let [(first, first_scheme), (second, second_scheme)] = packages;
    let config = format!(
        "monorepo = true\n[versioning]\ntag_prefix = '{prefix}'\ntag_template = '{{name}}{{version}}'\n\
         calver_format = '{format}'\n\
         [[packages]]\nname = '{first}'\npath = 'a'\nscheme = '{first_scheme}'\n\
         [[packages]]\nname = '{second}'\npath = 'm'\nscheme = '{second_scheme}'\n"
    );
    repository(&[(".git-std.toml", &config)])
}

#[test]
fn the_order_of_the_packages_does_not_matter() {
    let message = "the tags of the package 'core2'";
    let calver = "YYYY.MM.PATCH";
    for packages in [
        [("core", "semver"), ("core2", "semver")],
        [("core2", "semver"), ("core", "semver")],
        [("core2", "calver"), ("core", "patch")],
    ] {
        let repo = joined_tags("v", calver, packages);
        assert_stops(repo.path(), message);
    }
}

#[test]
fn a_later_calver_version_can_have_a_leading_digit_that_the_first_one_lacks() {
    let packages = [("core", "semver"), ("core2", "calver")];
    let repo = joined_tags("r", "YYYY.PATCHMM.DD", packages);
    assert_stops(repo.path(), "the tags of the package 'core2'");
}

#[test]
fn the_second_package_is_compared_with_the_root() {
    for (name, message) in [
        (
            "v",
            "the package 'v' (m) and the root would have the same tags",
        ),
        (
            "v2",
            "the tags of the package 'v2' (m) would also count as releases of the root",
        ),
    ] {
        let packages = [("one", "semver"), (name, "semver")];
        let repo = joined_tags("v", "YYYY.MM.PATCH", packages);
        assert_stops(repo.path(), message);
    }
}

#[test]
fn packages_that_are_not_neighbours_are_compared() {
    let config = "monorepo = true\n[versioning]\ntag_template = '{name}{version}'\n\
                  [[packages]]\nname = 'core'\npath = 'a'\n\
                  [[packages]]\nname = 'other'\npath = 'n'\n\
                  [[packages]]\nname = 'core2'\npath = 'm'\n";
    let repo = repository(&[(".git-std.toml", config)]);
    assert_stops(repo.path(), "the tags of the package 'core2' (m)");
}

/// `core` gets for example 2026.12.0 from the date of today, and `core20` gets 26.12.0.
#[test]
fn equal_planned_tags_stop_the_bump() {
    let packages = [("core", "calver"), ("core20", "semver")];
    let repo = joined_tags("r", "YYYY.MM.PATCH", packages);
    let output = succeeds(repo.path(), &["bump", "--dry-run", "--format", "json"]);
    let plan = text(&output.stdout);
    let tag = plan
        .split('"')
        .find(|word| word.starts_with("core20") && word.ends_with(".0") && word.len() > 11)
        .unwrap_or_else(|| panic!("{plan}"));
    let (year, month) = tag["core20".len()..tag.len() - 2].split_once('.').unwrap();
    let month: u32 = month.parse().unwrap();
    std::fs::write(
        repo.path().join("m/VERSION"),
        format!("{year}.{}.0\n", month - 1),
    )
    .unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "feat: set the version"]);
    assert_stops(repo.path(), &format!("would both get the tag '{tag}'"));
}

#[test]
fn the_root_can_have_the_longer_prefix() {
    let repo = joined_tags(
        "v2",
        "YYYY.MM.PATCH",
        [("v", "semver"), ("other", "semver")],
    );
    let message = "the tags of the root would also count as releases of the package 'v' (a)";
    assert_stops(repo.path(), message);
}

#[test]
fn tags_that_the_shorter_prefix_does_not_read_do_not_stop() {
    for (format, packages) in [
        ("YYYY.MM.PATCH", [("core", "calver"), ("core2", "semver")]),
        ("YYYY.PATCH", [("core", "semver"), ("core2", "calver")]),
        (
            "YYYY.MM.DD.PATCH",
            [("core", "semver"), ("core2", "calver")],
        ),
    ] {
        let repo = joined_tags("r", format, packages);
        succeeds(repo.path(), &["bump", "--dry-run"]);
    }
}

#[test]
fn a_calver_root_with_the_tags_of_a_package_stops_the_bump() {
    let config = "scheme = 'calver'\nmonorepo = true\n[versioning]\ntag_template = 'v{version}'\n\
                  [[packages]]\nname = 'one'\npath = 'a'\n";
    let repo = repository(&[(".git-std.toml", config)]);
    let message = "the package 'one' (a) and the root would have the same tags";
    assert_stops(repo.path(), message);
}

#[test]
fn a_calver_root_and_a_package_with_a_longer_prefix_do_not_stop() {
    let config = "scheme = 'calver'\nmonorepo = true\n[versioning]\ntag_template = '{name}{version}'\n\
                  [[packages]]\nname = 'v2'\npath = 'a'\nscheme = 'semver'\n";
    let repo = repository(&[(".git-std.toml", config)]);
    succeeds(repo.path(), &["bump", "--dry-run"]);
}
