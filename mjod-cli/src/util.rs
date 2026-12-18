use crate::manifest::ModInfo;
use crate::profiles::{ProfileStore, ProjectProfile, ResolvedProject, validate_project_path};
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

pub fn resolve_project(profile_override: Option<&str>) -> Result<ResolvedProject> {
    let cwd = std::env::current_dir().context("Failed to read current working directory")?;
    let store = ProfileStore::load()?;
    resolve_project_with_store(&cwd, profile_override, &store)
}

fn resolve_project_with_store(
    cwd: &Path,
    profile_override: Option<&str>,
    store: &ProfileStore,
) -> Result<ResolvedProject> {
    if let Some(name) = profile_override {
        let profile = store
            .profiles
            .get(name)
            .with_context(|| format!("Profile '{name}' does not exist; run 'mjod profile list'"))?
            .clone();
        validate_project_path(&profile.path)
            .with_context(|| format!("Profile '{name}' does not point to a valid mod project"))?;
        return Ok(ResolvedProject {
            path: profile.path.clone(),
            profile: Some(profile),
        });
    }

    if cwd.join("mod.json").is_file() || cwd.join("mod.toml").is_file() {
        let profile = match store.active.as_deref() {
            Some(name) => {
                let profile = store.profiles.get(name).with_context(|| {
                    format!("Active profile '{name}' is missing from profiles.json")
                })?;
                if same_existing_directory(&cwd, &profile.path) {
                    Some(profile.clone())
                } else {
                    None
                }
            }
            None => None,
        };
        return Ok(ResolvedProject {
            path: cwd.to_path_buf(),
            profile,
        });
    }

    if let Some(name) = store.active.as_deref() {
        let profile = store
            .profiles
            .get(name)
            .with_context(|| format!("Active profile '{name}' is missing from profiles.json"))?
            .clone();
        validate_project_path(&profile.path).with_context(|| {
            format!("Active profile '{name}' does not point to a valid mod project")
        })?;
        return Ok(ResolvedProject {
            path: profile.path.clone(),
            profile: Some(profile),
        });
    }

    bail!(
        "Current directory {} is not a mod project (no mod.json or mod.toml), and no active profile is set. Run 'mjod profile add <name> <path>' or 'mjod profile use <name>'.",
        cwd.display()
    )
}

fn same_existing_directory(left: &Path, right: &Path) -> bool {
    if !right.is_dir() {
        return false;
    }
    left == right
        || matches!(
            (left.canonicalize(), right.canonicalize()),
            (Ok(left), Ok(right)) if left == right
        )
}

