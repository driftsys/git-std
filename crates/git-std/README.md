# git-std

[![crates.io](https://img.shields.io/crates/v/git-std.svg)](https://crates.io/crates/git-std)
[![user guide](https://img.shields.io/badge/docs-user%20guide-blue)](https://driftsys.github.io/git-std/)
[![CI](https://github.com/driftsys/git-std/actions/workflows/ci.yml/badge.svg)](https://github.com/driftsys/git-std/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/driftsys/git-std/blob/main/LICENSE)

From commit to release. One tool for
[conventional commits][cc], [versioning][semver],
[changelog][keep-changelog], and [git hooks][githooks]
management.

Replaces commitizen, commitlint, standard-version, husky, and
lefthook with a single binary. Fast, zero runtime dependencies.
Works out of the box with sensible defaults.

Invoked as `git std` via git's subcommand discovery.

## Install

```bash
cargo install git-std
```

Or via install script:

```bash
curl -fsSL https://raw.githubusercontent.com/driftsys/git-std/main/install.sh | bash
```

## Quick start

```bash
git add .
git std commit                       # interactive commit
git std lint --range main..HEAD     # validate commits
git std changelog                    # preview changelog
git std bump --push                  # bump + changelog + tag + push
```

## Subcommands

| Command             | Purpose                          |
| ------------------- | -------------------------------- |
| `git std commit`    | Interactive conventional commit  |
| `git std lint`      | Commit message validation        |
| `git std bump`      | Version bump + changelog + tag   |
| `git std changelog` | Generate or update the changelog |
| `git std hook`      | Git hooks management             |

## Configuration

Optional `.git-std.toml` in the project root. Without the file, the defaults
apply. A file that exists and cannot be read, is not valid TOML, or has a value
of the wrong type, a value that the key does not permit or an entry without a
required key is an error. A key that git-std does not know stops `git std bump`
and `git std tag`, and gives a warning in `lint`, `commit`, `changelog`,
`version`, `registry` and `--context`. An example of a valid file:

```toml
types = ["feat", "fix", "docs", "chore"]
scopes = ["auth", "api"]

[versioning]
tag_prefix = "v"

[changelog]
hidden = ["chore", "ci"]
```

All fields are optional — sensible defaults apply when the
file is absent.

See the [user guide](https://driftsys.github.io/git-std/) for
full documentation.

## License

MIT

[cc]: https://www.conventionalcommits.org/en/v1.0.0/
[semver]: https://semver.org/spec/v2.0.0.html
[keep-changelog]: https://keepachangelog.com/en/1.1.0/
[githooks]: https://git-scm.com/docs/githooks
