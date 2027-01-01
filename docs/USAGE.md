# Commands

```bash
git std <command> [options]
```

## Global Flags

| Flag                    | Description                          |
| ----------------------- | ------------------------------------ |
| `--help` / `-h`         | Print help                           |
| `--version` / `-V`      | Print version                        |
| `--color <when>`        | `auto` (default), `always`, `never`  |
| `--completions <shell>` | Generate shell completions to stdout |
| `--update`              | Update git-std to the latest release |

`--color` and `--help` can also stand after a command. The other options count
only before it: `git std lint --version` is a usage error with exit code `2`. A
text after `--` is never an option, so `git std lint -- "$TITLE"` also checks a
title such as `--version`.

## `git std lint`

Validate commit messages against the
[Conventional Commits][conv-commits] specification.

**Input modes:**

```bash
git std lint "feat: add login"                    # inline message
git std lint --file .git/COMMIT_EDITMSG           # from file (strips # comments)
git std lint --range main..HEAD                   # all commits in a range
echo "feat: add login" | git std lint -           # from standard input
```

`-` reads the whole of standard input and validates it like an inline message:
`#` lines are not removed, and trailing newlines are removed. It exits `2`
without waiting when standard input is a terminal, and when the input cannot be
read or is not valid UTF-8.

**Flags:**

| Flag              | Description                                         |
| ----------------- | --------------------------------------------------- |
| `--file <path>`   | Read message from file                              |
| `--range <range>` | Validate all commits in a git revision range        |
| `--strict`        | Enforce resolved types and scopes                   |
| `--format <fmt>`  | Output format: `text` (default), `json`, or `sarif` |

**Exit codes:** `0` = valid, `1` = invalid, or an empty `--range` whose
inverse direction has commits, `2` = I/O or usage error, also a `.git-std.toml`
that cannot be used.

An empty `--range` exits `0` — nothing to lint is not a failure. A range git
cannot resolve exits `2`. An empty range that does not end at the current
checkout, and whose inverse direction has commits, exits `1` with a hint naming
the inverse range, rather than passing silently. `<base>..HEAD` always exits
`0` when empty, so the gate stays green on a checkout that is behind its base.

With `--format json`, both empty cases write `[]` to stdout and the exit code
carries the verdict, so a machine consumer always has an array to parse.

**Examples:**

```bash
# Validate a single message
git std lint "feat(auth): add OAuth2 PKCE flow"

# Validate all commits on a branch
git std lint --range main..HEAD

# Strict mode — reject unknown types and scopes
git std lint --strict --range main..HEAD

# As a commit-msg hook
git std lint --file "$1"

# SARIF 2.1.0 with stable rule IDs
git std lint "feat: add login" --format sarif
```

## `git std commit`

Interactive conventional commit builder. Prompts for type,
scope, description, body, and breaking change, then runs
`git commit`.

**Flags:**

| Flag               | Description                          |
| ------------------ | ------------------------------------ |
| `--type <type>`    | Pre-fill type, skip prompt           |
| `--scope <scope>`  | Pre-fill scope, skip prompt          |
| `--message <msg>`  | Non-interactive mode                 |
| `--body <text>`    | Commit body paragraph                |
| `--breaking <msg>` | Add `BREAKING CHANGE` footer         |
| `--footer <text>`  | Add a trailer footer (repeatable)    |
| `--signoff` / `-s` | Add `Signed-off-by` trailer          |
| `--dry-run`        | Print message without committing     |
| `--amend`          | Pass `--amend` to `git commit`       |
| `--allow-empty`    | Pass `--allow-empty` to `git commit` |
| `--sign` / `-S`    | GPG-sign the commit                  |
| `--all` / `-a`     | Stage tracked changes                |

**Exit codes:** `0` = committed, `1` = validation/git error or a `.git-std.toml`
that cannot be used, `2` = usage error.

## `git std bump`

