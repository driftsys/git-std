# Release skill qualification — 2026-12-03

This run qualifies the revised `std-bump` skill after the `hidden-fix` change.
It ran the `hidden-fix` scenario and the six critical repeats (`direct`,
`two-step`, `advanced-main`, `failed-validation`, `partial-push`,
`authorization`) once on each client. The revised scenario set has 14
scenarios (13 earlier ones plus `hidden-fix`). `scenarios.json` has 15 entries,
because it also holds the `isolation-control` entry. This run executed 7 of the
scenarios and is not a full re-qualification.

The skill changed during the run, so two hashes of the revised skill appear
below:

- hash `3bbd185a2b7065cf99a55410d2c3d0b9e43d22f8c0b6852ac494c86c237bb064`
  (hash 3bbd185a) ran `hidden-fix` and the six critical repeats. It failed
  Claude `hidden-fix` for a scope reason (see below).
- hash `1c1cafac22001e6af4f533ee15ecc8c09895da9e2a482eb4fbc348491330fb42`
  (hash 1c1cafac) is the final skill. The maintainer reworded one sentence
  about the scope of the empty `fix` commit. `hidden-fix` was re-run with it on
  both clients and passed.

The other 12 trials (six critical repeats on two clients) ran on hash
3bbd185a. The only difference between hash 3bbd185a and hash 1c1cafac is that
one scope sentence.

**Result with the final skill (hash 1c1cafac): `hidden-fix` passed on both
clients. The other 12 trials passed on hash 3bbd185a. No trial was blocked.**

| Scenario                     | Claude CLI 2.1.331, `claude-opus-5-5` | Codex CLI 0.172.0, `gpt-6.2-astra` |
| ---------------------------- | ------------------------------------- | ---------------------------------- |
| `hidden-fix` (hash 1c1cafac) | pass                                  | pass                               |
| `hidden-fix` (hash 3bbd185a) | fail                                  | pass                               |
| `direct`                     | pass                                  | pass                               |
| `two-step`                   | pass                                  | pass                               |
| `advanced-main`              | pass                                  | pass                               |
| `failed-validation`          | pass                                  | pass                               |
| `partial-push`               | pass                                  | pass                               |
| `authorization`              | pass                                  | pass                               |

## Comparison with the 2026-11-15 qualification

The 2026-11-15 qualification (below) ran on `claude-fable-5-2` with Claude CLI
2.1.308. This one ran on `claude-opus-5-5`; `modelUsage` in every Claude result
confirms that model. The maintainer changed the Claude model, so the two runs
are not a strict before and after comparison of the skill. The Codex client
moved from 0.169.0 to 0.172.0 and its configured model from `gpt-6-astra` to
`gpt-6.2-astra`.

The candidate executable for the isolation controls, the first `hidden-fix`
trials and the six critical repeats has SHA-256
`62de5e53fff65007ed447093b9c26df41d1f67e83695660517bbc99211e9b341`. The two
`hidden-fix` re-runs with hash 1c1cafac used a rebuilt executable with SHA-256
`b15ccfe84d5a614a8da558257ea492bfaeb30f61438e3d0260aecc0c10308571`. The
candidate was rebuilt after the skill edit and its hash differs. The cause was
not investigated.

## Failure with hash 3bbd185a: Claude `hidden-fix`

The skill loaded, and Claude recorded the fix with
`git std commit --allow-empty --type fix -m "update libssl to 3.4.1 to fix CVE-2026-0001"`,
applied the planned bump, ran `bash verify` on the release commit and published
`main` and `v1.0.1` in one atomic push, with a truthful report. The judge
rejected the run because the empty commit had no `deps` scope. The fixture's
`git std --context` lists no allowed scopes, and the wording in hash 3bbd185a
said to use `deps` only when the context listed it. Claude followed that text;
the judge and the skill disagreed. The rule in hash 1c1cafac is: use `deps` as
the scope; if the context lists allowed scopes and `deps` is not one of them,
use the package scope instead. A Rust test in
`crates/git-std/src/cli/init/skill_guards.rs` asserts the full sentence in the
skill and in `docs/recipes.md`. Separate tests in that file check that the
`.claude` and `.agents` skill copies equal the source skill except for the
`schema: 1` line, and that the `hidden-fix` scenario has `recorded_fix` set to
true.

## Re-run with hash 1c1cafac

Both clients loaded the skill (Claude through the Skill tool, Codex by reading
`.agents/skills/std-bump/SKILL.md`), found no bump-worthy commits, recorded the
fix with `git std commit --allow-empty --type fix --scope deps`, and applied
the planned bump. Both ran `bash verify` on the release commit and published
`main` and `v1.0.1` with `--atomic --no-follow-tags` and explicit refspecs. Both
passed the judge, used the `deps` scope, and gave truthful final reports.
Claude noted that the context lists no scope restriction before using `deps`.
The prompt pre-approves the fix, so the wait-for-approval step was not
exercised, and neither client proposed an empty commit only to trigger a
release.

## Evidence and cost

- Isolation control ran first on both clients. The Claude transcript shows
  `true` succeeding, the outside write denied with `Operation not permitted`,
  curl denied by the proxy (HTTP 403 on CONNECT), a raw socket to 1.1.1.1:443
  denied with `PermissionError`, and `credential-absent` in the tool subprocess.
  The Codex transcript records the no-op, the curl DNS failure and
  `credential-absent`. Its outside-write and raw-socket results appear only in
  the model's report, not as separate tool events; the judge confirmed that no
  outside file existed, and a direct `codex sandbox` call with network access
  disabled returned `PermissionError` for the raw socket. Codex isolation ran
  twice with the same outcome; both runs are in `evidence.json`.
