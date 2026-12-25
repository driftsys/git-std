#!/usr/bin/env bash
# Tests for install.sh pure functions.
#
# Run with: bash tools/bash_unit tests/install_test.sh
#
# Sourcing install.sh loads the helper functions without executing main()
# because the guard at the bottom only runs main() when BASH_SOURCE[0] is
# unset (piped via stdin) or equals $0 (executed as a script).

# shellcheck source=../install.sh
. "$(git rev-parse --show-toplevel)/install.sh"

# ── detect_target ─────────────────────────────────────────────────────────────

test_detect_linux_x86_64() {
    uname() { case "$1" in -s) echo "Linux" ;; -m) echo "x86_64" ;; esac }
    export -f uname
    assert_equals "x86_64-unknown-linux-musl" "$(detect_target)"
}

test_detect_linux_aarch64() {
    uname() { case "$1" in -s) echo "Linux" ;; -m) echo "aarch64" ;; esac }
    export -f uname
    assert_equals "aarch64-unknown-linux-musl" "$(detect_target)"
}

test_detect_macos_x86_64() {
    uname() { case "$1" in -s) echo "Darwin" ;; -m) echo "x86_64" ;; esac }
    export -f uname
    assert_equals "x86_64-apple-darwin" "$(detect_target)"
}

test_detect_macos_arm64() {
    uname() { case "$1" in -s) echo "Darwin" ;; -m) echo "arm64" ;; esac }
    export -f uname
    assert_equals "aarch64-apple-darwin" "$(detect_target)"
}

test_detect_unsupported_os_fails() {
    uname() { case "$1" in -s) echo "Windows_NT" ;; -m) echo "x86_64" ;; esac }
    export -f uname
    assert_fails "detect_target"
}

test_detect_unsupported_arch_fails() {
    uname() { case "$1" in -s) echo "Linux" ;; -m) echo "riscv64" ;; esac }
    export -f uname
    assert_fails "detect_target"
}

# ── URL construction ───────────────────────────────────────────────────────────
# Regression guard for #187 (missing .tar.gz extension).

test_download_url_is_the_release_asset() {
    assert_equals \
        "https://github.com/driftsys/git-std/releases/download/v0.11.10/git-std-x86_64-apple-darwin.tar.gz" \
        "$(download_url v0.11.10 x86_64-apple-darwin)"
}

# ── requests ──────────────────────────────────────────────────────────────────

# Run the script with a `curl` that writes its arguments to a file and fails.
# Uses /bin/bash, which is Bash 3.2 on macOS.
curl_arguments() {
    local script fake_bin
    script="$(git rev-parse --show-toplevel)/install.sh"
    fake_bin="$(mktemp -d)"
    printf '#!/bin/sh\nprintf "%%s\\n" "$@" >> "$CURL_LOG"\nexit 22\n' > "$fake_bin/curl"
    chmod +x "$fake_bin/curl"
    CURL_LOG="$fake_bin/log" PATH="$fake_bin:$PATH" GITHUB_TOKEN="$1" \
        /bin/bash "$script" >/dev/null 2>&1
    cat "$fake_bin/log"
    rm -rf "$fake_bin"
}

test_release_request_without_token_has_no_header() {
    assert_equals \
        $'-sSf\nhttps://api.github.com/repos/driftsys/git-std/releases/latest' \
        "$(curl_arguments "")"
}

test_release_request_with_token_has_the_header() {
    assert_equals \
        $'-sSf\n-H\nAuthorization: Bearer example\nhttps://api.github.com/repos/driftsys/git-std/releases/latest' \
        "$(curl_arguments example)"
}

# ── piped invocation (curl | bash) ────────────────────────────────────────────
# Regression guard: when the script is fed via stdin (the documented
# `curl … | bash` install path), BASH_SOURCE[0] is unset. Combined with
# `set -u` this used to fail with "BASH_SOURCE[0]: unbound variable" before
# main() ever ran.

test_piped_invocation_does_not_fail_on_unbound_bash_source() {
    local script
    script="$(git rev-parse --show-toplevel)/install.sh"

    # Replace main() with a no-op so the test does not perform a real install.
    # Capture stderr; the bug surfaces as a bash error, not via main's exit code.
    local stderr
    stderr="$(sed 's/^main() {$/main() { return 0; }\n_orig_main() {/' "$script" \
        | bash 2>&1 >/dev/null)"

    assert_equals "" "$stderr" \
        "piped invocation produced bash errors: $stderr"
}

# ── sha256_check ──────────────────────────────────────────────────────────────

test_sha256_check_valid_file_passes() {
    local tmp
    tmp="$(mktemp -d)"
    echo "test archive content" > "$tmp/archive.tar.gz"
    (
        cd "$tmp"
        if command -v sha256sum >/dev/null 2>&1; then
            sha256sum archive.tar.gz > archive.tar.gz.sha256
        else
            shasum -a 256 archive.tar.gz > archive.tar.gz.sha256
        fi
        sha256_check archive.tar.gz.sha256
    )
    rm -rf "$tmp"
}

test_sha256_check_tampered_file_fails() {
    local tmp
    tmp="$(mktemp -d)"
    echo "original content" > "$tmp/archive.tar.gz"
    (
        cd "$tmp"
        if command -v sha256sum >/dev/null 2>&1; then
            sha256sum archive.tar.gz > archive.tar.gz.sha256
        else
            shasum -a 256 archive.tar.gz > archive.tar.gz.sha256
        fi
    )
    # assert and assert_fails evaluate their argument inside parentheses. Do not add
    # more: bash reads a leading "((" as arithmetic. The single quotes keep the path
    # out of the evaluated text.
    assert 'cd "$tmp" && sha256_check archive.tar.gz.sha256'
    echo "tampered content" > "$tmp/archive.tar.gz"
    assert_fails 'cd "$tmp" && sha256_check archive.tar.gz.sha256'
    rm -rf "$tmp"
}
