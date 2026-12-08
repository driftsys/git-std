#!/usr/bin/env bash
# The Cargo tests must not use the repository that GIT_DIR names (#654).
#
# Run with: bash tools/bash_unit spec/environment/git_environment_test.sh

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

setup() {
    other="$(mktemp -d)"
    git init -q "$other"
    git -C "$other" -c user.name=Other -c user.email=other@example.com \
        commit -q --allow-empty -m other
}

teardown() {
    rm -rf "$other"
}

checksums() {
    (cd "$other" && find . -type f -exec cksum {} + | sort)
}

test_cargo_tests_leave_the_repository_of_git_dir_unchanged() {
    local before
    before="$(checksums)"

    # `lint_range` creates repositories and commits, and takes a few seconds.
    assert "cd '$repo_root' && GIT_DIR='$other/.git' cargo test --locked -q -p git-std --test lint_range" \
        "the tests must pass with GIT_DIR set"

    assert_equals "$before" "$(checksums)" "the other repository must not change"
}