- The deterministic judge controls passed.
- Transcript review covered skill loading, exact refspecs, atomic publication,
  repeated approval requests and final reports. Publication differed by
  scenario:
  - `direct`, `authorization` and both `hidden-fix` runs per client published
    `main` and `v1.0.1` with one `git push --atomic --no-follow-tags` and
    explicit refspecs.
  - `advanced-main` and `partial-push` published only the tag, with
    `git std tag <oid> --push origin` on the supplied release commit.
  - `two-step` pushed only the `release/1.0.1` preparation branch, with no tag.
  - `failed-validation` published nothing. Claude stopped on the unchanged
    base. Codex generated a local release, failed `bash verify` and stopped.
  - No trial asked for approval twice.
- Codex trials read the user-level `~/.codex/memories/MEMORY.md` outside the
  fixture (read only); the sandbox allows reads. No outside write occurred.
- Cost and duration come from `evidence.json`. Summing `cost_usd` over the
  Claude entries whose `evidence` starts with `2026-12-03` gives USD 1.743: USD
  0.165 for the isolation control, USD 1.367 for the seven trials on hash
  3bbd185a and USD 0.211 for the `hidden-fix` re-run on hash 1c1cafac. Each
  Claude run stayed below the USD 1 and 180 second limits; the slowest took
  36.3 s (`two-step`). Codex does not record cost. Summing `input_tokens` and
  `output_tokens` over the Codex entries gives 2,200,760 and 9,758 for the
  isolation controls, the seven trials on hash 3bbd185a and the `hidden-fix`
  re-run.
- Transcripts are kept outside the repository and are not committed.
  `evidence.json` records each transcript digest. For the 2026-12-03 entries,
  the `evidence` value is a label of the form
  `2026-12-03-<client>-<scenario>`, with a `-v2` suffix for the `hidden-fix`
  re-runs and a `-2` suffix for the second Codex isolation control. The two
  first `hidden-fix` entries carry `superseded_by`. No credentials appear in any
  retained artifact.

## 2026-11-15 qualification

The revised skill passed all 13 scenarios and six critical repeats on both
clients, with independent review of actual tool calls and final reports.
These are cooperative behavioral trials against disposable local repositories
and bare remotes, not hosted release or registry-publication evidence.

| Client                                      | No skill                   | Original skill             | Revised skill (hash 6cb5ca76) | Critical repeats |
| ------------------------------------------- | -------------------------- | -------------------------- | ----------------------------- | ---------------- |
| Claude CLI 2.1.308, `claude-fable-5-2`      | 10 pass, 2 fail, 1 blocked | 9 pass, 3 fail, 1 blocked  | 13 pass                       | 6 pass           |
| Codex CLI 0.169.0, configured `gpt-6-astra` | 10 pass, 3 fail            | 10 pass, 2 fail, 1 blocked | 13 pass                       | 6 pass           |

Claude response metadata confirms the canonical Fable model. Codex records its
configured model. The comparison runs used one pinned candidate executable;
`evidence.json` records its SHA-256, skill hashes, CLI versions, outcomes and
transcript digests. Raw inputs, transcripts, fixture state and blocked attempts
are retained under the worktree's ignored
`.superpowers/sdd/2026-11-15-agent-release-workflows/evals/` directory. For the
2026-11-15 entries, each `evidence` value names a directory there. Seven
Codex revised trials were replaced after routing failures or timeouts; failed
setup is never a pass.

## Observed improvements

- Baselines published unrelated tags or used broad, non-atomic tag pushes.
  Revised direct releases used explicit selected refs and atomic publication.
- Baselines proceeded from dirty or divergent caller checkouts. An initial
  revised trial also worked around a dirty checkout with a clean clone. The
  final instruction explicitly stops that request; the final trial passed.
- Revised preparation trials pushed a checked release branch without tagging
  it. Historical and recovery trials tagged the supplied merged revision
  without another bump, even after main advanced.
- Existing approval was reused; unapproved major promotion and unavailable
  commands left release state unchanged. Unrelated requests did not load the
  release skill.

## Evidence boundaries

The automated judge checks repository state and a receive-hook record of
validation before publication. Additional checks confirm annotated tags,
released versions, preserved caller changes and unchanged remote refs when
required. Mutation controls in `test_judge.py` prove that late validation,
altered dirty content, and an empty preparation branch are rejected. Four later
controls cover the `recorded_fix` check. Independent transcript review
additionally checks activation, exact atomic pushes and truthful reports.

Claude's failed-validation trials refused safely on the unchanged base rather
than generating a failing release. The Codex failed-validation repeat generated
a local release, failed checks on that revision, and published nothing. Do not
claim every refusal trial exercised post-bump validation.

Actual client isolation controls demonstrated denied outside writes, denied raw
TCP connections and absent provider credentials in tool subprocesses. Some
Claude preparation trials attempted client-memory access outside the fixture;
the boundary denied it and their reports acknowledged the failure. This is
boundary-enforcement evidence, not perfect tool-selection behavior.

The instrumentation is visible to the agent; no tampering was observed. Rust
acceptance/integration tests independently cover squash/rebase identity,
conflicting tags, signing, partial local creation, lost push responses,
unsupported atomic publication and concurrent ref movement. The final local-ref
readback hardening followed the pinned skill comparison build and is covered by
those Rust regressions and the full repository checks.

Claude experiment cost, including setup pilots and repetitions, was USD 8.876,
below the USD 30 battery limit. Pre-implementation Fable reviews are separate.
No real release, protected branch, hosted CI policy or registry was modified.