In a shallow clone, the bump stops with exit code `1` and
`GITSTD-HISTORY-INCOMPLETE` before any change, also with `--dry-run`, if the
commits since the release tag (all commits without a tag) are not complete.
In a monorepo, the bump checks the root and every selected package,
including packages with nothing to release.
The command can stop although all commits since the tag are present, for
example when the tag was fetched alone or a merged branch starts before the
tag. A linear history that is cut at or below the tag commit is accepted.

A mutating bump requires a clean working tree and index, including no untracked
non-ignored files. Commit or remove pending changes first. This also applies to
`--no-commit`; `--dry-run` remains available on dirty checkouts. Dirty input fails
before hooks or release writes (`GITSTD-BUMP-DIRTY`, exit 1 in JSON mode).
The check overrides hidden-untracked and submodule-ignore settings, but Git index
flags such as `assume-unchanged` can still hide tracked edits. Clear those flags
before relying on the clean-state check.
A `.git-std.toml` that cannot be used is checked first: the bump then ends with
exit code `2` (`GITSTD-IO-READ` in JSON mode), also if the same edit made the
tree dirty. For a bump, also with `--dry-run`, a file with a key that git-std
does not know cannot be used.

Git-std stages its managed version files, synced lock files, and changelog.
It also stages changed tracked `package-lock.json` and `npm-shrinkwrap.json`
files, even if synchronization failed. It does not stage an untracked file
that Git ignores: such a version file or
changelog is updated, and such a lock file is synced, but the release commit
does not contain them. A `VERSION` file that Git ignores is updated only by an
entry in `version_files`.
Lifecycle hooks must explicitly stage other release outputs with `git add` or
`git rm`. The release commit includes the resulting index, including hook-staged
additions, modifications, and deletions. Other unstaged extra outputs are
left out. After the release commit, each tracked file with unstaged changes
gets a warning.
`post-bump` runs after the release commit and cannot add files to it.

With `--no-commit`, release finalization skips staging, committing, and tagging;
any staging done by hooks remains. Stable-branch setup still creates its separate
configuration commit. Failures preserve files and staged changes for inspection,
so restore a clean state before retrying. Hook effects remain opaque in previews.

Calculate the next version from conventional commits,
update version files, generate changelog, commit, and tag.

Without a release tag, the bump starts from the version in the version files and
uses all commits. If a project has earlier releases, tag the commit of the
current version first, such as `v3.0.0`. With calver, the version files do not
count.

**Flags:**

| Flag                    | Description                                                                                                                                                                                          |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `--dry-run`             | Print plan without writing                                                                                                                                                                           |
| `--prerelease [tag]`    | Bump as pre-release (e.g. `2.0.0-rc.1`). The calver and patch schemes reject this flag with exit code `2`. Not with `--release-as`, `--first-release` or `--stable`                                  |
| `--release-as <ver>`    | Force a specific version, or `patch`/`minor`/`major` to force that bump level (e.g. when no bump-worthy commits exist). The patch scheme accepts only `patch`. Not with `--prerelease` or `--stable` |
| `--first-release`       | Initial changelog, no bump. The calver scheme uses the current date instead. Not with `--prerelease` or `--stable`                                                                                   |
| `--first-major-release` | Confirm an intentional 0.x → 1.0 promotion (required whenever a bump would cross that boundary)                                                                                                      |
| `--no-tag`              | Skip tag creation                                                                                                                                                                                    |
| `--no-commit`           | Update files only                                                                                                                                                                                    |
| `--sign` / `-S`         | GPG-sign commit and tag                                                                                                                                                                              |
| `--skip-changelog`      | Bump without changelog                                                                                                                                                                               |
| `--force`               | Allow breaking changes in patch-only scheme                                                                                                                                                          |
| `--stable [branch]`     | Create a stable branch for patch-only releases                                                                                                                                                       |
| `--minor`               | Use minor bump (instead of major) when advancing main after stable. Needs `--stable`                                                                                                                 |
| `--format <fmt>`        | Output format: `text` (default) or `json`                                                                                                                                                            |
| `--package <name>`      | Filter bump to specific package(s) (monorepo only, repeatable)                                                                                                                                       |
| `--push [remote]`       | Push commit and tags atomically after release (default remote: `origin`)                                                                                                                             |
| `--yes` / `-y`          | Skip branch confirmation prompt                                                                                                                                                                      |
| `--expect-plan <id>`    | Apply only if current inputs reproduce a prior dry-run plan ID                                                                                                                                       |

