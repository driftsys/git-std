---
schema: 1
name: std-commit
description: Author a conventional commit for staged changes using git std — use when asked to "commit", "write a commit", or "commit my changes", or to record a change already in history with an empty commit.
---

## Workflow

**Step 1: Verify git std is installed**

- Run `git std --version`
- If it fails:
  - If `./bootstrap` exists at repo root: ask "git std is not installed — run
    `./bootstrap` to install it?"
  - Otherwise: ask "git std is not installed — install it now?" with
    `curl -fsSL https://driftsys.github.io/git-std/install.sh | bash`
  - If user declines, stop.

**Step 2: Get project context**

- Run `git std --context`
- If output shows `Not bootstrapped`, print the message and stop.
- If output shows `Nothing staged` or `Nothing to commit — working tree clean`,
  print the message and stop, except when the user explicitly asked to record a
  change that is already in the history. Then continue with `--allow-empty`. In
  that case still read the allowed **Types** and **Scopes** from the context
  output, and take the type, scope and subject from the user's description of
  that change, not from the diff, which is empty. Skip the staged-path scope checks in Step 3, and include `--allow-empty`
  in the Step 6 command shown for approval. An empty commit describes a
  change that is already in the history; never create one only to trigger a
  release. To release without a user-facing change, use
  `git std bump --release-as patch`, with `-p <name>` in a monorepo.
- Otherwise, extract:
  - Available **Types** from context (e.g., feat, fix, docs, test, chore)
  - Available **Scopes** from context
  - Whether scopes are `(required, strict)` — if so, `--scope` flag is mandatory
  - Any `⚠ Staged path '<dir>/' doesn't match any configured scope` warning
  - Any `hint: staged files touch root-level or multiple scopes — consider
    scope '<meta-scope>'` hint

**Step 3: Determine commit type and scope**

- Use **only** the types and scopes from context — never invent either.
- Scopes are configurable in `.git-std.toml`. In `scopes = "auto"` mode, scopes
  are discovered from `crates/*`, `packages/*`, `modules/*`. With monorepo
  mode, discovered package names and directory names are also scopes, as are
  directories with version files in `crates/`, `packages/`, `modules/` and
  `libs/`. If `[[packages]]` lists the packages, their directory names are not
  added.
  A meta-scope (`default_scope`, `"root"` unless overridden) is also appended
  to the discovered list for root-only or cross-cutting commits.
- If `--context` warned about an unmatched scope path, **don't silently fall
  back** to a generic type/scope (e.g. `docs`/`chore`). Ask the user: "Staged
  changes touch `<dir>/`, which isn't a configured scope. Add `<dir>` as a new
  scope in `.git-std.toml` now, use an existing scope instead, or skip the
  scope for this commit?" Only edit `.git-std.toml` if the user agrees.
- If `--context` printed the meta-scope hint (staged files are root-only, or
  span two or more discovered scopes), prefer the suggested meta-scope over
  guessing a single scope from the most-changed path — ask the user to
  confirm it rather than silently picking one of the touched scopes.
- Ask user to select from available types
- If scopes are configured, ask user to select or skip
- For scope: match changed file paths against workspace package names if
  possible
  - If diff spans multiple scopes, pick the most-changed one — unless the
    meta-scope hint fired, in which case prefer the meta-scope
  - If scopes are `(required, strict)` and no scope determined, require user
    selection

**Step 4: Construct the commit message**

- **Subject line** (`--message`):
  - Ask user: "Commit subject (imperative mood, lowercase, max 50 chars)?"
  - Validate: length ≤ 50 characters
  - Example: "add login flow" (not "added login flow" or "Add login flow")

- **Body** (`--body`):
  - Propose a body unless the change is trivial (typo, formatting, rename,
    or a dependency bump that changes nothing users receive); ask the user
    to confirm, edit, or skip it
  - Wrap the body at 72 characters per line
  - The subject says what changed; the body says why and what it replaces,
    not how (the diff shows that). Do not list tests or doc updates
  - Keep it to at most 10 lines; put longer detail in the PR or the issue

**Step 5: Check for special markers**

- **Breaking change**:
  - Ask: "Is this a breaking change? (yes/no)"
  - If yes, ask: "Describe the breaking change"
  - Will add `--breaking "description"` flag

- **Issue reference**:
  - Ask: "Related issue? (e.g., #123 — leave blank to skip)"
  - If provided, will add `--footer "Closes #N"` flag

**Step 6: Assemble and approve**

- Construct the full `git std commit` command with all flags
- Show the proposed commit to the user:

  ```
  Type:     <type>
  Scope:    <scope> (if applicable)
  Subject:  <subject>
  Body:     <body preview> (if applicable)
  Breaking: <breaking> (if applicable)
  Issue:    <issue> (if applicable)

  Command:
    git std commit <all flags>
  ```

- Ask: "Proceed with this commit? (yes/no)"
- **Do not run the command without explicit user approval**

**Step 7: Execute**

- If user approves, run the assembled `git std commit` command
- Display the created commit: show `git log -1 --oneline` output
- If user cancels, stop without committing
