use std::collections::HashSet;
use std::path::{Path, PathBuf};

use standard_changelog::{ChangelogConfig, RepoHost};

use crate::config::ProjectConfig;
use crate::git::{self, shallow::Shallow};
use crate::ui;

/// Options for the changelog subcommand.
pub struct ChangelogOptions {
    /// Regenerate the root changelog from the history.
    pub full: bool,
    /// Write to file. `None` = stdout, `Some(None)` = `CHANGELOG.md` in the root
    /// of the work tree or of the package, `Some(Some(path))` = `path`.
    pub write: Option<Option<String>>,
    /// Optional git revision range (e.g. `v1.0.0..v2.0.0`).
    pub range: Option<String>,
    /// Generate changelog for a specific package (monorepo only).
    pub package: Option<String>,
    /// Whether monorepo mode is enabled.
    pub monorepo: bool,
    /// Tag prefix for root tags.
    pub tag_prefix: String,
}

mod history;
mod package;
mod range;
mod releases;

use package::{run_full_monorepo, run_package_changelog};
use range::run_range;
pub(crate) use releases::build_tagged_release_from_commits;
use releases::{build_releases, build_unreleased};

const DEFAULT_FILE: &str = "CHANGELOG.md";

impl ChangelogOptions {
    /// The file to write and its name in messages. `None` = stdout.
    ///
    /// Not for the changelog of a package, whose path is relative to the package.
    fn output_file(&self) -> Option<(PathBuf, &str)> {
        Some(match self.write.as_ref()? {
            Some(path) => (PathBuf::from(path), path),
            None => {
                let root = git::workdir(Path::new(".")).unwrap_or_default();
                (root.join(DEFAULT_FILE), DEFAULT_FILE)
            }
        })
    }
}

/// Run the changelog subcommand. Returns the exit code.
pub fn run(
    project_config: &ProjectConfig,
    config: &ChangelogConfig,
    opts: &ChangelogOptions,
) -> i32 {
    let dir = std::path::Path::new(".");
    let host = git::detect_host(dir);

    // Per-package changelog mode.
    if let Some(ref pkg_name) = opts.package {
        if !opts.monorepo {
            ui::error("--package requires monorepo = true");
            return 1;
        }
        return run_package_changelog(dir, project_config, &host, opts, pkg_name);
    }

    // Full mode in monorepo also updates the changelogs of the packages.
    if opts.full && opts.monorepo {
        return run_full_monorepo(dir, project_config, config, &host, opts);
    }

    if let Some(ref range) = opts.range {
        run_range(dir, config, &host, opts, range)
    } else if opts.full {
        run_full(dir, config, &host, opts)
    } else {
        run_incremental(dir, config, &host, opts)
    }
}

/// Report a cut range before rendering or writing any section.
fn has_complete_history(
    history: &Shallow,
    dir: &Path,
    tip: &str,
    excluded: &[&str],
    tag: impl FnOnce() -> Option<String>,
) -> bool {
    report_history(history.is_complete(dir, tip, excluded, false, None), tag)
}

fn report_history(
    result: Result<bool, git::GitError>,
    tag: impl FnOnce() -> Option<String>,
) -> bool {
    use crate::cli::incomplete_history::{HINT, message};

    match result {
        Ok(true) => return true,
        Ok(false) => {
            ui::error(&message(tag().as_deref()));
            ui::hint(HINT);
        }
        Err(error) => ui::error(&error.to_string()),
    }
    false
}

/// Full regeneration: render all releases from git history.
fn run_full(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
) -> i32 {
    let tags = match releases::release_tags(dir, &opts.tag_prefix) {
        Ok(tags) => tags,
        Err(error) => {
            ui::error(&error.to_string());
            return 1;
        }
    };
    let ids: Vec<_> = tags.iter().map(|(id, _)| id.as_str()).collect();
    let complete =
        Shallow::read(dir).and_then(|history| history.is_full_history_complete(dir, &ids));
    if !report_history(complete, || None) {
        return 1;
    }
    let releases = match build_releases(dir, config, &tags, &ids) {
        Ok(r) => r,
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    if releases.is_empty() {
        ui::error("no releases found");
        return 1;
    }

    let output = standard_changelog::render(&releases, config, host);
    write_output(&output, opts)
}

/// Incremental: render only unreleased commits and prepend to existing file.
fn run_incremental(
    dir: &std::path::Path,
    config: &ChangelogConfig,
    host: &RepoHost,
    opts: &ChangelogOptions,
) -> i32 {
    if !report_history(
        Shallow::read(dir)
            .and_then(|history| history.is_complete(dir, "HEAD", &["--tags"], false, None)),
        || None,
    ) {
        return 1;
    }
    let release = match build_unreleased(dir, config, &opts.tag_prefix, &HashSet::new()) {
        Ok(Some(r)) => r,
        Ok(None) => {
            ui::print("no unreleased changes found");
            return 0;
        }
        Err(e) => {
            ui::error(&e.to_string());
            return 1;
        }
    };

    let Some((path, name)) = opts.output_file() else {
        let section = standard_changelog::render_version(&release, config, host);
        println!("# {}\n", config.title);
        print!("{section}");
        return 0;
    };

    let Some(existing) = existing_or_error(&path, name) else {
        return 1;
    };
    let output = standard_changelog::prepend_release(&existing, &release, config, host);
    write_output(&output, opts)
}

/// The content of the changelog in `path`, which is empty if the file does not
/// exist. Any other failure is an error, because the caller would replace a file
/// that it has not read.
pub(crate) fn existing_changelog(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        content => content,
    }
}

/// Like [`existing_changelog`], but reports an error with the `name` of the file.
fn existing_or_error(path: &std::path::Path, name: &str) -> Option<String> {
    existing_changelog(path)
        .map_err(|e| ui::error(&format!("cannot read {name}: {e}")))
        .ok()
}

/// Write output to stdout or file.
fn write_output(content: &str, opts: &ChangelogOptions) -> i32 {
    match opts.output_file() {
        None => {
            print!("{content}");
        }
        Some((path, name)) => {
            if let Err(e) = std::fs::write(path, content) {
                ui::error(&format!("cannot write {name}: {e}"));
                return 1;
            }
            ui::info(&format!("wrote {name}"));
        }
    }
    0
}