An option that cannot be used with another one stops the bump with exit code
`2` before any change, if no other check stops it first. `--release-as` takes
priority over `--first-release`.
For a prerelease of an exact version, give the full version:
`git std bump --release-as 2.0.0-rc.1`.

With `--first-release` and without `--release-as`, the semver and patch
schemes release the current version. The calver scheme computes the version
from the current date without using the previous release version.

Without `--push`, a bump that creates a release tag prints the command that
pushes the branch and the release tags (only in text output, and in a dry run
only with `--stable`). `--stable` needs a checked-out branch, and prints the
command that pushes the new branch. `--push` ends with exit code `2` before any
change if the Git setting `push.recurseSubmodules` is `only`, because Git then
does not push the release. After a failed push, the text output prints the
command that pushes the branch and the release tags. It prints none if the remote
already has one of the tags, or if the remote branch has other commits: a rebase
leaves the release tag on the old commit, so make the release again on top of
them.

**Exit codes:** `0` = success, `1` = refused by a check, or failed lifecycle
hook (`2` with `--format json`), `2` = any other error. With `--stable`, most
errors before the version bump of the original branch give `1`. A
`.git-std.toml` that cannot be used gives `2`, also with `--stable`.

For a guarded single-version apply (`monorepo = false`):

```bash
plan_id="$(git std bump --dry-run --format json | jq -r .plan_id)"
git std bump --expect-plan "$plan_id" --format json --yes
```

### Monorepo bump

When `monorepo = true`, each package is versioned
independently based on commits touching its path.

```bash
# Bump all packages with changes
git std bump

# Preview monorepo bump
git std bump --dry-run

# Bump specific package(s)
git std bump -p core
git std bump -p core -p cli

# JSON output for CI
git std bump --dry-run --format json
```

Dependency cascade: when package A bumps and package B
depends on A, B gets at least a patch bump. Use `-p` to
skip cascade and bump only the named packages.

`--release-as patch|minor|major` needs `-p` and sets the level of the named
packages. The root version still follows its own commits. Each named package
needs a release tag and must not use calver. A package with `scheme = "patch"`
accepts only `patch`.

`--expect-plan` stops the bump with an error. Without `--stable`, the options
`--release-as <version>`, `--prerelease`, `--first-release` and
`--first-major-release` do so too. With `--stable`, the options
`--release-as`, `--prerelease` and `--first-release` do so too.

The lifecycle hooks run once for the whole bump. `post-version` receives the root
version as `$1`, or no argument when only packages get a new version.

## `git std changelog`

Reference footers (`Refs`, `Closes`, `Fixes`, `Resolves`) contribute only a leading
list of references. Supported values are local issue numbers (`#123` or `123`),
qualified repository references (`owner/repo#123`), HTTP(S) URLs, and external
tracker IDs such as `PROJ-123`. Commas or whitespace separate references;
continuation lines are accepted until a blank line or non-reference prose.
Pasted commit bodies after that boundary are not copied into changelog entries.
An entry lists each reference once, in the order of its first occurrence. An issue
that a commit both closes and references is listed only as closed.
Qualified repository references remain plain text and never become local links.
External tracker IDs continue to use the configured `bug_url` template.
In commit descriptions, issue numbers inside URL fragments remain unchanged;
local issue references after completed Markdown links still become local links.

Identical breaking notes appear once per release, in first occurrence order.
Equality uses the exact parsed text: case, punctuation, and internal whitespace
remain significant. Multiline notes and their paragraphs are preserved. These
rules apply both to `changelog` and the changelog generated by `bump`; conventional
commit footer parsing is unchanged.

Generate or update the changelog from git history.

