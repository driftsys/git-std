# standard-githooks

[![crates.io](https://img.shields.io/crates/v/standard-githooks.svg)](https://crates.io/crates/standard-githooks)
[![docs.rs](https://docs.rs/standard-githooks/badge.svg)](https://docs.rs/standard-githooks)

Git hooks file format parsing, shim generation, and execution
model.

Owns the `.githooks/<hook>.hooks` file format. Can read/write
hook files and generate shim scripts. Does not execute commands,
run git operations, or produce terminal output.

## Main entry points

- `parse` — parse hook file content into a list of commands
- `parse_unfiltered` — the same for bump lifecycle hooks, where a trailing
  pattern is an argument and not a glob
- `split_delete_marker` — identify the optional pre-push delete marker
- `matches_any` — check if staged files match a glob pattern
- `is_deletion_only` — classify Git's `pre-push` ref input
- `default_mode` — get the default execution mode for a hook
- `substitute_msg` — replace `{msg}` tokens in commands
- `generate_shim` — generate a shim script for a hook
- `shim_version` — tell whether a script is the current shim, an outdated shim
  or neither
- `repair_shim` — give the text of a shim with the current command and without
  carriage returns
- `calls_runner` — tell whether the text of a script calls `git std hook run`
  for a hook
- `has_carriage_return_after_command` — tell whether the line with that call
  ends with a carriage return

## Hook file format

Each `.githooks/<hook>.hooks` file contains one command per
line with an optional prefix, delete marker, and trailing glob:

```text
# Comment
[prefix] [delete] command [arguments] [glob]
```

Prefixes: _(none)_ = hook default, `!` = fail fast, `~` = fix mode (only in
`pre-commit`), `?` = advisory.

For `pre-push`, unmarked commands skip deletion-only pushes. Add `[delete]`
after the optional prefix when a command should also run for them.

## Part of git-std

This crate is one of four libraries powering [git-std][git-std],
a single binary for conventional commits, versioning, changelog,
and git hooks.

## License

MIT

[git-std]: https://github.com/driftsys/git-std
