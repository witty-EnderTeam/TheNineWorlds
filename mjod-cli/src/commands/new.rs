use crate::config::MjodConfig;
use crate::manifest::ModInfo;
use crate::util::write_text;
use anyhow::{Context, Result, bail};
use clap::Args;
use serde_json::{Map, Value};
use std::io::{self, Write};

#[derive(Args)]
pub struct NewArgs {}

pub fn run(_: NewArgs) -> Result<()> {
    println!("Create a TheNineWorlds mod project");
    let name = prompt("Mod display name", None)?;
    let suggested_entry = to_snake_case(&name);
    let requested_entry = prompt("entry_point / crate name", Some(&suggested_entry))?;
    let entry_point = to_snake_case(&requested_entry);
    if entry_point.is_empty()
        || !entry_point.as_bytes()[0].is_ascii_alphabetic() && !entry_point.starts_with('_')
    {
        bail!("Could not derive a valid Rust crate name from '{requested_entry}'");
    }
    let version = prompt("Version", Some("0.1.0"))?;
    let author = prompt("Author", Some(""))?;
    let description = prompt("Description", Some(""))?;
    let config = MjodConfig::load()?;
    let bevy_default = config.default_bevy_version.as_deref().unwrap_or("0.15");
    let bevy_version = prompt("Bevy version", Some(bevy_default))?;
    let subdirectory = prompt_yes_no("Create a subdirectory for this project?", true)?;
    let project = if subdirectory {
        std::env::current_dir()
            .context("Failed to read current working directory")?
            .join(&entry_point)
    } else {
        std::env::current_dir().context("Failed to read current working directory")?
    };
    if project.join("Cargo.toml").exists()
        || project.join("mod.json").exists()
        || project.join("src").join("lib.rs").exists()
    {
        bail!(
            "A generated project file already exists in {}",
            project.display()
        );
    }
    let settings = prompt_settings()?;
    let create_changelog = prompt_yes_no("Create starter changelog.md?", true)?;
    let create_readme = prompt_yes_no("Create starter README.md?", true)?;
    if create_changelog && project.join("changelog.md").exists() {
        bail!("{} already exists", project.join("changelog.md").display());
    }
    if create_readme && project.join("README.md").exists() {
        bail!("{} already exists", project.join("README.md").display());
    }
    std::fs::create_dir_all(&project)
        .with_context(|| format!("Failed to create project directory {}", project.display()))?;
    let manifest = ModInfo {
        name,
        version,
        author,
        description,
        entry_point: entry_point.clone(),
        icon: None,
        changelog: None,
        settings: Value::Object(settings),
    };
    manifest.save(&project.join("mod.json"))?;
    let cargo_toml = format!(
        "[package]\nname = \"{entry_point}\"\nversion = \"{}\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\nbevy = \"{}\"\n",
        manifest.version, bevy_version
    );
    write_text(&project.join("Cargo.toml"), &cargo_toml)?;
    write_text(
        &project.join("src").join("lib.rs"),
        "use bevy::prelude::App;\n\n#[unsafe(no_mangle)]\npub extern \"C\" fn mod_init(app_ptr: *mut App) {\n    if app_ptr.is_null() {\n        return;\n    }\n\n    let app = unsafe { &mut *app_ptr };\n    let _ = app;\n}\n",
    )?;
    if create_changelog {
        write_text(
            &project.join("changelog.md"),
            "# Changelog\n\n## 0.1.0\n- Initial release.\n",
        )?;
    }
    if create_readme {
        write_text(
            &project.join("README.md"),
            &format!("# {}\n\n{}\n", manifest.name, manifest.description),
        )?;
    }
    println!("Created mod project at {}", project.display());
    Ok(())
}

fn prompt(label: &str, default: Option<&str>) -> Result<String> {
    loop {
        match default {
            Some(value) => print!("{label} [{value}]: "),
            None => print!("{label}: "),
        }
        io::stdout().flush().context("Failed to flush prompt")?;
        let mut input = String::new();
        io::stdin()
            .read_line(&mut input)
            .context("Failed to read response")?;
        let input = input.trim();
        if !input.is_empty() {
            return Ok(input.to_owned());
        }
        if let Some(value) = default {
            return Ok(value.to_owned());
        }
        println!("This value is required.");
    }
}

fn prompt_yes_no(label: &str, default: bool) -> Result<bool> {
    loop {
        let suffix = if default { "[Y/n]" } else { "[y/N]" };
        let response = prompt(&format!("{label} {suffix}"), Some(""))?;
        match response.trim().to_ascii_lowercase().as_str() {
            "" => return Ok(default),
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => println!("Please answer yes or no."),
        }
    }
}

fn prompt_settings() -> Result<Map<String, Value>> {
    let mut settings = Map::new();
    if !prompt_yes_no("Add interactive mod settings?", false)? {
        return Ok(settings);
    }
    loop {
        let key = prompt("Setting key (leave blank to finish)", Some(""))?;
        if key.is_empty() {
            break;
        }
        let kind = prompt("Type (bool, int, float, string)", Some("string"))?;
        let raw_value = prompt("Default value", Some(""))?;
        let value = match kind.as_str() {
            "bool" => Value::Bool(
                raw_value
                    .parse()
                    .with_context(|| format!("Setting '{key}' requires a true/false value"))?,
            ),
            "int" => Value::Number(
                raw_value
                    .parse::<i64>()
                    .with_context(|| format!("Setting '{key}' requires an integer value"))?
                    .into(),
            ),
            "float" => {
                let number = raw_value
                    .parse::<f64>()
                    .with_context(|| format!("Setting '{key}' requires a floating-point value"))?;
                Value::Number(
                    serde_json::Number::from_f64(number)
                        .with_context(|| format!("Setting '{key}' must be a finite number"))?,
                )
            }
            "string" => Value::String(raw_value),
            _ => bail!("Unsupported setting type '{kind}'"),
        };
        settings.insert(key, value);
    }
    Ok(settings)
}

fn to_snake_case(value: &str) -> String {
    let mut output = String::new();
    let mut previous_was_separator = true;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            if character.is_ascii_uppercase() && !previous_was_separator && !output.ends_with('_') {
                output.push('_');
            }
            output.push(character.to_ascii_lowercase());
            previous_was_separator = false;
        } else if !previous_was_separator && !output.ends_with('_') {
            output.push('_');
            previous_was_separator = true;
        }
    }
    let output = output.trim_matches('_').to_owned();
    if output
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_digit())
    {
        format!("mod_{output}")
    } else {
        output
    }
}

#[cfg(test)]
mod tests {
    use super::to_snake_case;

    #[test]
    fn sanitizes_display_names_into_crate_names() {
        assert_eq!(to_snake_case("My Cool Mod"), "my_cool_mod");
        assert_eq!(to_snake_case("TheNineWorlds"), "the_nine_worlds");
        assert_eq!(to_snake_case("  Hello---World  "), "hello_world");
        assert_eq!(to_snake_case("3D Tools"), "mod_3_d_tools");
    }
}
