//! Stop releases that would write different versions in one built-in file.

use std::path::Path;

use crate::config::{ProjectConfig, without_dots};

use super::BumpOptions;
use super::current_version::released_files;
use super::error::machine_or_human_error;
use super::monorepo::PackageBumpPlan;

/// Refuse packages in one directory that would overwrite each other's version.
pub(super) fn refuse_shared_version_file(
    workdir: &Path,
    config: &ProjectConfig,
    opts: &BumpOptions,
    plans: &[PackageBumpPlan],
) -> Result<(), i32> {
    for (index, first) in plans.iter().enumerate() {
        for second in &plans[index + 1..] {
            if first.new_version == second.new_version
                || without_dots(Path::new(&first.path)) != without_dots(Path::new(&second.path))
            {
                continue;
            }
            if let Some(file) = released_files(workdir, config, &[&first.name], false).first() {
                let path = file.path.strip_prefix(workdir).unwrap_or(&file.path);
                let message = format!(
                    "the packages '{}' and '{}' have the same directory and would write \
                     different versions in {}: {} and {} (give each package its own directory)",
                    first.name,
                    second.name,
                    path.display(),
                    first.new_version,
                    second.new_version
                );
                return Err(machine_or_human_error(opts, "GITSTD-BUMP-PLAN", message, 2));
            }
        }
    }
    Ok(())
}
