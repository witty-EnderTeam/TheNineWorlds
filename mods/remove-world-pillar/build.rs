use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR was not set")?);
    let profile_dir = output_dir
        .ancestors()
        .nth(4)
        .ok_or("could not locate the Cargo profile directory")?;
    fs::copy("mod.toml", profile_dir.join("remove_world_pillar.toml"))?;
    println!("cargo:rerun-if-changed=mod.toml");
    Ok(())
}
