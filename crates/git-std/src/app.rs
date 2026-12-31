use clap::{Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

/// Output format for subcommands that support structured output.
#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
pub enum OutputFormat {
    /// Human-readable text (default).
    Text,
    /// Machine-readable JSON.
    Json,
}

/// Output format for commit diagnostics.
#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
pub enum LintOutputFormat {
    /// Human-readable text (default).
    Text,
    /// Versioned git-std JSON.
    Json,
    /// SARIF 2.1.0 JSON.
    Sarif,
}

/// When to enable coloured output.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ColorWhen {
    /// Colour if stdout is a TTY.
    Auto,
    /// Always use colour.
    Always,
    /// Never use colour.
    Never,
}

/// Standard git workflow — commits, versioning, hooks.
#[derive(Parser)]
#[command(name = "git-std", about, version)]
pub struct Cli {
    /// When to use coloured output.
    #[arg(long, global = true, default_value = "auto")]
    pub color: ColorWhen,

    /// Generate shell completion scripts and print to stdout.
    #[arg(long, value_name = "SHELL")]
    pub completions: Option<Shell>,

    /// Dump project context as Markdown for agent consumption.
    #[arg(long)]
    pub context: bool,

    /// Update git-std to the latest release.
    #[arg(long)]
    pub update: bool,

