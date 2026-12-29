# Recipes

## Git aliases

Shorten common commands with git aliases:

```bash
git config --global alias.sc "std commit"
git config --global alias.sb "std bump"
git config --global alias.sl "std changelog"
git config --global alias.sk "std lint"
```

Then use:

```bash
git sc           # interactive commit
git sc -am "fix(auth): handle expired tokens"
git sk --range main..HEAD
git sl           # preview changelog
git sb           # bump + changelog + tag
```

## Semver workflow

Semver is the default scheme — no configuration needed.

Bump rules are inferred from conventional commits:

- `BREAKING CHANGE` or `!` suffix → **major**
- `feat` → **minor**
- `fix` / `perf` / `revert` → **patch**
- `docs` / `style` / `refactor` / `test` / `chore` / `ci` / `build` → **no bump**

This matches the Conventional Commits spec and isn't configurable.
If no commits warrant a bump but you still want a release (e.g. a
docs-only change), force the level explicitly:

```bash
git std bump               # auto-detect bump type
git std bump --dry-run     # preview without writing
git std bump --prerelease  # e.g. 2.0.0-rc.1
git std bump --release-as 3.0.0  # force a specific version
git std bump --release-as patch  # force a patch bump with no bump-worthy commits (monorepo: add -p <name>)
```

## Record a user-facing change committed as chore

A change can reach users even though it was committed as `chore`, `build` or
`ci`. For example, a runtime dependency update can fix a security issue. These
types do not trigger a bump, so `git std bump` reports nothing to release.

Record what users receive with an empty commit, then bump:

```bash
git std commit --allow-empty --type fix --scope deps -m "update libssl to 3.4.1"
git std bump
```

The empty commit adds a `fix` entry to the changelog and a patch bump. Plain
git works too:

```bash
git commit --allow-empty -m "fix(deps): update libssl to 3.4.1"
```

Use `deps` as the scope. If `git std --context` lists the allowed scopes and
`deps` is not one of them, use the scope of the package that shipped the change
instead.

An empty commit describes a change that is already in the history. It is never
used only to trigger a release. To release without a user-facing change, use
`git std bump --release-as patch`, with `-p <name>` in a monorepo.

In a monorepo, package versions are computed from path-filtered commits, so an
empty commit does not affect them. Only the root version sees it.

## Calver workflow

Set the scheme in `.git-std.toml`:

```toml
scheme = "calver"

[versioning]
calver_format = "YYYY.0M.PATCH"
```

Commit types are ignored — the version is derived from the
current date. The patch counter increments within the same
period and resets when the period changes.

```bash
# March 2026, first release of the month
git std bump          # → 2026.03.0

# March 2026, second release
git std bump          # → 2026.03.1

# April 2026, first release
git std bump          # → 2026.04.0
```

Common formats:

| Format             | Example       | Use case         |
| ------------------ | ------------- | ---------------- |
| `YYYY.MM.PATCH`    | `2026.3.0`    | Monthly releases |
| `YYYY.0M.PATCH`    | `2026.03.0`   | Zero-padded      |
| `YY.WW.PATCH`      | `26.12.0`     | Weekly releases  |
| `YYYY.MM.DD.PATCH` | `2026.3.18.0` | Daily releases   |

## Stable branch

Use `--stable` to create a patch-only maintenance branch
from the current version:

```bash
# On main at v2.3.0
git std bump --stable
```

This creates a `stable/v2.3` branch where only patch bumps
are allowed. Breaking changes are rejected unless `--force`
is used. In a monorepo, a package with `scheme = "calver"`
keeps its date-based versions.

```bash
# On stable/v2.3 — cherry-pick a fix, then:
git std bump          # → 2.3.1
git std bump          # → 2.3.2
```

`--stable` also releases the next major version on the original
branch. Add `--minor` to release the next minor version instead:

```bash
# On main at v2.3.0
git std bump --stable --minor  # main → 2.4.0 (instead of 3.0.0)
```

## Custom version files

By default, `git std bump` updates the version in files
such as `Cargo.toml`, `package.json` and `VERSION`. For
other files, add
`[[version_files]]` entries to `.git-std.toml`. Each entry
needs a file path and a regex whose first capture group
matches the version string.

**Plain text version file:**

```toml
[[version_files]]
path = "version.txt"
regex = '(.+)'
```

**Java (pom.xml):**

```toml
[[version_files]]
path = "pom.xml"
regex = '<version>([^<]+)</version>'
```

**Helm chart:**

```toml
[[version_files]]
path = "Chart.yaml"
regex = 'version:\s*(.+)'
```

**Python (pyproject.toml):**

```toml
[[version_files]]
path = "pyproject.toml"
regex = 'version\s*=\s*"([^"]+)"'
```

**Multiple files at once:**

```toml
[[version_files]]
path = "package.json"
regex = '"version":\s*"([^"]+)"'

[[version_files]]
path = "src/version.h"
regex = '#define\s+VERSION\s+"([^"]+)"'
```

**Glob pattern (many similar files):**

```toml
[[version_files]]
path = "skills/*/SKILL.md"
regex = 'version:\s*(\S+)'
```

