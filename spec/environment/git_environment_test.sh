#!/usr/bin/env bash
# The Cargo tests and the tests of the skill judge must not use the repository
# that GIT_DIR and the other variables of the caller's Git name (#654).
#
# Run with: bash tools/bash_unit spec/environment/git_environment_test.sh

# This test calls Git too, so it must not use the caller's repository either.
# shellcheck disable=SC2046
unset $(git rev-parse --local-env-vars)

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

setup() {
    other="$(mktemp -d)" || exit 1
    git init -q "$other" || exit 1
    git -C "$other" -c user.name=Other -c user.email=other@example.com \
        commit -q --allow-empty -m other || exit 1
}

teardown() {
    [ -z "$other" ] || rm -rf "$other"
}

checksums() {
    (cd "$other" && find . -type f -exec cksum {} + | sort)
}

with_git_variables() {
    cd "$repo_root" &&
        GIT_DIR="$other/.git" \
            GIT_WORK_TREE="$other" \
            GIT_INDEX_FILE="$other/.git/index" \
            GIT_COMMON_DIR="$other/.git" \
            GIT_PREFIX="sub/" \
            GIT_OBJECT_DIRECTORY="$other/.git/objects" \
            "$@" 2>&1
}

# `lint_range` creates repositories and commits, and takes a few seconds.
cargo_test_with_git_variables() {
    with_git_variables cargo test --locked -p git-std --test lint_range
}

judge_test_with_git_variables() {
    with_git_variables python3 -B tests/skills/std-bump/test_judge.py
}

test_cargo_tests_leave_the_repository_of_git_dir_unchanged() {
    local before
    before="$(checksums)"
    assert_not_equals "" "$before" "the other repository must exist"

    assert_matches "test result: ok\. [1-9]" "$(cargo_test_with_git_variables)" \
        "the tests must pass with the Git variables set"

    assert_equals "$before" "$(checksums)" "the other repository must not change"
}

test_judge_tests_leave_the_repository_of_git_dir_unchanged() {
    local before
    before="$(checksums)"
    assert_not_equals "" "$before" "the other repository must exist"

    assert_matches "Ran [1-9][0-9]* tests" "$(judge_test_with_git_variables)" \
        "the tests must run"
    assert "judge_test_with_git_variables" \
        "the tests must pass with the Git variables set"

    assert_equals "$before" "$(checksums)" "the other repository must not change"
}