    /// Output format for --context.
    #[arg(long, default_value = "text")]
    pub format: OutputFormat,

    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Available subcommands.
#[derive(Subcommand)]
pub enum Command {
    /// Interactive conventional commit builder.
    Commit {
        /// Commit type (e.g. feat, fix, chore).
        #[arg(long = "type")]
        commit_type: Option<String>,
        /// Commit scope.
        #[arg(long)]
        scope: Option<String>,
        /// Commit description (subject line). Skips all prompts when combined with --type.
        #[arg(short = 'm', long)]
        message: Option<String>,
        /// Commit body paragraph (extended description).
        #[arg(short = 'b', long)]
        body: Option<String>,
        /// Breaking change description.
        #[arg(long)]
        breaking: Option<String>,
        /// Print the formatted message without committing.
        #[arg(long)]
        dry_run: bool,
        /// Amend the previous commit instead of creating a new one.
        #[arg(long)]
        amend: bool,
        /// Allow a commit with no staged changes (records a change already in history).
        #[arg(long)]
        allow_empty: bool,
        /// GPG-sign the commit.
        #[arg(short = 'S', long)]
        sign: bool,
        /// Stage all tracked modified files before committing.
        #[arg(short = 'a', long)]
        all: bool,
        /// Add a trailer footer to the commit message (repeatable).
        #[arg(long)]
        footer: Vec<String>,
        /// Add a `Signed-off-by` trailer using git user.name and user.email.
        #[arg(short = 's', long)]
        signoff: bool,
    },
    /// Validate commit messages.
    Lint {
        /// Commit message to validate (inline), or `-` to read it from standard input.
        message: Option<String>,
        /// Read commit message from a file (strips `#` comment lines).
        #[arg(long, short, conflicts_with = "message", conflicts_with = "range")]
        file: Option<std::path::PathBuf>,
        /// Validate all commits in a git revision range.
        #[arg(long, short, conflicts_with = "message", conflicts_with = "file")]
        range: Option<String>,
        /// Reject unknown types and scopes and require a scope when scopes
        /// are resolved.
        #[arg(long)]
        strict: bool,
        /// Output format.
        #[arg(long, default_value = "text")]
        format: LintOutputFormat,
    },
    /// Version bump, changelog, commit, and tag.
    Bump {
        /// Print the full plan without writing anything.
        #[arg(long)]
        dry_run: bool,
        /// Bump as pre-release (e.g. `2.0.0-rc.1`). Uses default tag from config
        /// if no value given. Not with --release-as, --first-release or --stable.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        prerelease: Option<String>,
        /// Force a specific version, or "patch"/"minor"/"major" to force that
        /// bump level even with no bump-worthy commits (e.g. a docs-only
        /// release). In a monorepo, accepts only a level, together with --package.
        /// The patch scheme accepts only "patch".
        /// Not with --prerelease or --stable.
        #[arg(long)]
        release_as: Option<String>,
        /// Use current version for initial changelog (no bump). The calver scheme
        /// uses the current date instead. Not with --prerelease or --stable.
        #[arg(long)]
        first_release: bool,
        /// Confirm an intentional 0.x → 1.0 promotion (API-stability commitment).
        /// Required whenever a bump would cross from major 0 to major 1+.
        #[arg(long)]
        first_major_release: bool,
        /// Skip tag creation.
        #[arg(long)]
        no_tag: bool,
        /// Update files only, no commit or tag.
        #[arg(long)]
        no_commit: bool,
        /// Skip changelog generation.
        #[arg(long)]
        skip_changelog: bool,
        /// GPG-sign the release commit and annotated tag.
        #[arg(short = 'S', long)]
        sign: bool,
        /// Allow breaking changes in patch-only scheme.
        #[arg(long)]
        force: bool,
        /// Create a stable branch for patch-only releases. Optionally specify a custom branch name.
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        stable: Option<String>,
        /// Use minor bump (instead of major) when advancing main after --stable.
        /// Needs --stable.
        #[arg(long)]
        minor: bool,
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
        /// Filter bump to specific package(s) (monorepo only).
        #[arg(short = 'p', long = "package")]
        packages: Vec<String>,
        /// Push commit and tags to remote after release. Optionally specify a remote name (default: origin).
        /// The push is atomic: the remote gets all of them or nothing, and must support atomic pushes.
        /// Skipped (with a warning) when --no-commit or --no-tag is set.
        #[arg(long, num_args = 0..=1, default_missing_value = "origin", value_name = "REMOTE")]
        push: Option<String>,
        /// Skip branch confirmation prompt (also: GIT_STD_YES=1).
        #[arg(short = 'y', long)]
        yes: bool,
        /// Apply only when current inputs reproduce this dry-run plan ID.
        #[arg(long, value_name = "PLAN_ID", conflicts_with = "dry_run")]
        expect_plan: Option<String>,
    },
    /// Tag an existing release commit without another version bump.
    Tag {
        /// Release commit to tag (resolved once to its full object ID).
        commit: String,
        /// Validate and print the plan without creating refs.
        #[arg(long)]
        dry_run: bool,
        /// Select one released package (repeatable).
        #[arg(short = 'p', long = "package")]
        packages: Vec<String>,
        /// Release branch containing the commit.
        #[arg(long)]
        branch: Option<String>,
        /// Create signed annotated tags.
        #[arg(short = 'S', long)]
        sign: bool,
        /// Publish the planned tags to this configured remote.
        #[arg(long, value_name = "REMOTE")]
        push: Option<String>,
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
    },
    /// Generate a changelog (incremental by default, --full to regenerate).
    Changelog {
        /// Regenerate the root changelog from the history. In monorepo mode, the
        /// changelog of each package in its own directory only gets its unreleased
        /// section.
        #[arg(long)]
        full: bool,
        /// Write to file instead of stdout. Optionally specify a path (default:
        /// CHANGELOG.md in the root of the work tree, or in the package).
        #[arg(short = 'w', long, num_args = 0..=1)]
        write: Option<Option<String>>,
        /// Git revision range (e.g. `v1.0.0..v2.0.0`).
        #[arg(long, conflicts_with = "full")]
        range: Option<String>,
        /// Generate changelog for a specific package (monorepo only).
        #[arg(short = 'p', long = "package", conflicts_with_all = ["full", "range"])]
        package: Option<String>,
    },
    /// Post-clone environment setup.
    Bootstrap {
        /// Print what would be done without executing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Configure Git LFS for a repository with managed hooks.
    Lfs {
        #[command(subcommand)]
        subcommand: LfsCommand,
    },
    /// Scaffold hooks, bootstrap script, and README section in one step.
    Init {
        /// Overwrite existing files and hook scripts.
        #[arg(long)]
        force: bool,
        /// Only create a missing .git-std.toml; keep hooks and scripts.
        #[arg(long)]
        refresh: bool,
    },
    /// Git hooks management.
    ///
    /// Git hooks (triggered by git):
    ///
    ///   pre-commit          runs before a commit is created
    ///   commit-msg          validates the commit message ($1 = message file)
    ///   pre-push            runs before pushing to a remote
    ///   post-commit         runs after a commit is created (informational)
    ///   prepare-commit-msg  runs before the commit message editor opens
    ///   post-merge          runs after a successful merge or pull
    ///
    /// Bootstrap hook (triggered by `git std bootstrap`):
    ///
    ///   bootstrap           runs after built-in post-clone checks
    ///
    /// Bump lifecycle hooks (triggered by `git std bump`):
    ///
    ///   pre-bump            gate before version files change — abort to cancel
    ///   post-version        runs after version files are updated ($1 = new version)
    ///                       (monorepo: $1 = root version, or empty if it is unchanged)
    ///   post-changelog      runs after CHANGELOG.md is written
    ///   post-bump           runs after the release commit (use for publish, notify)
    ///
    /// pre-bump runs after the new version is computed, before version files
    /// change. With --stable, the stable branch and its configuration commit
    /// already exist, and they stay if the hook fails.
    /// post-bump runs after the release commit, and after the tag and the push
    /// when the bump makes them (not with --no-commit or --dry-run). A command
    /// that publishes a release must check for the tag itself.
    ///
    /// During a bump, a pattern at the end of a line is an argument of the
    /// command (`chmod +x bin/*`), not a glob that decides whether it runs. If
    /// no file matches, the command fails; quote the pattern to pass it unchanged.
    ///
    /// Hook commands are defined in `.githooks/<hook>.hooks` — one command per
    /// line. Each line may start with an optional execution-mode prefix:
    ///
    ///   !  required   — run the command; abort the hook on non-zero exit
    ///   ~  fix        — run on staged content, re-stage result, keep unstaged edits
    ///   ?  advisory   — run the command; warn on failure, never abort
    ///
    /// Lines without a prefix use the hook's default mode: pre-push, commit-msg
    /// and, during `git std bump`, the bump lifecycle hooks stop at the first
    /// failure. All other hooks run every command and then fail if one of them
    /// failed.
    ///
    /// For pre-push, `[delete]` may follow the optional prefix. It marks a
    /// command that also runs during deletion-only pushes.
    ///
    /// A glob pattern at the end of a line decides whether the command runs. If
    /// no file matches, the command is skipped without a message.
    /// Pre-commit commands receive all staged files except deletions in $@,
    /// including files that do not match the glob. Other hooks receive Git's
    /// original arguments; for pre-push, $1 is the remote name, $2 is the remote
    /// URL, and ref updates are provided on stdin:
    ///
    ///   ~ cargo fmt   *.rs
    ///   ! cargo clippy
    ///
    /// Examples (.githooks/pre-commit.hooks):
    ///
    ///   ~ cargo fmt
    ///   ~ npx prettier --write --ignore-unknown --no-error-on-unmatched-pattern -- "$@"   *.{js,ts,json}
    ///   ! cargo clippy --workspace -- -D warnings
    ///
    /// cargo fmt is not limited to the staged files: it also formats files that are
    /// not staged, and the hook re-stages only the staged files. It does not format
    /// files outside the workspace, such as those of an excluded crate. Prettier gets
    /// every staged file and formats each one that it knows, such as Markdown,
    /// also outside the glob.
    ///
    /// Examples (.githooks/pre-push.hooks):
    ///
    ///   ! cargo test --workspace
    ///   ! npx markdownlint-cli "**/*.md"
    ///   ! [delete] ./scripts/check-ref-policy.sh
    ///
    /// Examples (.githooks/commit-msg.hooks):
    ///
    ///   ! git std lint --file {msg}
    #[command(verbatim_doc_comment, about = "Git hooks management")]
    Hook {
        #[command(subcommand)]
        subcommand: HookCommand,
    },
    /// Run health checks on the local git-std setup.
    Doctor {
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
    },
    /// Inspect stable rule and diagnostic definitions.
    Registry {
        /// Output format.
        #[arg(long, default_value = "json")]
        format: OutputFormat,
    },
    /// Query the current project version.
    Version {
        /// Print cargo-style describe: version with distance + hash + dirty flag.
        #[arg(long)]
        describe: bool,
        /// Print the next version, as `git std bump` plans it: from the conventional
        /// commits since the last tag, the next patch version with `scheme = "patch"`,
        /// or from the date of today with `scheme = "calver"`.
        /// Stops with the message of `git std bump` in some states in which the bump
        /// stops: a fault of the configuration or of a version file, or a tag of
        /// this version that exists, is invalid or differs only in letter case
        /// from an existing tag, or whose directory below refs/tags has another
        /// letter case, on a file system that ignores letter case.
        /// The usage guide lists these states.
        /// In text mode, a tag is optional unless you add `--describe` or `--code`.
        #[arg(long)]
        next: bool,
        /// Print the bump label: major, minor or patch; calver with
        /// `scheme = "calver"`; none if there is no release to make.
        /// Stops where `--next` stops.
        /// In text mode, a tag is optional unless you add `--describe` or `--code`.
        #[arg(long)]
        label: bool,
        /// Print the version code integer.
        #[arg(long)]
        code: bool,
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
    },
}

/// Git LFS setup commands.
#[derive(Subcommand)]
pub enum LfsCommand {
    /// Configure local filters and the managed pre-push hook.
    Install,
}

/// Hook subcommands.
#[derive(Subcommand)]
pub enum HookCommand {
    /// Execute all commands in a hook file.
    ///
    /// Unlike a bump, it does not stop a lifecycle hook at a failing command
    /// without a prefix; a failing `!` or `~` command still stops it. It also
    /// reads a pattern at the end of a line as a filter, which a bump passes to
    /// the command.
    Run {
        /// Hook name (e.g. pre-commit, commit-msg, pre-push).
        hook: String,
        /// Arguments passed through to hook commands (after `--`).
        #[arg(last = true)]
        args: Vec<String>,
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
    },
    /// Display the git hooks and their commands.
    List {
        /// Output format.
        #[arg(long, default_value = "text")]
        format: OutputFormat,
    },
    /// Enable a hook (activate its shim). Does not change a script that is not a shim.
    Enable {
        /// Hook name (e.g. pre-commit, commit-msg).
        hook: String,
    },
    /// Disable a hook (deactivate its shim). Does not change a script that is not a shim.
    Disable {
        /// Hook name (e.g. pre-commit, commit-msg).
        hook: String,
    },
}
