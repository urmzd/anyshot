use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use crate::types::{ResolvedConfig, TeaseConfig};

/// Config file names, newest first. `teasr.toml` is the name from before the
/// rename to anyshot, and is still read so existing projects keep working.
pub const CONFIG_FILES: [&str; 2] = ["anyshot.toml", "teasr.toml"];

/// Discover config file by walking up from cwd. The nearest folder with a
/// config wins; inside one folder, `anyshot.toml` wins over `teasr.toml`.
pub fn discover_config(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        for name in CONFIG_FILES {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Load and resolve config from a path.
pub fn load_config(path: &Path) -> Result<ResolvedConfig> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let config: TeaseConfig =
        toml::from_str(&content).with_context(|| format!("failed to parse {}", path.display()))?;

    if config.scenes.is_empty() {
        anyhow::bail!("config must define at least one scene");
    }
    if let Some(scale) = config.scale {
        if !(1.0..=4.0).contains(&scale) {
            anyhow::bail!("scale must be from 1 to 4, got {scale}");
        }
    }

    Ok(config.resolve())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_the_pre_rename_config_name() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(tmp.path().join("teasr.toml"), "").unwrap();
        assert_eq!(
            discover_config(&nested),
            Some(tmp.path().join("teasr.toml"))
        );
        std::fs::write(tmp.path().join("anyshot.toml"), "").unwrap();
        assert_eq!(
            discover_config(&nested),
            Some(tmp.path().join("anyshot.toml"))
        );
    }
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn write_temp_config(content: &str) -> NamedTempFile {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(content.as_bytes()).unwrap();
        f
    }

    #[test]
    fn load_minimal_config() {
        let f = write_temp_config(
            r#"
[[scenes]]
type = "terminal"
name = "demo"

[[scenes.interactions]]
type = "type"
text = "echo hello"

[[scenes.interactions]]
type = "key"
key = "enter"
"#,
        );
        let config = load_config(f.path()).unwrap();
        assert_eq!(config.scenes.len(), 1);
        assert_eq!(config.output.dir, "./anyshot-output");
    }

    #[test]
    fn load_full_config() {
        let f = write_temp_config(
            r#"
[server]
command = "npx serve ."
url = "http://localhost:3000"
timeout = 5000

[output]
dir = "./showcase"
formats = [{ output_type = "png" }]

[[scenes]]
type = "web"
uri = "/"
name = "home"

[[scenes]]
type = "terminal"
name = "listing"
theme = "dracula"
cols = 80

[[scenes.interactions]]
type = "type"
text = "ls -la"

[[scenes.interactions]]
type = "key"
key = "enter"

[[scenes.interactions]]
type = "wait"
duration = 500
"#,
        );
        let config = load_config(f.path()).unwrap();
        assert_eq!(config.scenes.len(), 2);
        assert!(config.server.is_some());
        assert_eq!(config.output.dir, "./showcase");
    }

    #[test]
    fn load_expanded_output_formats() {
        let f = write_temp_config(
            r#"
[output]
dir = "./showcase"

[[output.formats]]
output_type = "png"

[[scenes]]
type = "terminal"
name = "demo"

[[scenes.interactions]]
type = "type"
text = "echo hello"
"#,
        );
        let config = load_config(f.path()).unwrap();
        assert_eq!(config.output.dir, "./showcase");
        assert_eq!(config.output.formats.len(), 1);
    }

    #[test]
    fn scale_is_read_and_checked() {
        let scene = "[[scenes]]\ntype = \"terminal\"\n";
        let f = write_temp_config(scene);
        assert_eq!(load_config(f.path()).unwrap().scale, None);
        let f = write_temp_config(&format!("scale = 3\n{scene}"));
        assert_eq!(load_config(f.path()).unwrap().scale, Some(3.0));
        let f = write_temp_config(&format!("scale = 0\n{scene}"));
        assert!(load_config(f.path()).is_err());
    }

    #[test]
    fn reject_empty_scenes() {
        let f = write_temp_config(
            r#"
scenes = []
"#,
        );
        let err = load_config(f.path()).unwrap_err();
        assert!(err.to_string().contains("at least one scene"));
    }

    #[test]
    fn color_scheme_is_read_globally_and_per_scene() {
        use crate::types::{ColorScheme, SceneConfig};
        let f = write_temp_config(
            r#"
color_scheme = "dark"

[[scenes]]
type = "web"
uri = "https://example.com"
name = "inherits"

[[scenes]]
type = "web"
uri = "https://example.com"
name = "overrides"
color_scheme = "light"
"#,
        );
        let config = load_config(f.path()).unwrap();
        assert_eq!(config.color_scheme, Some(ColorScheme::Dark));
        let schemes: Vec<_> = config
            .scenes
            .iter()
            .map(|s| match s {
                SceneConfig::Web { color_scheme, .. } => *color_scheme,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(schemes, [None, Some(ColorScheme::Light)]);
    }

    #[test]
    fn unknown_color_scheme_is_rejected() {
        let f = write_temp_config(
            r#"
[[scenes]]
type = "web"
uri = "https://example.com"
color_scheme = "sepia"
"#,
        );
        assert!(load_config(f.path()).is_err());
    }
}
