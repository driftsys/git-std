use serde::Serialize;

use crate::contract::ContractMetadata;

use super::contract::BumpContract;
use super::version_facts::{VersionMismatch, VersionObservation};

/// JSON description of one version-file update.
#[derive(Serialize)]
pub(super) struct UpdatedFileJson {
    pub(super) path: String,
    pub(super) old_version: String,
    pub(super) new_version: String,
}

impl UpdatedFileJson {
    /// A manifest in which only dependencies change. It has no old version, as
    /// a root manifest with changed `[workspace.dependencies]`.
    pub(super) fn only_dependencies(manifest: &str, new_version: &str) -> Self {
        Self {
            path: manifest.to_string(),
            old_version: String::new(),
            new_version: new_version.to_string(),
        }
    }
}

/// Versioned JSON output shared by bump planning and apply.
#[derive(Serialize)]
pub(super) struct BumpResultJson {
    #[serde(flatten)]
    pub(super) metadata: ContractMetadata,
    pub(super) status: &'static str,
    #[serde(flatten)]
    pub(super) contract: BumpContract,
    pub(super) version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) previous_version: Option<String>,
    pub(super) tag: Option<String>,
    pub(super) updated_files: Vec<UpdatedFileJson>,
    pub(super) synced_locks: Vec<String>,
    pub(super) changelog: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pushed_to: Option<String>,
    pub(super) version_observations: Vec<VersionObservation>,
    pub(super) version_mismatches: Vec<VersionMismatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) commit_oid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tag_oid: Option<String>,
    pub(super) dry_run: bool,
}

/// Print the JSON document of a bump that has nothing to do.
pub(super) fn print_skipped(reason: &str) {
    let metadata = ContractMetadata::current();
    println!(
        "{}",
        serde_json::json!({
            "schema_version": metadata.schema_version,
            "tool_version": metadata.tool_version,
            "status": "skipped",
            "reason": reason
        })
    );
}
