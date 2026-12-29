use snapbox::cmd::{Command, OutputAssert};

/// Both streams must be text, also a stream without a snapshot.
#[track_caller]
pub fn assert_text(command: Command) -> OutputAssert {
    let result = command.assert();
    let output = result.get_output();
    std::str::from_utf8(&output.stdout).expect("stdout must be UTF-8");
    std::str::from_utf8(&output.stderr).expect("stderr must be UTF-8");
    result
}
