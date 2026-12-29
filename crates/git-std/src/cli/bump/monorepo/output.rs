use super::PackageBumpPlan;
use super::commit::build_commit_message;
use crate::app::OutputFormat;
use crate::cli::bump::BumpOptions;
use crate::cli::bump::monorepo_root::RootPlan;
use crate::cli::bump::push::{print_planned_push, push_target};
use crate::config::Scheme;
use crate::contract::ContractMetadata;
use crate::ui;
use serde::Serialize;
use yansi::Paint;

/// JSON schema for a per-package bump plan entry.
#[derive(Serialize)]
struct PackagePlanJson {
    name: String,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_version: Option<String>,
    new_version: String,
    bump_level: String,
    tag: String,
    commit_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    cascade_from: Option<String>,
}

/// JSON schema for the full monorepo bump plan.
#[derive(Serialize)]
struct MonorepoPlanJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_previous_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_tag: Option<String>,
    packages: Vec<PackagePlanJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed_to: Option<String>,
    dry_run: bool,
}

/// Format a bump level as a human-readable reason string.
///
/// When `is_pre1` is true, labels reflect the pre-1.0 downshift
/// (Major→minor, Minor→patch).
fn bump_reason(level: standard_version::BumpLevel, is_pre1: bool) -> &'static str {
    match (level, is_pre1) {
        (standard_version::BumpLevel::Major, true) => "minor \u{2014} breaking change (pre-1.0)",
        (standard_version::BumpLevel::Minor, true) => "patch \u{2014} new feature (pre-1.0)",
        (standard_version::BumpLevel::Patch, true) => "patch \u{2014} bug fix",
        (standard_version::BumpLevel::Major, false) => "major \u{2014} breaking change",
        (standard_version::BumpLevel::Minor, false) => "minor \u{2014} new feature",
        (standard_version::BumpLevel::Patch, false) => "patch \u{2014} bug fix",
    }
}

/// JSON output schema for the monorepo bump result.
#[derive(Serialize)]
struct MonorepoBumpResultJson {
    #[serde(flatten)]
    metadata: ContractMetadata,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_previous_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    root_tag: Option<String>,
    packages: Vec<PackagePlanJson>,
    synced_locks: Vec<String>,
    changelog: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed_to: Option<String>,
    dry_run: bool,
}

/// Emit the final result as JSON, or else the push command, if there is one.
pub(super) fn emit_result(
    opts: &BumpOptions,
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    all_synced_locks: Vec<String>,
    push_command: Option<String>,
) {
    if opts.format == OutputFormat::Json {
        let commit_msg = if !opts.no_commit {
            Some(build_commit_message(root_plan, package_plans))
        } else {
            None
        };
        let result = MonorepoBumpResultJson {
            metadata: ContractMetadata::current(),
            status: "applied",
            root_version: root_plan.as_ref().map(|r| r.new_version.clone()),
            root_previous_version: root_plan.as_ref().and_then(|r| r.prev_version.clone()),
            root_tag: if !opts.no_commit && !opts.no_tag {
                root_plan.as_ref().map(|r| r.tag.clone())
            } else {
                None
            },
            packages: package_plans
                .iter()
                .map(|p| PackagePlanJson {
                    name: p.name.clone(),
                    path: p.path.clone(),
                    previous_version: p.prev_version.clone(),
                    new_version: p.new_version.clone(),
                    bump_level: format!("{:?}", p.bump_level).to_lowercase(),
                    tag: p.tag_name.clone(),
                    commit_count: p.raw_commits.len(),
                    cascade_from: p.cascade_from.clone(),
                })
                .collect(),
            synced_locks: all_synced_locks,
            changelog: !opts.skip_changelog,
            commit: commit_msg,
            pushed_to: push_target(opts).map(String::from),
            dry_run: false,
        };
        println!(
            "{}",
            serde_json::to_string(&result).expect("serializable result struct")
        );
    } else {
        ui::blank();
        if let Some(command) = push_command {
            ui::info(&format!("Push with: {command}"));
        }
        ui::blank();
    }
}

/// Print the monorepo bump plan as human-readable text.
pub(super) fn print_plan_text(
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    tag_prefix: &str,
    opts: &BumpOptions,
) {
    ui::blank();

    if let Some(root) = root_plan {
        let prev = root.current_version.as_deref().unwrap_or("none");
        ui::heading(
            "Root: ",
            &format!(
                "{} (tag: {})",
                format!("{prev} \u{2192} {}", root.new_version).bold(),
                format!("{tag_prefix}{}", root.new_version).bold(),
            ),
        );
    }

    if !package_plans.is_empty() {
        ui::blank();
        ui::heading("Packages:", "");
        for plan in package_plans {
            let prev = plan.current_version.as_deref().unwrap_or("none");
            let is_pre1 = plan
                .current_version
                .as_ref()
                .and_then(|v| semver::Version::parse(v).ok())
                .is_none_or(|v| v.major == 0);
            let reason = match (&plan.cascade_from, opts.release_as.as_deref()) {
                (Some(source), _) => format!("patch — dependency cascade from {source}"),
                (None, Some(level)) => format!("forced {}", level.to_ascii_lowercase()),
                (None, None) if plan.scheme == Scheme::Patch => "patch".to_string(),
                (None, None) => bump_reason(plan.bump_level, is_pre1).to_string(),
            };
            ui::info(&format!(
                "{}: {} ({})",
                plan.name.bold(),
                format!("{prev} \u{2192} {}", plan.new_version).bold(),
                reason,
            ));
            ui::detail(&format!(
                "tag: {}  ({} commit{})",
                plan.tag_name,
                plan.raw_commits.len(),
                if plan.raw_commits.len() == 1 { "" } else { "s" },
            ));
        }
    }

    if opts.push.is_some() {
        ui::blank();
        print_planned_push(opts);
    }

    ui::blank();
}

/// Print the monorepo bump plan as JSON.
pub(super) fn print_plan_json(
    root_plan: &Option<RootPlan>,
    package_plans: &[PackageBumpPlan],
    opts: &BumpOptions,
) {
    let result = MonorepoPlanJson {
        metadata: ContractMetadata::current(),
        status: "planned",
        root_version: root_plan.as_ref().map(|r| r.new_version.clone()),
        root_previous_version: root_plan.as_ref().and_then(|r| r.prev_version.clone()),
        root_tag: root_plan.as_ref().map(|r| r.tag.clone()),
        packages: package_plans
            .iter()
            .map(|p| PackagePlanJson {
                name: p.name.clone(),
                path: p.path.clone(),
                previous_version: p.prev_version.clone(),
                new_version: p.new_version.clone(),
                bump_level: format!("{:?}", p.bump_level).to_lowercase(),
                tag: p.tag_name.clone(),
                commit_count: p.raw_commits.len(),
                cascade_from: p.cascade_from.clone(),
            })
            .collect(),
        pushed_to: push_target(opts).map(String::from),
        dry_run: true,
    };
    println!(
        "{}",
        serde_json::to_string(&result).expect("serializable plan struct")
    );
}