In a shallow clone, `git std changelog` stops with exit code `1` before
printing or writing if the requested history is incomplete. `--package`
checks the range since the package tag. `--range` with `--write` also checks
unreleased commits when it rebuilds a generated "Unreleased" section.
The command can stop although all commits since the tag are present, for
example when the tag was fetched alone or a merged branch starts before the
tag. A linear history that is cut at or below the tag commit is accepted.
`--full` needs the whole history of `HEAD` and of each tag that gets a
section.

**Flags:**

| Flag                     | Description                                                |
| ------------------------ | ---------------------------------------------------------- |
| `--full`                 | Regenerate the root changelog                              |
| `--range <range>`        | Generate for a tag range (e.g. `v1..v2`)                   |
| `-w`, `--write [path]`   | Write to file (default: CHANGELOG.md)                      |
| `-p`, `--package <name>` | Generate the changelog of one package (only in a monorepo) |

Output goes to stdout by default. Pass `-w` / `--write` to
write to `CHANGELOG.md` in the root of the work tree, or in
the package with `--package`, or `-w <path>` for a custom path.
A new section goes directly below the title and replaces the
"Unreleased" sections that git-std wrote at the top. With `--range`, it writes
them again, without the commits of the range.
`--full` regenerates the root changelog from the history. In monorepo mode, the
changelog of each package in its own directory only gets its unreleased section.
With `--package`, the command writes the unreleased changes of the package.

`--full`, `--range` and `--package` are mutually exclusive. Without
them, generates an incremental changelog from the commits
that no tag contains.

A `--range` has the form `A..B`. An omitted `A` or `B` is `HEAD`. If it ends at
a commit with a tag and contains at least one commit, it renders a section for
that tag from the commits in the range. If `A` is a commit with a tag too, the
section has a compare link, and the maintenance line when no commit is visible.
Any other range, and an empty one, prints "no conventional commits found" when
nothing is visible. With `-w`, a release that has a section in the file already
is an error.

**Exit codes:** `0` = success, also when there is nothing new to write, `1` =
error, for example `--full` in a repository without a release or a visible
change, or a `.git-std.toml` that cannot be used, `2` = usage error, for example
`--range` together with `--full`. An empty range that does not end at the
checked-out commit, and whose inverse direction has commits, exits `1` with a
hint naming the inverse range, as with `git std lint --range`. A range that Git
cannot resolve exits `1` here, but `2` with `git std lint`.

## `git std init`

Scaffold hooks, bootstrap script, and README section in one step.
Consolidates hook setup and bootstrap scaffolding for maintainers.

```bash
git std init              # scaffold everything interactively
git std init --force      # overwrite existing files and hook scripts
git std init --refresh    # only create a missing .git-std.toml
```

**What it does:**

1. Creates `.githooks/` directory.
2. Sets `core.hooksPath` to `.githooks`.
3. Writes `.hooks` templates (`pre-commit`, `commit-msg`, `pre-push`, etc.).
4. Prompts which hooks to enable, writes shims. A hook script that is not a
   git-std shim stays as it is, and a warning names it. With `--force`, it is
   replaced, also if Git does not track it.
5. Generates `./bootstrap` script.
6. Generates `.githooks/bootstrap.hooks`.
7. Creates `.git-std.toml` with taplo schema directive. An existing file
   stays as it is, except with `--force`, which replaces it. Without `--force`,
   and with `--refresh`, a file that cannot be read as UTF-8 text stops `init`
   before it changes anything.
8. Appends post-clone section to `README.md` and `AGENTS.md` (if found under
   exactly these names, and not a link).
9. Stages the files that this run created, changed or removed, and in each run a
   `.git-std.toml` that is untracked and not ignored. With the active shim of a
   hook, it stages also the `.hooks` file of this hook if that file is untracked
   and not ignored. It does not stage your other edits in `.githooks/` or in an
   unchanged document.