A `path` containing `* ? [ {` is treated as a glob and expanded
against every matching file, sharing the same `regex`. See
[CONFIG.md](CONFIG.md#version_files) for details on glob syntax and
warning behavior.

These are updated alongside auto-detected files during
`git std bump`. Use `--dry-run` to preview which files
would be updated.

## Monorepo workflow

Enable per-package versioning for multi-package repositories:

```toml
monorepo = true
scheme = "semver"
scopes = "auto"

[versioning]
tag_template = "{name}@{version}"

# Optional — auto-discovered from workspace manifests if omitted
# [[packages]]
# name = "core"
# path = "crates/core"
```

Packages are auto-discovered from `Cargo.toml` workspace
members, `package.json` workspaces, or `deno.json` workspace.

### Bump all packages

```bash
git std bump                   # bumps all packages with changes
git std bump --dry-run         # preview what would change
```

### Bump specific packages

```bash
git std bump -p core           # bump only core
git std bump -p core -p cli    # bump core and cli
```

The `-p` flag skips dependency cascade — only the named
packages are bumped.

### Per-package scheme override

Mix versioning schemes in the same monorepo:

```toml
monorepo = true
scheme = "semver"              # default for all packages

[versioning]
tag_template = "{name}@{version}"
calver_format = "YYYY.0M.PATCH"

[[packages]]
name = "core"
path = "crates/core"

[[packages]]
name = "api"
path = "crates/api"
scheme = "calver"              # this package uses calver
```

### Per-package changelog config

Override changelog settings per package:

```toml
[[packages]]
name = "core"
path = "crates/core"

[packages.changelog]
hidden = ["chore"]             # show more commit types for core
```

Each package gets its own `CHANGELOG.md` in its root
directory (e.g. `crates/core/CHANGELOG.md`). The root
`CHANGELOG.md` includes all commits from all packages. A
package with `path = "."` has no changelog of its own.

## Git hooks

### Setting up hooks

```bash
git std init
```

This writes `.githooks/*.hooks` template files and shim
scripts, sets `core.hooksPath`, and prompts which hooks to
enable. It also writes `./bootstrap` and `.git-std.toml`, adds a
section to `README.md` and `AGENTS.md`, and stages these files.

If `.githooks/` already has a script of your own for a hook,
`init` keeps it and prints a warning. Move its commands to the
`.hooks` file of the hook, delete the script, and run
`git std init` again. `init` does not stage your edits of a
tracked `.hooks` file, so stage it too:

```bash
git add .githooks/pre-commit.hooks
```

### Hook types

| Hook                 | When it runs                     | Typical use                       |
| -------------------- | -------------------------------- | --------------------------------- |
| `pre-commit`         | Before a commit is created       | Lint, format, run fast tests      |
| `commit-msg`         | After the message is written     | Validate conventional commit      |
| `prepare-commit-msg` | Before the editor opens          | Pre-fill commit template          |
| `post-commit`        | After the commit is created      | Notifications, stats              |
| `pre-push`           | Before push sends data to remote | Full test suite, build validation |
| `post-merge`         | After a merge completes          | Reinstall deps, rebuild           |

### Command prefixes

Each `.hooks` file contains one command per line with a
prefix that controls behaviour:

| Prefix | Name     | Behaviour                           |
| ------ | -------- | ----------------------------------- |
| `!`    | check    | Run command, block on failure       |
| `~`    | fix      | Isolate staged files, run, re-stage |
| `?`    | advisory | Run command, never block            |

The `~` prefix safely isolates staged content, runs the
formatter, and re-stages the result.
In `pre-commit`, `$@` is populated with the list of staged
files, without deletions. A glob at the end of a line does
not filter this list.

### pre-commit: lint only

Check formatting and lint without modifying files. The
commit is blocked if any check fails.

`.githooks/pre-commit.hooks`:

```text
! cargo fmt --check
! cargo clippy --workspace -- -D warnings
```

Both commands check the files of the workspace in the work tree, also files and
edits that are not staged. They do not check a staged version that differs from
the work tree, or files outside the workspace, such as those of an excluded crate.

### pre-commit: auto-format

Automatically format staged files and re-stage the result.
With the `~` prefix, a command runs on the staged content of
the staged files. Unstaged edits of a staged file stay
unstaged after the hook. When the
formatter changes the lines that an unstaged edit touches, the
hook stops, restores your changes, and names a patch file that
holds the edit.

When a command changes a file outside the staged set and does not stage it, the
hook prints `warning: <file>: changed by a hook command but not staged`. When a
command stages a file that you did not stage, for example with `git add`, the
hook prints `warning: <file>: staged by a hook command`. In both cases, if the
command changed the file and its original content exists only in the hook's
stash, the hook saves it in `refs/git-std/backup` and prints the `git restore`
command that recovers it.

`.githooks/pre-commit.hooks`:

```text
~ cargo fmt
! cargo clippy --workspace -- -D warnings
? cargo test --workspace
```

This formats first, then lints (blocking), then runs tests
(advisory — never blocks the commit). `cargo fmt` is not limited to the staged
files: it also formats files that are not staged, and the hook re-stages only the
staged files. It does not format files outside the workspace, such as those of an
excluded crate.

### commit-msg: validate message

Reject commits that don't follow conventional commits.

`.githooks/commit-msg.hooks`:

```text
! git std lint --file {msg}
```

### pre-push: PR readiness check

Run the full validation suite before pushing. Catches
issues before CI does.

`.githooks/pre-push.hooks`:

```text
! cargo test --workspace
! cargo clippy --workspace -- -D warnings
! git std lint --range origin/main..HEAD
! [delete] ./scripts/check-ref-policy.sh
```

Deletion-only pushes skip the first three checks. The `[delete]` command also
runs for those pushes, which is useful for local ref policy checks. Normal and
mixed pushes run all four commands.

### Managing hooks

```bash
git std hook enable pre-push
git std hook disable post-commit
git std hook list              # see status of the git hooks
```

## Release management

See [release workflows](releases.md) for the preferred combined commit-and-tag
process and the supported prepare-then-tag process. Agents use `std-bump` for
both release preparation and finalizing an already merged release.
