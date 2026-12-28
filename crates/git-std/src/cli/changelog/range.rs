//! The changelog of a revision range.

use std::collections::HashSet;
use std::path::Path;

use standard_changelog::{ChangelogConfig, RepoHost};

use crate::cli::range::{inverse_range_with_commits, warn_reversed_range};
use crate::git::{self, GitError};
use crate::ui;

use super::releases::{
    build_release_from_commits, build_tagged_release_from_commits, build_unreleased,
    one_tag_per_commit,
};
use super::{ChangelogOptions, existing_or_error, write_output};

/// Render a changelog for a specific git revision range (e.g. `v1.0.0..v2.0.0`).
pub(super) fn run_range(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
    range: &str,
) -> i32 {
    // `A...B` is a symmetric difference, which has no direction.
    let ends = range
        .split_once("..")
        .filter(|(_, to)| !to.starts_with('.'));
    let Some((from_spec, to_spec)) = ends else {
        ui::error("range must have the form A..B (e.g. v1.0.0..v2.0.0)");
        return 1;
    };
    // Git reads an omitted end as `HEAD`.
    let [from_spec, to_spec] =
        [from_spec, to_spec].map(|spec| if spec.is_empty() { "HEAD" } else { spec });

    let from_oid = match git::resolve_rev(dir, from_spec) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve '{from_spec}': {e}"));
            return 1;
        }
    };

    let to_oid = match git::resolve_rev(dir, to_spec) {
        Ok(oid) => oid,
        Err(e) => {
            ui::error(&format!("cannot resolve '{to_spec}': {e}"));
            return 1;
        }
    };

    let history = match super::Shallow::read(dir) {
        Ok(history) => history,
        Err(error) => {
            ui::error(&error.to_string());
            return 1;
        }
    };
    if !super::has_complete_history(&history, dir, &to_oid, &[&from_oid], || {
        tag_name(dir, from_spec)
    }) {
        return 1;
    }
    let commits = match git::walk_commits(dir, &to_oid, Some(&from_oid)) {
        Ok(c) => c,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    if commits.is_empty()
        && let Some(inverse) = inverse_range_with_commits(dir, range)
    {
        warn_reversed_range(range, &inverse);
        return 1;
    }

    // An empty range is not a release, also if it ends at a tag.
    if commits.is_empty() {
        ui::info(&format!("no conventional commits found in range {range}"));
        return 0;
    }

    let tags = release_tag(dir, from_spec, &from_oid, &opts.tag_prefix).and_then(|from| {
        let to = release_tag(dir, to_spec, &to_oid, &opts.tag_prefix)?;
        Ok((from, to))
    });
    let (from_tag, end_tag) = match tags {
        Ok(tags) => tags,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };
    let typed = to_spec.strip_prefix("refs/tags/").unwrap_or(to_spec);
    let version = standard_changelog::without_v(end_tag.as_deref().unwrap_or(typed));

    // A release has the maintenance line when no commit is visible, and a compare
    // link. A range without a tag at each end can be a part of a release.
    let release = if let (Some(from), Some(to)) = (&from_tag, &end_tag) {
        Some(build_tagged_release_from_commits(
            &commits,
            version,
            Some((from, to)),
            config,
        ))
    } else {
        build_release_from_commits(&commits, version, None, config)
    };
    let release = match release {
        Some(mut r) => {
            // Use the commit date of the "to" ref.
            if let Ok(date) = git::commit_date(dir, &to_oid) {
                r.date = date;
            }
            r
        }
        None => {
            ui::info(&format!("no conventional commits found in range {range}"));
            return 0;
        }
    };

    let Some((path, name)) = opts.output_file() else {
        let section = standard_changelog::render_version(&release, config, host);
        print!("{section}");
        return 0;
    };

    let Some(existing) = existing_or_error(&path, name) else {
        return 1;
    };
    // The range can have fewer entries, so its section does not replace the old one.
    if let Some(tag) = &end_tag
        // `git std bump` writes the version without the prefix.
        && [version, tag.strip_prefix(opts.tag_prefix.as_str()).unwrap_or(tag)]
            .iter()
            .any(|version| standard_changelog::has_section(&existing, version))
    {
        ui::error(&format!("{name} already has a section for {version}"));
        return 1;
    }
    let mut releases = vec![release];
    if standard_changelog::starts_with_unreleased(&existing, &config.title) {
        if !super::has_complete_history(&history, dir, "HEAD", &["--tags"], || None) {
            return 1;
        }
        // The new sections replace this one, so write it again.
        let in_range: HashSet<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
        match build_unreleased(dir, config, &opts.tag_prefix, &in_range) {
            Ok(unreleased) => releases.splice(0..0, unreleased),
            Err(e) => {
                ui::error(&e.to_string());
                return 1;
            }
        };
    }
    let output = standard_changelog::prepend_releases(&existing, &releases, config, host);
    write_output(&output, opts)
}

/// The name of the tag that `spec` names, for example `v1.0.0` for `tags/v1.0.0`.
fn tag_name(dir: &Path, spec: &str) -> Option<String> {
    let mut name = git::symbolic_full_name(dir, spec).ok()?;
    if name.is_empty() {
        // If a branch has the same name, Git uses the tag but does not tell its name.
        name = git::symbolic_full_name(dir, &format!("refs/tags/{spec}")).ok()?;
    }
    name.strip_prefix("refs/tags/").map(String::from)
}

/// The tag of the release at `spec`, which has the id `oid`: the tag that
/// it names, or else the tag that names the section of its commit in the full
/// changelog.
fn release_tag(
    dir: &Path,
    spec: &str,
    oid: &str,
    tag_prefix: &str,
) -> Result<Option<String>, GitError> {
    if let Some(name) = tag_name(dir, spec) {
        return Ok(Some(name));
    }
    let commit = git::resolve_rev(dir, &format!("{oid}^{{commit}}"))?;
    let tags = one_tag_per_commit(git::collect_commit_tags(dir)?, tag_prefix);
    let tag = tags.into_iter().find(|(oid, _)| *oid == commit);
    Ok(tag.map(|(_, name)| name))
}