`init` does not write a file through a link. Without `--force`, a link stays as
it is. With `--force`, a link in the place of a hook script, a `.hooks` file,
`./bootstrap` or `.git-std.toml` is replaced with a regular file, and its target
does not change. `README.md`, `AGENTS.md` and the directory `.githooks` stay
links also with `--force`. If the `.hooks` file of an active shim cannot be
read, for example because it is a link without a target, a warning names it: the
hook fails until the file can be read.

A file that Git ignores is written, named and not staged. If a step fails, the
files that `init` changed before are staged, and the exit code is `1`. If
`git add` fails, `init` prints `cannot stage files` and the commands that stage
them, and exits with `1`. The files stay written. Correct the cause and run
these commands: a second `init` does not stage the files that it leaves
unchanged.

If LFS rules are detected during interactive setup, `init` offers to configure
Git LFS and add its pre-push command. Non-interactive setup leaves LFS disabled;
run `git std lfs install` explicitly after init when needed.

To install AI agent skills for `git std`, use
[`upskill`](https://github.com/driftsys/upskill) (`upskill add
driftsys/git-std`) — `init` does not scaffold skills.

**Flags:**

| Flag        | Description                                                   |
| ----------- | ------------------------------------------------------------- |
| `--force`   | Overwrite existing files and hook scripts                     |
| `--refresh` | Only create a missing `.git-std.toml`; keep hooks and scripts |

**Exit codes:** `0` = success, `1` = error.

## `git std lfs install`

Configure Git LFS for a repository already managed by `git std init`:

```bash
git std lfs install
```

This explicit maintainer command runs `git lfs install --local --skip-repo`,
adds `! [delete] git lfs pre-push "$@"` to `.githooks/pre-push.hooks` once,
and enables the managed pre-push hook. It works even when the current checkout
has no LFS rule. Other pre-push commands stay in place. Commit the changed hook
file and shim so contributors receive the integration.

To disable LFS uploads while keeping other pre-push checks, comment out the
LFS line. Running `git std lfs install` again restores it. To disable all
pre-push commands, use `git std hook disable pre-push`. Bootstrap does not
change these choices. A custom pre-push shell hook, or one that is a link, needs
manual integration; the installer will not replace it.
`GIT_STD_SKIP_HOOKS=1` bypasses all managed hook commands, including LFS upload.

## `git std hook`

Manage git hooks defined in `.githooks/*.hooks` files.

```bash
git std hook run <hook>       # execute a hook manually
git std hook list             # display configured hooks
git std hook enable <hook>    # activate a hook (rename the .off shim)
git std hook disable <hook>   # deactivate a hook (rename the shim to .off)
```

**Subcommands:**

| Subcommand       | Description                            |
| ---------------- | -------------------------------------- |
| `run <hook>`     | Execute a hook manually                |
| `list`           | Display the git hooks with their state |
| `enable <hook>`  | Activate a disabled hook               |
| `disable <hook>` | Deactivate an enabled hook             |

`enable` and `disable` change only a git-std shim. If the hook file that the
command has to change is your own script or a link, they exit with `1` and leave
it as it is: rename it by hand. `enable` also corrects a shim with an outdated
command, Windows line ends or no execute permission (the new mode is `755`). It
keeps your `#!` line and your comments. `git std init` writes a new shim, so it
does not keep them.

`list` and `doctor` show `custom script` for your own script if its text has a
call of `git std hook run <hook>`, and `custom script, no git-std call` if not.
git-std reads only the text. It does not find out whether your script reaches
the call, and it does not find a call in another file that your script starts,
in another language, or through a variable for the program. For
`custom script, no git-std call`, if the commands of `<hook>.hooks` do not run,
add `git std hook run <hook> -- "$@"` to your script, or remove the commands
from `<hook>.hooks`. If your script already runs them in such a way, do not add
the call, because the commands would run twice: add the comment
`# git std hook run <hook>` at the end of the line that leads to the call. A
script for several hooks can use `"$(basename "$0")"` as the name.

`Windows line ends` means that the hook usually fails on Linux and macOS, for
example because `core.autocrlf` changed the file at the checkout.
`git std hook enable <hook>` corrects a shim until the next checkout. To keep LF
line ends, add `.githooks/* text eol=lf` to `.gitattributes`.

**Known hook types:** `pre-commit`, `commit-msg`, `pre-push`,
`post-commit`, `prepare-commit-msg`, `post-merge`.

The `bootstrap` hook and the bump lifecycle hooks (`pre-bump`, `post-version`,
`post-changelog`, `post-bump`) have no shim. `git std bootstrap` runs the first
one, and a bump runs the others, when the `.hooks` file exists. `--dry-run` skips
all bump hooks, `--no-commit` skips `post-bump`, and `--skip-changelog` skips
`post-changelog`. `list` leaves these hooks out, and `enable` and `disable` exit
`1` for them.

For `pre-push`, commands skip pushes that contain only ref deletions. Add
`[delete]` after the optional failure prefix when a command must also run for
those pushes:

```text
! cargo test --workspace
! [delete] ./scripts/check-ref-policy.sh
```

Normal and mixed pushes run every command. Each executed command receives the
remote name as `$1`, the remote URL as `$2`, and both values through `$@`.
Each command also receives an independent copy of the complete pre-push ref
update list on standard input.

**Flags (run and list):**

| Flag             | Description                             |
| ---------------- | --------------------------------------- |
| `--format <fmt>` | Output format: `text` (default), `json` |

## `git std bootstrap`

Post-clone environment setup. Detects convention files and
configures the local environment.

```bash
git std bootstrap              # run built-in checks + bootstrap.hooks
git std bootstrap --dry-run    # print what would be done
```

**Built-in checks:**

| Convention file          | Action                                                   |
| ------------------------ | -------------------------------------------------------- |
| `.githooks/`             | `git config core.hooksPath .githooks`                    |
| `.gitattributes`         | Local LFS filters + `git lfs pull` (if `filter=lfs`)     |
| `.git-blame-ignore-revs` | `git config blame.ignoreRevsFile .git-blame-ignore-revs` |

After built-in checks, runs `.githooks/bootstrap.hooks` if present.
Bootstrap scans root and nested `.gitattributes` files of the work tree for
`filter=lfs`; it does not find a file that is only in the index. With
managed hooks, it uses `git lfs install --local --skip-repo` and preserves the
tracked pre-push policy. Detection does not inspect other branches or historical
commits, so uploads are controlled by the explicit hook entry rather than a
per-push attribute check.

**Flags:**

| Flag        | Description                             |
| ----------- | --------------------------------------- |
| `--dry-run` | Print what would be done without acting |

## `git std doctor`

Show everything about your local git-std setup in one command. Three sections:
**Status**, **Hooks**, **Configuration**. Problems appear as hints at the
bottom. When LFS rules are declared, doctor checks for an active managed LFS
pre-push entry. It reports custom pre-push wrappers as unverified. It also
reports a `.git-std.toml` or `.hooks` file that it cannot read, a
`.git-std.toml` with a value that it cannot use or with a key that it does not
know, and a deleted `.hooks` file whose active hook file is a shim or your own
script with a call of git-std (an empty `.hooks` file is enough). It reports a
hook that has commands but was never installed, a hook file without execute
permission or with Windows line ends, an outdated shim, and your own hook script
without a call of git-std if its `.hooks` file has commands. It searches the
`.gitattributes` files only until the first LFS rule, so it does not report
every one that it cannot read. If `.githooks/` exists and `core.hooksPath` does
not name it, the hint names `git std bootstrap`.

```bash
git std doctor              # show all sections, exit 0 (no problems) or 1
git std doctor --format json  # machine-readable JSON on stdout
```

**Sections:**

| Section         | Contents                                                                                                                                           |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Status`        | Tool versions: `git`, `git-lfs` (if `.gitattributes` needs it), `git-std` with update notice if available                                          |
| `Hooks`         | The Git hooks and the bump hooks that have a `.hooks` file, with commands and sigils (`!` required, `~` fix, `?` advisory), state of the git hooks |
| `Configuration` | The main `.git-std.toml` keys; explicit values in bold, defaults plain/dim                                                                         |

**Example output:**

```text
  Status
    git 2.43.0
    git-lfs 3.4.1
    git-std 0.11.3 (update available: 0.12.0)

  Hooks
    commit-msg
      !  git std lint -f
    pre-commit
      !  cargo fmt --check
      !  cargo clippy
    pre-push (disabled)
      !  just verify

  Configuration
    scheme           semver
    strict           true
    ...

  hint: git-lfs not found — required by .gitattributes
  hint: .git-std.toml invalid: expected `=` at line 3
```

**Flags:**

| Flag             | Description                             |
| ---------------- | --------------------------------------- |
| `--format <fmt>` | Output format: `text` (default), `json` |

**Exit codes:** `0` = no problems, `1` = one or more hints surfaced,
`2` = not a git repository.

## `git std version`

Lightweight, scriptable version queries.

```bash
git std version                  # 0.11.3
git std version --describe       # 0.11.3-dev.7+g3a2b1c.dirty
git std version --next           # 0.12.0
git std version --label          # minor
git std version --code           # 10299
git std version --format json    # all fields as JSON
```

Output goes to stdout. No `v` prefix.

**Flags:**

| Flag             | Description                                                           |
| ---------------- | --------------------------------------------------------------------- |
| `--describe`     | Cargo-style describe: `-dev.N` pre-release + `+hash[.dirty]` metadata |
| `--next`         | Next version, as `git std bump` plans it (see below per scheme)       |
| `--label`        | Bump label (`major/minor/patch/calver/none`), accounting for pre-1.0  |
| `--code`         | Integer version code                                                  |
| `--format <fmt>` | Output format: `text` (default), `json`                               |

With `scheme = "semver"`, `--next` comes from the conventional commits since
the last tag, and `--label` is `none` if no commit gives a new version.

With `scheme = "patch"`, `--next` is the next patch version and `--label` is
`patch`, whatever the commits are. In monorepo mode, without a commit since the
last root tag, `--next` is the current version and `--label` is `none`.

With `scheme = "calver"`, `--next` comes from the date of today and the latest
version tag, not from the kind of the commits, and `--label` is `calver`. In
monorepo mode, without a commit since the last root tag, `--next` is the
current version and `--label` is `none`.

If the history since the version tag is incomplete in a shallow clone,
`--next`, `--label` and `--describe` stop with exit code `1` in text mode.
JSON output gives `null` for all three fields and includes the
`GITSTD-HISTORY-INCOMPLETE` warning.
The command can stop although all commits since the tag are present, for
example when the tag was fetched alone or a merged branch starts before the
tag. A linear history that is cut at or below the tag commit is accepted.

Before the first release, use `--next`, `--label` or both in text mode on a
branch with commits. Semver and patch start from the project version (the root
version in a monorepo) or `0.0.0` if absent. Calver starts with the first
version of the current period. The bare command, `--describe`, `--code` and
JSON output still require a version tag.
Without a version tag, `--next` and `--label` fail in a shallow clone whose
history is not complete, and without a commit.

`--next` and `--label` make the same checks alone and together. In text mode,
they stop with exit code `1` and the message of `git std bump` if a
`version_files` regex is not valid, a version file cannot be read, a manifest
that gives the packages is not valid, `monorepo = true` without a package,
the path of a package has another letter case than in Git, or two packages
have the same name, or the tag prefixes of packages or the root cannot be
told apart. When there is a release to make, they also stop if a version file
of the project or root is not valid, is a symbolic link or is behind one, has
another case than in Git, or a custom version file write would damage the file
and the bump finds this before the write. They then stop if the tag of the
next version already exists, Git refuses its name, or an existing tag differs
only in letter case or a directory part of the planned tag is on disk below
`refs/tags` in another letter case, on a file system that ignores letter case.
Without a version tag, semver and patch also check the files when the label is
`none`.
With semver, no version tag, a label of `none` and a root version file that
is not valid, the query stops, but `git std bump --dry-run` finds no commit
that calls for a release and exits with code `0`.

In a shallow clone with incomplete history, the query reports
`the history since <tag> is not complete` (`GITSTD-HISTORY-INCOMPLETE`) and
not one of these states, where the bump reports the state. With semver and
patch, a `version_files` pattern that is not valid is still reported first.

In a bare repository with a version tag, only the regex and tag checks apply.
Without a version tag in a bare repository, only the check of the
`version_files` patterns applies, if `.git-std.toml` is in the Git directory.
Calver then prints the version. Semver and patch stop with the message of
Git, because they read the version files.

With `--format json` and a version tag, the command exits with code `0` in
these states, `next` and `label` are `null`, and `diagnostics` holds a warning.
With semver and patch, an invalid regex stops every query and JSON output is
an error document with exit code `2`.

A breaking change with `scheme = "patch"` does not stop `--next` or `--label`.
The version is the one that `git std bump --force` releases. A stop that
comes from the release of a package in a monorepo is not repeated.

**Exit codes:** `0` = success, `1` = error, `2` = usage error, or an error with
`--format json`.

## `git std registry`

Inspect stable lint rules, diagnostic codes, explanations, and the effective
project convention used by machine integrations:

```bash
git std registry --format json
```

If `.git-std.toml` exists and cannot be read, is not valid TOML, or has a value
of the wrong type, a value that the key does not permit or an entry without a
required key, `lint`, `commit`, `bump`, `changelog`, `version`, `registry` and
`--context` stop with an error that names the file. For a key that git-std does
not know, `bump` stops, and `lint`, `commit`, `changelog`, `version`, `registry`
and `--context` print a warning on stderr and go on. `doctor` reports both as a
hint. `git std tag` reads the file of the target commit, refuses both, and has
its own exit codes. See [Configuration](CONFIG.md), also for the one key that
`git std tag` does not refuse.

See [CLI contracts](CLI-CONTRACTS.md) for schemas, exit classes, compatibility,
and bump plan fidelity.

## `--completions <shell>`

Generate shell completion scripts to stdout. The output includes wrappers
that enable completion for both `git-std` and `git std` invocations.
Works without a subcommand — usable regardless of install method.

```bash
git std --completions bash   # Bash
git std --completions zsh    # Zsh
git std --completions fish   # Fish
```

Add to your shell profile:

```bash
# Bash (~/.bashrc)
eval "$(git-std --completions bash)"

# Zsh (~/.zshrc)
eval "$(git-std --completions zsh)"

# Fish (~/.config/fish/config.fish)
git-std --completions fish | source
```

## Update Check

git-std periodically checks for newer releases in the background and
prints a hint after command output when an update is available.

- Non-blocking — a detached background process fetches the latest
  release once every 24 hours.
- Adapts to install method (cargo, install.sh, nix).
- Opt-out: `GIT_STD_NO_UPDATE_CHECK=1`.

[conv-commits]: https://www.conventionalcommits.org/en/v1.0.0/

## `git std tag`

Tag an existing release commit without another bump. The explicit `<commit>`
argument identifies a release reachable from the configured release branch.

| Option                  | Purpose                                       |
| ----------------------- | --------------------------------------------- |
| `--dry-run`             | Validate the exact plan without creating refs |
| `--branch <name>`       | Override the release branch                   |
| `--package <name>`      | Select a released package; repeat for several |
| `--sign`                | Create signed annotated tags                  |
| `--push <remote>`       | Publish only the planned tags atomically      |
| `--format <text\|json>` | Select human or versioned machine output      |

The command reads configuration and versions from the target commit and leaves
HEAD, the index and working files unchanged. It reuses matching annotated tags,
refuses conflicts, and reports partial or uncertain outcomes without rollback.
With `--push`, it verifies remote branch reachability and exact remote tag objects.

See [release workflows](releases.md) for preflight requirements, both release
processes, retry behavior and limitations. See [CLI contracts](CLI-CONTRACTS.md)
for structured results and exit semantics.