#[cfg(test)]
mod profile_resolution_tests {
    use super::resolve_project_with_store;
    use crate::profiles::{ProfileStore, ProjectProfile};
    use anyhow::Result;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Result<Self> {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir().join(format!(
                "mjod-profile-resolution-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir_all(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn create_project(root: &Path, name: &str) -> Result<PathBuf> {
        let project = root.join(name);
        fs::create_dir_all(&project)?;
        fs::write(project.join("mod.json"), "{}")?;
        fs::write(project.join("Cargo.toml"), "[package]")?;
        Ok(project)
    }

    #[test]
    fn resolves_current_directory_before_active_profile_and_applies_matching_settings() -> Result<()>
    {
        let temp = TestDirectory::new()?;
        let current = create_project(&temp.0, "current")?;
        let other = create_project(&temp.0, "other")?;
        let output = temp.0.join("mods");
        let mut store = ProfileStore {
            active: Some("saved".to_owned()),
            profiles: BTreeMap::new(),
        };
        store.profiles.insert(
            "saved".to_owned(),
            ProjectProfile {
                path: current.clone(),
                mods_dir: Some(output.clone()),
                release: true,
            },
        );
        store.profiles.insert(
            "other-profile".to_owned(),
            ProjectProfile {
                path: other.clone(),
                mods_dir: None,
                release: false,
            },
        );

        let from_current = resolve_project_with_store(&current, None, &store)?;
        assert_eq!(from_current.path, current);
        assert_eq!(
            from_current.profile.and_then(|profile| profile.mods_dir),
            Some(output)
        );

        let from_elsewhere = resolve_project_with_store(&temp.0, None, &store)?;
        assert_eq!(from_elsewhere.path, current);
        assert!(from_elsewhere.profile.is_some());

        let overridden = resolve_project_with_store(&current, Some("other-profile"), &store)?;
        assert_eq!(overridden.path, other);

        store.profiles.get_mut("saved").expect("test profile").path = other.clone();
        let current_wins = resolve_project_with_store(&current, None, &store)?;
        assert_eq!(current_wins.path, current);
        assert!(current_wins.profile.is_none());

        Ok(())
    }
}

pub fn effective_release(requested_release: bool, profile: Option<&ProjectProfile>) -> bool {
    requested_release || profile.is_some_and(|profile| profile.release)
}

pub fn selected_mods_dir(
    project: &ResolvedProject,
    config: &crate::config::MjodConfig,
) -> Result<PathBuf> {
    match project
        .profile
        .as_ref()
        .and_then(|profile| profile.mods_dir.as_ref())
    {
        Some(path) => Ok(path.clone()),
        None => crate::config::resolved_mods_dir(config),
    }
}

pub fn build_profile(release: bool) -> &'static str {
    if release { "release" } else { "debug" }
}

pub fn archive_path(project: &Path, entry_point: &str, requested: Option<&Path>) -> PathBuf {
    let entry_point = if project.join("mod.toml").is_file() {
        if let Ok(cargo_toml) = fs::read_to_string(project.join("Cargo.toml")) {
            if let Ok(cargo) = toml::from_str::<toml::Value>(&cargo_toml) {
                cargo
                    .get("package")
                    .and_then(toml::Value::as_table)
                    .and_then(|package| package.get("name"))
                    .and_then(toml::Value::as_str)
                    .map(|name| name.replace('-', "_"))
                    .unwrap_or_else(|| entry_point.to_owned())
            } else {
                entry_point.to_owned()
            }
        } else {
            entry_point.to_owned()
        }
    } else {
        entry_point.to_owned()
    };
    match requested {
        Some(path) if path.extension().is_some() => path.to_path_buf(),
        Some(path) => path.join(format!("{entry_point}.mjod")),
        None => project.join(format!("{entry_point}.mjod")),
    }
}

pub fn package(project: &Path, manifest: &ModInfo, release: bool, output: &Path) -> Result<()> {
    let native_manifest = project.join("mod.toml");
    let mut entries = if native_manifest.is_file() {
        let cargo_toml = fs::read_to_string(project.join("Cargo.toml"))
            .context("Failed to read mod Cargo.toml")?;
        let cargo: toml::Value =
            toml::from_str(&cargo_toml).context("Failed to parse mod Cargo.toml")?;
        let package_name = cargo
            .get("package")
            .and_then(toml::Value::as_table)
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
            .context("Cargo.toml is missing package.name")?;
        let dll_stem = package_name.replace('-', "_");
        let profile_dir = project.join("target").join(build_profile(release));
        vec![
            (
                format!("{dll_stem}.dll"),
                profile_dir.join(format!("{dll_stem}.dll")),
            ),
            (
                format!("{dll_stem}.toml"),
                profile_dir.join(format!("{dll_stem}.toml")),
            ),
        ]
    } else {
        let dll_stem = manifest.entry_point.clone();
        vec![(
            format!("{dll_stem}.dll"),
            project
                .join("target")
                .join(build_profile(release))
                .join(format!("{dll_stem}.dll")),
        )]
    };

    // Always include mod.json in the archive
    let mod_json_path = project.join("mod.json");
    if mod_json_path.is_file() {
        entries.insert(0, ("mod.json".to_owned(), mod_json_path));
    }

    let dll_path = entries
        .iter()
        .find(|(_, path)| path.extension().is_some_and(|extension| extension == "dll"))
        .map(|(_, path)| path)
        .context("Package has no DLL entry")?;
    if !dll_path.is_file() {
        bail!(
            "Built DLL not found at {}. Build the project first.",
            dll_path.display()
        );
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create output directory {}", parent.display()))?;
    }
    let output_file = File::create(output)
        .with_context(|| format!("Failed to create archive {}", output.display()))?;
    let mut archive = zip::ZipWriter::new(output_file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (archive_name, source_path) in entries {
        archive
            .start_file(&archive_name, options)
            .with_context(|| format!("Failed to add {archive_name} to archive"))?;
        let mut source = File::open(&source_path)
            .with_context(|| format!("Failed to open {}", source_path.display()))?;
        std::io::copy(&mut source, &mut archive)
            .with_context(|| format!("Failed to write {}", source_path.display()))?;
    }
    archive
        .finish()
        .context("Failed to finalize .mjod archive")?;
    println!("Created {}", output.display());
    Ok(())
}

pub fn copy_archive(source: &Path, destination_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(destination_dir).with_context(|| {
        format!(
            "Failed to create mods directory {}",
            destination_dir.display()
        )
    })?;
    let filename = source.file_name().context("Archive path has no filename")?;
    let destination = destination_dir.join(filename);
    fs::copy(source, &destination).with_context(|| {
        format!(
            "Failed to deploy {} to {}",
            source.display(),
            destination.display()
        )
    })?;
    println!("Deployed {}", destination.display());
    Ok(destination)
}

pub fn read_zip_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<Vec<u8>> {
    let mut entry = archive
        .by_name(name)
        .with_context(|| format!("Archive is missing root entry '{name}'"))?;
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .with_context(|| format!("Failed to read archive entry '{name}'"))?;
    Ok(bytes)
}

pub fn write_text(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    let mut file =
        File::create(path).with_context(|| format!("Failed to create {}", path.display()))?;
    file.write_all(content.as_bytes())
        .with_context(|| format!("Failed to write {}", path.display()))
}
