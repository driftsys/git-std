//! The files `.githooks/<hook>` and `.githooks/<hook>.off`: whether git-std wrote them, and
//! whether they call git-std for the commands of `.githooks/<hook>.hooks`.

use std::path::Path;

use standard_githooks::{
    ShimVersion, calls_runner, has_carriage_return_after_command, shim_version,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptKind {
    Missing,
    /// The shim that git-std writes. Its comments and its `#!` line can differ.
    Shim,
    /// A shim with a command that git-std no longer has.
    OutdatedShim,
    /// Everything else, for example a script of the user, a link or a directory. git-std
    /// must not change it.
    Custom {
        /// Whether the text contains a call of `git std hook run` for the hook.
        calls_runner: bool,
    },
}

/// A hook file, active or disabled.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HookScript {
    pub(crate) kind: ScriptKind,
    /// Whether the file, or the target of the link, is a file without execute permission.
    pub(crate) lacks_permission: bool,
    /// Whether the `#!` line or the line with the command ends with a carriage return. Not
    /// on Windows.
    pub(crate) has_windows_line_ends: bool,
}

impl HookScript {
    /// Inspect the file `path` of the hook `hook_name`.
    pub(crate) fn read(path: &Path, hook_name: &str) -> Self {
        let mut script = Self {
            kind: ScriptKind::Missing,
            lacks_permission: false,
            has_windows_line_ends: false,
        };
        let Ok(entry) = path.symlink_metadata() else {
            return script;
        };
        script.kind = ScriptKind::Custom {
            calls_runner: false,
        };
        let Some(target) = path.metadata().ok().filter(std::fs::Metadata::is_file) else {
            return script;
        };
        script.lacks_permission = !is_executable(&target);
        let Ok(content) = std::fs::read(path) else {
            return script;
        };
        let text = String::from_utf8_lossy(&content);
        script.has_windows_line_ends = cfg!(unix)
            && (has_carriage_return(&content)
                || has_carriage_return_after_command(&text, hook_name));
        let version = std::str::from_utf8(&content)
            .ok()
            .filter(|_| entry.is_file())
            .and_then(|text| shim_version(text, hook_name));
        script.kind = match version {
            Some(ShimVersion::Current) => ScriptKind::Shim,
            Some(ShimVersion::Outdated) => ScriptKind::OutdatedShim,
            None => ScriptKind::Custom {
                calls_runner: calls_runner(&text, hook_name),
            },
        };
        script
    }

    /// Whether git-std did not write the file.
    pub(crate) fn is_custom(self) -> bool {
        matches!(self.kind, ScriptKind::Custom { .. })
    }

    /// Whether the text calls git-std for the commands of the `.hooks` file.
    pub(crate) fn calls_runner(self) -> bool {
        matches!(
            self.kind,
            ScriptKind::Shim | ScriptKind::Custom { calls_runner: true }
        )
    }

    /// Whether the text calls git-std for the commands of the `.hooks` file, and the file has
    /// no known cause to fail.
    pub(crate) fn is_enabled(self) -> bool {
        self.calls_runner() && !self.lacks_permission && !self.has_windows_line_ends
    }

    /// The state of the hook for the user, if this is its active file.
    pub(crate) fn label(self) -> &'static str {
        match self.kind {
            _ if self.has_windows_line_ends => "Windows line ends",
            ScriptKind::Missing => "disabled",
            _ if self.calls_runner() && self.lacks_permission => "not executable",
            ScriptKind::Shim => "enabled",
            ScriptKind::OutdatedShim => "outdated shim",
            ScriptKind::Custom { calls_runner: true } => "custom script",
            ScriptKind::Custom {
                calls_runner: false,
            } => "custom script, no git-std call",
        }
    }
}

/// Whether the `#!` line of `script` ends with a carriage return.
fn has_carriage_return(script: &[u8]) -> bool {
    let first_line = script.split(|byte| *byte == b'\n').next();
    first_line.is_some_and(|line| line.starts_with(b"#!") && line.ends_with(b"\r"))
}

// Git starts the hook as the user, who normally owns the file.
#[cfg(unix)]
fn is_executable(file: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.permissions().mode() & 0o100 != 0
}

/// Windows has no execute permission.
#[cfg(not(unix))]
fn is_executable(_file: &std::fs::Metadata) -> bool {
    true
}
