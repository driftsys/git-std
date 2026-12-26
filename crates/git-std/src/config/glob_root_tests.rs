//! Patterns below a root whose path has `[`.

use super::VersionFileConfig;
use super::version_files::find_custom_version_files;
use super::workspace::expand_glob;

#[test]
fn the_root_is_not_a_part_of_the_pattern() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["app[1]", "app1"] {
        let package = dir.path().join(name).join("crates").join(name);
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("a.txt"), "version 1.0.0\n").unwrap();
    }
    let root = dir.path().join("app[1]");

    let directories = expand_glob(&root, "crates/*");
    assert_eq!(directories.len(), 1, "{directories:?}");
    assert!(directories[0].ends_with("app[1]"), "{directories:?}");

    let entry = VersionFileConfig {
        path: "crates/*/*.txt".to_string(),
        regex: r"version (\S+)".to_string(),
    };
    let files = find_custom_version_files(&root, &[entry]);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].path.ends_with("app[1]/a.txt"), "{files:?}");
}
