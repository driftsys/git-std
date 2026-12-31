# git-std — Configuration

`git-std` reads `.git-std.toml` in the project root. All
fields are optional — sensible defaults are used when the
file is absent or a field is omitted.

A file that exists but cannot be used is an error, not a reason to use the
defaults. This is a file that cannot be read (also one that is not valid UTF-8),
a link whose target is missing, a file that is not valid TOML, or a file with a
value that git-std cannot use (see [Checks of the file](#checks-of-the-file)).
`lint`, `commit`, `bump`, `changelog`, `version`, `registry` and `--context`
stop and name the file. So the default `commit-msg` hook refuses each commit
until the file is repaired; `git commit --no-verify` skips the hook. `git std
doctor` reports the problem. `git std tag` reads the file of the target commit
and refuses one that it cannot use.

Make `.git-std.toml` a regular file, not a link. In a clone with
`core.symlinks=false`, Git writes a tracked link as a text file that holds the
path of the target. That text is not valid TOML, so the commands stop. `git std
tag` refuses a link in every clone. `git std bump --stable` stops for a
link, and for a file that Git ignores, because it changes this file on the
new branch.

## Checks of the file

git-std checks the content of the file against the keys and types of the
[Fields](#fields) section.

A value that git-std cannot use is an error in `lint`, `commit`, `bump`,
`changelog`, `version`, `registry`, `--context` and `git std tag`. The commands
do not use the default in its place. `git std doctor` reports it as a hint.
This is:

- a value of the wrong type, for example `strict = "yes"` or `tag_prefix = 5`;
- a value that the key does not permit: a `scheme` other than `semver`, `calver`
  or `patch`, or a `scopes` string other than `"auto"`;
- a list element or a `[changelog.sections]` value that is not a string;
- an entry of `version_files` without `path` or `regex`, or an entry of
  `packages` without `name` or `path`;
- with `scheme = "calver"` at the top level, a `calver_format` that is not
  valid.

A key that git-std does not know, for example the typo `tag_prefx`, has no
effect. What a command does with it depends on the command:

- `git std bump` (also with `--dry-run` and `--stable`) and `git std tag` stop
  before any change.
- `lint`, `commit`, `changelog`, `version`, `registry` and `--context` print one
  warning on stderr and use the rest of the file. The standard output, also in
  JSON and SARIF, is the same as without the key. On a terminal, a hook shows
  the output of a command only if the command fails, so `git commit` does not
  show this warning from the default `commit-msg` hook. Run `git std doctor` to
  see every unknown key.
- `git std doctor` reports the key as a hint, shows the values of the file, and
  ends with exit code `1`, as for every hint.
- `hook`, `bootstrap`, `lfs install` and `init` do not check the content of the
  file and print nothing about it.

`scheme` in `[versioning]` is a special case. git-std 0.3.0 to 0.12.2 wrote
`scheme = "patch"` to that table with `git std bump --stable`, and no version
read the key there. So such a stable branch used semver, not patch-only bumps.
The message for this key says that git-std reads `scheme` only at the top of the
file and in `[[packages]]`. If the top level has no `scheme` and the value is
`"patch"`, move `scheme = "patch"` to the top of the file: deleting the line is
not enough, because without `scheme` at the top level the branch stays on
semver. If the top level has a `scheme` with a permitted value, that one
applies: delete the line in `[versioning]`. If its value is not permitted,
delete the line and correct the `scheme` at the top level. If the top level has
no `scheme` and the value is not `"patch"`, delete the line, or set `scheme` at
the top of the file. `git std bump` stops for this key as for an unknown key.
`git std tag` does not refuse a release commit for this one key, because the
file of a commit cannot be corrected: it prints the message as a warning and
creates the tags. The other commands print their warning or hint with the same
message. A `scheme` at the top level that is not permitted stops every command
that reads the file except `git std doctor`, also `git std tag`;
`git std doctor` gives a hint.

The error has the text `invalid .git-std.toml:` and then every problem of the
file, also the unknown keys, separated by `;`. `git std tag` puts `in the
release commit,` before this text. A message names a key by its path from the
top level. The entries of a list count from 1: `packages[2].name` is the `name`
of the second `[[packages]]` entry. A key that TOML does not permit without
quotes, and a string value, are in quotes with control characters escaped. The
message for an unknown key gives the version of git-std.

```text
error: invalid .git-std.toml: strict must be a boolean, found the string "yes"; packages[2].name is required
warning: .git-std.toml: unknown key tag_prefx (git-std 0.14.0 does not use it)
```

`git std tag` refuses the file of a release commit with a value that cannot be
used. This includes a release commit that git-std 0.13.0 or older made with the
root scheme `calver` and a `calver_format` that is not valid: that version
printed a warning and used the format `YYYY.MM.PATCH`. The file of a commit
cannot be corrected. Create the tag of such a commit with
`git tag -a <tag> <commit>`, or correct the format and make the release commit
again with `git std bump`. Before that bump, remove the section of that version
from `CHANGELOG.md`, or the file gets a second section for the version.

If a later version of git-std adds a key and a project uses it, each user needs
that version for `git std bump` and `git std tag`. With an older version, the
other commands print the warning and do not apply the key. `git std init`
writes its own version as `MIN_VERSION` to `./bootstrap` when it creates the
script. A later run keeps the script, except with `--force`, so raise
`MIN_VERSION` by hand.

git-std does not check the other limits of the JSON schema, for example the
minimum length of a string.

## Editor schema

A [JSON Schema](../schemas/v1/git-std.schema.json) is available
for validation and autocomplete in any JSON Schema-aware
TOML editor.

Add the `$schema` key to your `.git-std.toml`:

```toml
"$schema" = "https://driftsys.github.io/git-std/schemas/v1/git-std.schema.json"
```

Or use a [taplo](https://taplo.tamasfe.dev) inline directive
(does not modify the file):

```toml
#:schema https://driftsys.github.io/git-std/schemas/v1/git-std.schema.json
```

## Full schema

```toml
# ── Project ───────────────────────────────────────────────────────
scheme = "semver"                              # semver | calver | patch
types = ["feat", "fix", "docs", "style",
         "refactor", "perf", "test",
         "chore", "ci", "build", "revert"]
scopes = ["auth", "api", "ci", "deps"]         # "auto" | string[] | omit
strict = true                         # enforce types/scopes
monorepo = false                      # per-package versioning
release_branch = "main"               # expected branch for bumps
refs_required = ["feat", "fix"]       # shown by --context, not checked

# ── Versioning ────────────────────────────────────────────────────
[versioning]
tag_prefix = "v"                               # git tag prefix
prerelease_tag = "rc"                          # default pre-release id
calver_format = "YYYY.MM.PATCH"                # only when scheme = "calver"
tag_template = "{name}@{version}"              # per-package tag format

# ── Changelog ─────────────────────────────────────────────────────
[changelog]
title = "Release Notes"                        # optional, custom heading
hidden = ["chore", "ci", "build", "style", "test"]
bug_url = "https://github.com/org/repo/issues" # optional, issue link base

[changelog.sections]
feat = "Features"
fix = "Bug Fixes"
perf = "Performance"
refactor = "Refactoring"
docs = "Documentation"

# ── Version files ────────────────────────────────────────────
[[version_files]]
path = "pom.xml"
regex = '<version>([^<]+)</version>'

# ── Packages (monorepo) ─────────────────────────────────────
[[packages]]
name = "core"
path = "crates/core"
# scheme = "patch"                             # optional override
```

## Fields

### Top-level

| Field            | Type                 | Default           | Description                                             |
| ---------------- | -------------------- | ----------------- | ------------------------------------------------------- |
| `scheme`         | string               | `"semver"`        | Versioning scheme (see below)                           |
| `types`          | string[]             | 11 standard types | Allowed conventional commit types                       |
| `scopes`         | `"auto"` or string[] | None              | Scope discovery or explicit allowlist                   |
| `strict`         | bool                 | `false`           | Enforce types/scopes validation without `--strict` flag |
| `monorepo`       | bool                 | `false`           | Enable per-package versioning                           |
| `release_branch` | string               | _(none)_          | Branch that `git std bump` is expected to run on        |
| `refs_required`  | string[]             | `[]`              | Types that need a footer reference (not checked)        |
| `default_scope`  | string               | `"root"`          | Meta-scope name without `origin` (see below)            |

Default types: `feat`, `fix`, `docs`, `style`, `refactor`,
`perf`, `test`, `chore`, `ci`, `build`, `revert`.

**Versioning schemes:**

- **`semver`** — `BREAKING CHANGE` or `!` → major, `feat` →
  minor, everything else → patch. Resets lower components
  (e.g. `1.2.3` → `1.3.0`). Supports `--prerelease`.
- **`calver`** — date-based, ignores commit types. Uses
  `calver_format` (default `YYYY.MM.PATCH`). Patch increments
  within the same period, resets on period change. No
  `--prerelease`.
- **`patch`** — increments only the patch number and never touches
  major/minor. In a single project, `--release-as` accepts only `patch` and
  takes priority over `--first-release`. With `--first-release` alone, the
  bump releases the current version. If a release tag of this version exists,
  the bump stops with exit code `2`. In monorepo mode, `--first-release` is
  refused. Breaking changes require `--force`, except with `--first-release`
  alone if there is no release tag, and for the first release of a package in
  a monorepo. Intended for maintenance/LTS branches. No `--prerelease`.

**Scopes behavior:**

- **Not set** (default) — any scope accepted, except with
  both `strict` and `monorepo`
- **`scopes = "auto"`** — discover scopes from workspace
  layout (`crates/*`, `packages/*`, `modules/*`)
- **`scopes = ["auth", "api"]`** — explicit allowlist

With `monorepo = true` and discovered packages, the names of the
packages, the names of their directories, and the names of the
directories with a version file in `crates/`, `packages/`, `modules/`
and `libs/` are scopes too, also with an explicit list.

When the resolved scope list is non-empty and strict mode is enabled,
a scope is required and must be in the resolved list. `git std commit` asks
for a scope only if `scopes` is set.

With `scopes = "auto"`, if staged changes touch a top-level
directory that doesn't match any discovered scope (e.g. a new
folder outside `crates/`, `packages/`, `modules/`), and no directory
on the path of the file has the name of a scope, both
`git std --context` and the interactive `git std commit` scope
prompt surface a hint — the prompt offers an "other" choice to
type the new scope directly, and `.git-std.toml` can be updated
to add it permanently.

**`release_branch`:** When set, bumping on a different branch
triggers a confirmation prompt (or an error in non-interactive
mode unless `--yes` is supplied). When unset, both `main` and
`master` are accepted without prompting.

**`refs_required`:** Types whose commits need a footer
reference (e.g. `Refs: #123`). `git std --context` shows the
list. No command checks it: `git std lint`, also with
`--strict`, accepts such a commit without a reference.

**`default_scope`:** The name of the meta-scope for commits
that belong to no single package. It applies with
`scopes = "auto"` or `monorepo = true`, when the `origin`
remote does not give a name.

### `[versioning]`

| Field            | Type   | Default              | Description                                             |
| ---------------- | ------ | -------------------- | ------------------------------------------------------- |
| `tag_prefix`     | string | `"v"`                | Git tag prefix (e.g., `v1.0.0`)                         |
| `prerelease_tag` | string | `"rc"`               | Default pre-release identifier                          |
| `calver_format`  | string | `"YYYY.MM.PATCH"`    | Calendar version format (only when `scheme = "calver"`) |
| `tag_template`   | string | `"{name}@{version}"` | Per-package tag format (only when `monorepo = true`)    |

**Calendar version format tokens:**

| Token   | Description                                         | Example       |
| ------- | --------------------------------------------------- | ------------- |
| `YYYY`  | Full year                                           | `2026`        |
| `YY`    | Short year                                          | `26`          |
| `0M`    | Zero-padded month                                   | `03`          |
| `MM`    | Month (no padding)                                  | `3`           |
| `WW`    | ISO week number                                     | `11`          |
| `DD`    | Day of month                                        | `13`          |
| `PATCH` | Auto-incrementing patch counter, resets each period | `0`, `1`, `2` |

Common formats: `YYYY.MM.PATCH` (monthly releases),
`YYYY.0M.PATCH` (zero-padded month), `YY.WW.PATCH` (weekly),
`YYYY.MM.DD.PATCH` (daily releases).

Bump rules are inferred from the scheme — not
configurable. For semver: `BREAKING CHANGE` or `!` triggers
major, `feat` triggers minor, everything else triggers
patch.

### `[changelog]`

| Field     | Type     | Default                                     | Description                      |
| --------- | -------- | ------------------------------------------- | -------------------------------- |
| `title`   | string   | `"Changelog"`                               | Custom changelog title           |
| `hidden`  | string[] | `["chore", "ci", "build", "style", "test"]` | Types excluded from changelog    |
| `bug_url` | string   | _(none)_                                    | URL template for bug/issue links |

A changelog that has a title keeps it. `title` is for a new file, for a file
without a title, for `git std changelog --full`, and for the output of
`git std changelog` without `--write`, `--range` and `--package`.

### `[changelog.sections]`

Maps commit types to changelog section headings. The changelog
lists the sections in the order of this table in the file, or in
the default order below. A table in the file replaces all the
defaults: commits with a type that is not in it get no entry.

| Key        | Default           |
| ---------- | ----------------- |
| `feat`     | `"Features"`      |
| `fix`      | `"Bug Fixes"`     |
| `perf`     | `"Performance"`   |
| `revert`   | `"Reverts"`       |
| `refactor` | `"Refactoring"`   |
| `docs`     | `"Documentation"` |

### `[[version_files]]`

Optional array of custom version files to update during bump.
Each entry specifies a file path and a regex whose first
capture group contains the version string.

```toml
[[version_files]]
path = "pom.xml"
regex = '<version>([^<]+)</version>'

[[version_files]]
path = "Chart.yaml"
regex = 'version:\s*(.+)'
```

`path` also accepts a glob pattern (containing any of `* ? [ {`), which
expands to every matching file and applies the same `regex` to each one.
This is useful for projects with one version-bearing file per item, such as
a content registry with a `metadata.version` field in every skill file:

```toml
[[version_files]]
path = "skills/**/*.md"
regex = 'version:\s*(\S+)'
```

A glob that matches zero files emits a warning (`no files matched
version_files glob: <pattern>`) but does not fail the bump. A literal path
(no glob metacharacters) behaves exactly as before.

A wildcard does not match `node_modules`, and `**` does not search
`node_modules` or follow a directory link. To select a file below
`node_modules`, write `node_modules` in the path without a wildcard. The bump
cannot update a file through a directory link. If a name other than `**`
leads through the link and the regex finds a version, the bump stops with
`cannot update <file>: symbolic link`. The pattern `**` also searches hidden
directories. A path ending in `**` matches no files.

| Field   | Type   | Description                                      |
| ------- | ------ | ------------------------------------------------ |
| `path`  | string | File path or glob pattern, relative to repo root |
| `regex` | string | Regex with capture group containing version      |

A `regex` that does not compile or has no capture group stops `git std bump`
before any change, also with `--dry-run`, and also if no file has the `path` or
if the entry is in a package that is not released. The error names the entry.
`git std tag` and every semver or patch query of `git std version` refuse such
an entry too. With calver, `git std version` checks the entry only when it
plans the next version for `--next`, `--label` or JSON output.

An entry without a `path` or a `regex` is an error (see
[Checks of the file](#checks-of-the-file)). A bump gives a warning for a `path`
without a file and for a `regex` that does not match, and does not fail.
But if the `regex` matches and Git tracks the file only with another case, such
as `app.txt` for `App.txt`, the bump stops before any change. This happens on
a file system that ignores case. On such a file system, the bump also stops if
the `path` of a package differs from the tracked directory only in letter case.
These entries are in addition to auto-detected version files (e.g.
`Cargo.toml`). An entry for a plain `VERSION` file replaces its built-in update,
if the pattern matches the content.

The capture group must contain the whole version, also a pre-release or
build part. The bump stops before it changes any file if the write would
join two numbers, as in `1.1.01.0.0`, or if the file holds the current
version and the group captures only a part of it: a `regex` that captures
only `1.1.0` of `1.1.0-rc.0` would keep `-rc.0`. Text after the version
that is not a part of it, such as `-alpine`, stays. Only if the whole new
version already stands there does the file stay as it is. The bump also
stops if the group is on a text before the current version, as in
`(version): (.*)` or `(v\d+\.\d+\.\d+)`. The bump does not find a group
on another value, such as `port: (\d+)`, or a partial capture in a file
that does not hold the current version. For a version file that a built-in
update or a package manager also writes in this release, except `VERSION`,
the check happens at the write and finds only joined numbers.

### `[[packages]]`

Explicit package definitions for monorepo workspaces. When
`monorepo = true` and no packages are listed, git-std
auto-discovers packages from workspace manifests (Cargo,
npm, Deno) or subdirectories with version files. The root
directory is not one of them, because it has the root
version. To give it a package version too, list it with
`path = "."`, together with all other packages: this list
replaces the discovery.

From `workspaces` in a `package.json`, the packages are the
members that both npm and yarn 4 list, with the differences
that SPEC section 2.3.3 names: a directory that an entry
such as `!packages/old` matches, a directory that
`packages/**` finds only below it, a hidden directory that
only a wildcard matches, a link to a directory that an entry
with a wildcard finds, and everything below `node_modules`
are not released. A name below `node_modules` is also no
commit scope. To release such a directory, list all
packages here. For a link, list its target directory, not
the link. If an entry has a pattern that git-std does
not support, such as `!packages/@(a|b)`, the bump stops with
exit code `2` and names the entry. It also stops, with "no
packages found", if an entry with `!`, the rule for hidden
directories or the rule for links removes all packages that
the list matches, or if an entry names `node_modules` or
its search stops at a link before its last name, and
no Cargo, npm or Deno workspace gives a package: the
subdirectories are not searched for version files in this
case.

The `workspace` list of a `deno.json` is used if neither
Cargo nor npm gives a member. In it, the patterns `*`, `?`
and `**` and exclusions such as `!packages/old` select the
packages. An entry without a wildcard for a directory that does not
exist is ignored. A directory with only a `package.json` is a
package too, with the name of its directory. If a list with
entries gives no package, the bump stops, also with
`--stable`: the subdirectories are not searched for version
files. SPEC section 2.3.3 has the exact rules.

The bump stops with exit code `2` and names the file if a
manifest that decides the packages is not valid. This is a
workspace manifest in the root, the `package.json` of an npm
member, or the `deno.json` or `deno.jsonc` of a Deno member.
The `package.json` of a Deno member must be valid if the
bump writes the version in it. SPEC section 2.3.3 has the
exceptions.

```toml
[[packages]]
name = "core"
path = "crates/core"
scheme = "patch"                   # optional: override global scheme

[[packages.version_files]]         # optional: override version files
path = "version.txt"
regex = '(\d+\.\d+\.\d+)'

[packages.changelog]               # optional: override changelog config
title = "Core Changelog"
hidden = ["chore"]
```

| Field           | Type   | Description                                |
| --------------- | ------ | ------------------------------------------ |
| `name`          | string | Package name (used in tags and changelogs) |
| `path`          | string | Package root relative to repo root         |
| `scheme`        | string | Optional versioning scheme override        |
| `version_files` | array  | Optional version files override            |
| `changelog`     | table  | Optional changelog config override         |

An entry without a `name` or a `path` is an error (see
[Checks of the file](#checks-of-the-file)).

Write each `path` with the letter case that Git tracks.

Each package needs its own name, also if the packages are
discovered. If two packages have the same name, or the same
tags because `tag_template` has no `{name}`, the bump stops
with exit code `2`. A package tag prefix cannot equal the root
`tag_prefix`. When `tag_template` ends with `{version}`, a prefix
cannot be another prefix followed by the start of a valid semver
version if the shorter prefix uses semver or patch, for example
`core` and `core2` with `{name}{version}`. The exception is a
longer prefix with calver whose versions are not valid semver. To give a discovered
package another name:

- for an npm or Cargo member, change `name` in its manifest;
- for a Deno member, set `name` in its `deno.json`;
- for a package that is found by its version file, rename its
  directory;
- or list all packages here with different names.

If a discovered package has a new name, its old tags do not
count any more. The bump stops with exit code `2` if a
release tag has the name of the directory of a package, such
as `web@1.4.2` for `@s/web` in `packages/web`, the commit of
this tag contains the directory, and one of these is true:

- The package has no release tag with its own name.
- The tag has a higher version than the release tags with
  the name of the package, the version files of the package
  have this version, and it is not the release of another
  package (see below). This does not apply to calver.

The version files do not confirm a release if another package has a tag with
its own name and the same version on the same commit and has or had a
directory with the same name. A moved package counts if its present directory
is absent from the tagged commit, and a version file in another directory with
the same last name, such as `package.json`, contains its name in that commit. A
deleted package is not recognised.

There is no stop if another package has the name of the
directory, or with `--stable`. There is also none if the
tags with the name of the directory are the tags of the
root, as with `tag_prefix = "app@"` and `packages/app`.

Add a tag with the new name to the same commit and push it
by its name, or list all packages here. The message shows
the command if the version files confirm the release, for
example:

```bash
git tag @s/web@1.4.2 d38e6d1dfe21c0f0ca1e235ddf6c79fe70eb8d89
```

On a file system that ignores letter case, the message omits the command if
the old and new tags differ only in letter case. Give the package the name of
its directory in its manifest or here in `[[packages]]`.

The name of the directory stays a commit scope beside the new name, for
each form of `scopes`. If you list the packages in `[[packages]]`, only
the names of directories in `crates/`, `packages/` and `modules/` stay
scopes, and only without an explicit list of `scopes`.

`git std changelog` does not stop: until the tag is added,
`--package` and `--full` list the commits of the package
since its last tag with the new name as unreleased, or all
its commits if there is no such tag.

If an entry is repeated with the same name and path, only
the first one counts. If two packages in the same directory have
different names, the bump stops before any change if both would
write different versions in the same built-in version file.

## Inferred settings

These are not configurable — git-std resolves them automatically:

| Concern              | Resolution                                                |
| -------------------- | --------------------------------------------------------- |
| Bump rules           | Inferred from `scheme`                                    |
| Version files        | Auto-detected (Cargo.toml)                                |
| URLs                 | Inferred from `git remote get-url origin`                 |
| Changelog output     | `CHANGELOG.md` at root; `{path}/CHANGELOG.md` per package |
| Release commit       | `chore(release): <version>` (includes packages)           |
| Package dependencies | Resolved from workspace manifests (runtime only)          |

## Minimal examples

**No config needed** — git-std works with zero
configuration using conventional defaults.

**Types and scopes only:**

```toml
types = ["feat", "fix", "chore"]
scopes = ["auth", "api"]
```

**Calver project:**

```toml
scheme = "calver"

[versioning]
calver_format = "YYYY.0M.PATCH"
```

**Custom changelog sections:**

```toml
[changelog]
hidden = ["chore", "ci"]

[changelog.sections]
feat = "New Features"
fix = "Bug Fixes"
perf = "Performance Improvements"
```

**Monorepo with per-package versioning:**

```toml
monorepo = true
scheme = "semver"
scopes = "auto"

[versioning]
tag_template = "{name}@{version}"

[[packages]]
name = "core"
path = "crates/core"

[[packages]]
name = "cli"
path = "crates/cli"
```

When `monorepo = true`, each package is bumped independently
based on commits touching its path. Packages are
auto-discovered from workspace manifests if `[[packages]]`
is omitted.

**Dependency cascade:** if package A bumps and package B
depends on A (runtime dependency in Cargo.toml or
package.json), B receives at least a patch bump. Use
`-p` to skip cascade.

**Per-package changelogs:** each bumped package gets a
`CHANGELOG.md` in its root directory. The root
`CHANGELOG.md` includes all commits.

**Mixed versioning schemes:**

```toml
monorepo = true
scheme = "semver"

[versioning]
tag_template = "{name}@{version}"
calver_format = "YYYY.0M.PATCH"

[[packages]]
name = "core"
path = "crates/core"

[[packages]]
name = "api"
path = "crates/api"
scheme = "calver"              # override: date-based versioning
```
