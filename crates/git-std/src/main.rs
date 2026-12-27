use std::io::IsTerminal;

use clap::{CommandFactory, Parser};

pub mod app;
mod cli;
mod config;
mod contract;
pub mod ecosystem;
mod git;
pub mod ui;

use app::*;
use cli::project_config::report_format;
use config::UnknownKeys;

fn main() {
    // SAFETY: the process has only this thread.
    unsafe {
        git::resolve_work_tree();
        git::complete_hook_environment();
    }

    let raw_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // git-std starts its own background update check with only this argument.
    if raw_args.len() == 2 && raw_args[1] == "--update-check-bg" {
        cli::update_check::run_background_check();
        return;
    }

    let cli = match Cli::try_parse_from(&raw_args) {
        Ok(cli) => cli,
        Err(error) => {
            let exit_code = error.exit_code();
            let message = error.to_string();
            if exit_code != 0 {
                match requested_machine_format(&raw_args) {
                    Some("sarif") if raw_args.iter().any(|arg| arg == "lint") => {
                        cli::lint::run_usage_error_sarif(&message);
                    }
                    Some("json") => {
                        contract::print_json_error(contract::Diagnostic::operational(
                            "GITSTD-INVALID-ARGUMENT",
                            &message,
                        ));
                    }
                    _ => {}
                }
            }
            let _ = error.print();
            if error.kind() == clap::error::ErrorKind::DisplayVersion {
                cli::update_check::print_update_hint();
            }
            std::process::exit(exit_code);
        }
    };

    // Configure yansi colour output based on --color flag.
    match cli.color {
        ColorWhen::Always => yansi::enable(),
        ColorWhen::Never => yansi::disable(),
        ColorWhen::Auto => {
            if !std::io::stdout().is_terminal() {
                yansi::disable();
            }
        }
    }

    if cli.update {
        std::process::exit(cli::update_check::run_self_update());
    }

    // Handle --completions before subcommand dispatch so it works without a subcommand.
    if let Some(shell) = cli.completions {
        let mut cmd = Cli::command();
        clap_complete::generate(shell, &mut cmd, "git-std", &mut std::io::stdout());
        print!("{}", cli::completions::git_subcommand_wrapper(shell));
        return;
    }

    // Handle --context before subcommand dispatch so it works without a subcommand.
    if cli.context {
        let cwd = std::env::current_dir().unwrap_or_default();
        let code = cli::context::run(&cwd, cli.format);
        std::process::exit(code);
    }

    let command = match cli.command {
        Some(cmd) => cmd,
        None => {
            // No subcommand and no --completions: print help.
            let mut cmd = Cli::command();
            cmd.print_help().ok();
            println!();
            std::process::exit(2);
        }
    };

    let is_machine_contract = matches!(
        &command,
        Command::Bump { dry_run: true, .. }
            | Command::Bump {
                format: OutputFormat::Json,
                ..
            }
            | Command::Registry { .. }
            | Command::Doctor {
                format: OutputFormat::Json,
            }
            | Command::Version {
                format: OutputFormat::Json,
                ..
            }
            | Command::Lint {
                format: LintOutputFormat::Json | LintOutputFormat::Sarif,
                ..
            }
            | Command::Hook {
                subcommand: HookCommand::Run {
                    format: OutputFormat::Json,
                    ..
                } | HookCommand::List {
                    format: OutputFormat::Json,
                },
            }
    );
    if !is_machine_contract {
        cli::update_check::maybe_spawn_background_check();
    }

    let code = match command {
        Command::Lint {
            message,
            file,
            range,
            strict,
            format,
        } => {
            let root = project_root();
            let project_config = load_config(&root, format, 2, UnknownKeys::Report);
            let effective_strict = strict || project_config.strict;
            let lint_config = project_config.to_lint_config(strict, &root);
            let lint_ref = if effective_strict {
                Some(&lint_config)
            } else {
                None
            };

            if let Some(path) = file {
                cli::lint::run_file(&path, lint_ref, format)
            } else if let Some(range) = range {
                cli::lint::run_range(&range, lint_ref, format)
            } else if message.as_deref() == Some("-") {
                cli::lint::run_stdin(lint_ref, format)
            } else if let Some(message) = message {
                cli::lint::run(&message, lint_ref, format)
            } else {
                match format {
                    LintOutputFormat::Json => {
                        contract::print_json_error(contract::Diagnostic::operational(
                            "GITSTD-INVALID-ARGUMENT",
                            "no lint input provided",
                        ))
                    }
                    LintOutputFormat::Sarif => cli::lint::run_no_input(format),
                    LintOutputFormat::Text => {
                        ui::error("no input provided");
                        ui::info("usage: git std lint <message>");
                        ui::info("       git std lint -");
                        ui::info("       git std lint --file <path>");
                        ui::info("       git std lint --range <from..to>");
                        2
                    }
                }
            }
        }
        Command::Commit {
            commit_type,
            scope,
            message,
            body,
            breaking,
            dry_run,
            amend,
            allow_empty,
            sign,
            all,
            footer,
            signoff,
        } => {
            let project_config = load_config(
                &project_root(),
                LintOutputFormat::Text,
                1,
                UnknownKeys::Report,
            );
            let opts = cli::commit::CommitOptions {
                commit_type,
                scope,
                message,
                body,
                breaking,
                dry_run,
                amend,
                allow_empty,
                sign,
                all,
                footer,
                signoff,
            };
            cli::commit::run_interactive(&project_config, &opts)
        }
        Command::Changelog {
            full,
            write,
            range,
            package,
        } => {
            let project_config = load_config(
                &project_root(),
                LintOutputFormat::Text,
                1,
                UnknownKeys::Report,
            );
            let changelog_config = project_config.to_changelog_config();
            let opts = cli::changelog::ChangelogOptions {
                full,
                write,
                range,
                package,
                monorepo: project_config.monorepo,
                tag_prefix: project_config.versioning.tag_prefix.clone(),
            };
            cli::changelog::run(&project_config, &changelog_config, &opts)
        }
        Command::Bump {
            dry_run,
            prerelease,
            release_as,
            first_release,
            first_major_release,
            no_tag,
            no_commit,
            skip_changelog,
            sign,
            force,
            stable,
            minor,
            format,
            packages,
            push,
            yes,
            expect_plan,
        } => {
            // A release must not use a file of which a key has no effect.
            let project_config =
                load_config(&project_root(), report_format(format), 2, UnknownKeys::Stop);
            let stable = stable.map(|s| if s.is_empty() { None } else { Some(s) });
            let opts = cli::bump::BumpOptions {
                dry_run,
                prerelease,
                release_as,
                first_release,
                first_major_release,
                no_tag,
                no_commit,
                skip_changelog,
                sign,
                force,
                stable,
                minor,
                format,
                packages,
                push,
                yes,
                expect_plan,
            };
            cli::bump::run(&project_config, &opts)
        }
        Command::Tag {
            commit,
            dry_run,
            packages,
            branch,
            sign,
            push,
            format,
        } => cli::tag::run(&cli::tag::TagOptions {
            commit,
            dry_run,
            packages,
            branch,
            sign,
            push,
            format,
        }),
        Command::Init { force, refresh } => cli::init::run(force, refresh),
        Command::Bootstrap { dry_run } => cli::bootstrap::run(dry_run),
        Command::Lfs { subcommand } => match subcommand {
            LfsCommand::Install => cli::lfs::install(),
        },
        Command::Hook { subcommand } => match subcommand {
            HookCommand::Run { hook, args, format } => cli::hook::run(&hook, &args, format),
            HookCommand::List { format } => cli::hook::list(format),
            HookCommand::Enable { hook } => cli::hook::enable(&hook),
            HookCommand::Disable { hook } => cli::hook::disable(&hook),
        },
        Command::Doctor { format } => {
            let cwd = std::env::current_dir().unwrap_or_default();
            cli::doctor::run(&cwd, format)
        }
        Command::Registry { format } => {
            let project_config = load_config(
                &project_root(),
                report_format(format),
                2,
                UnknownKeys::Report,
            );
            cli::registry::run(&project_config, format)
        }
        Command::Version {
            describe,
            next,
            label,
            code,
            format,
        } => {
            let project_config = load_config(
                &project_root(),
                report_format(format),
                1,
                UnknownKeys::Report,
            );
            let opts = cli::version::VersionOptions {
                describe,
                next,
                label,
                code,
                format,
            };
            cli::version::run(&project_config, &opts)
        }
    };

    cli::update_check::print_update_hint();
    std::process::exit(code);
}

/// Load the configuration of `root`, or end the process if the file exists and
/// cannot be used.
fn load_config(
    root: &std::path::Path,
    format: LintOutputFormat,
    text_exit: i32,
    unknown_keys: UnknownKeys,
) -> config::ProjectConfig {
    cli::project_config::load(root, format, text_exit, unknown_keys).unwrap_or_else(|code| {
        cli::update_check::print_update_hint();
        std::process::exit(code);
    })
}

/// The root of the work tree, or the current directory outside a work tree.
fn project_root() -> std::path::PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    git::workdir(&cwd).unwrap_or(cwd)
}

fn requested_machine_format(args: &[std::ffi::OsString]) -> Option<&'static str> {
    for (index, argument) in args.iter().enumerate() {
        let argument = argument.to_string_lossy();
        if let Some(value) = argument.strip_prefix("--format=") {
            return match value {
                "json" => Some("json"),
                "sarif" => Some("sarif"),
                _ => None,
            };
        }
        if argument == "--format" {
            return args
                .get(index + 1)
                .and_then(|value| value.to_str())
                .and_then(|value| match value {
                    "json" => Some("json"),
                    "sarif" => Some("sarif"),
                    _ => None,
                });
        }
    }
    None
}
