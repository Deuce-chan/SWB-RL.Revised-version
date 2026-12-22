use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};
pub fn save(
    mut manifest: Value,
    dir: &Path,
    name: Option<&str>,
    display: Option<&str>,
    overwrite: bool,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(n) = name {
        manifest["name"] = n.into()
    }
    if let Some(d) = display {
        manifest["display_name"] = d.into()
    }
    let n = manifest["name"].as_str().ok_or("missing deck name")?;
    validate_name(n)?;
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(format!("{n}.json"));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    manifest.sort_all_objects();
    serde_json::to_writer_pretty(&mut temp, &manifest)?;
    temp.write_all(b"\n")?;
    temp.as_file().sync_all()?;
    if overwrite {
        temp.persist(&dest)?;
    } else {
        temp.persist_noclobber(&dest)?;
    }
    Ok(dest)
}
#[test]
fn protect_existing() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name, overwrite| {
        save(
            serde_json::json!({}),
            dir.path(),
            Some(name),
            None,
            overwrite,
        )
    };
    assert!(write("../escape", false).is_err());
    let dest = write("test", false).unwrap();
    assert!(write("test", false).is_err());
    assert_eq!(write("test", true).unwrap(), dest);
}

pub fn validate_name(n: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !regex::Regex::new(r"^[a-z0-9][a-z0-9_-]{0,63}$")?.is_match(n) {
        return Err("invalid deck name".into());
    }
    Ok(())
}
