//! `anyshot bootstrap`: make this install usable by agents.
//!
//! The usage skill is compiled into the binary, so the skill and the binary
//! always describe the same version. `bootstrap` writes it to a directory
//! anyshot owns, then asks anycontext to install it from there and to register
//! the MCP server. It never writes into `~/.agents` or a tool's config itself.

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SKILL: &str = include_str!("../skills/anyshot/SKILL.md");
const NAME: &str = "anyshot";

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum SkillState {
    /// anycontext installed or refreshed the bundled skill.
    Installed,
    /// Another skill named `anyshot` is installed and was left alone.
    Kept,
    /// anycontext is not on PATH; the skill file was written but not installed.
    Written,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub command: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub dry_run: bool,
    /// The copy of the skill anyshot owns. anycontext installs from here.
    pub skill_source: String,
    pub skill: SkillState,
    pub anycontext: bool,
    pub steps: Vec<Step>,
    /// The server definition, for a tool anycontext does not manage.
    pub mcp_server: Value,
}

impl Report {
    pub fn failed(&self) -> bool {
        self.steps.iter().any(|s| !s.ok)
    }
}

pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .context("cannot find the home directory (HOME is not set)")
}

/// Where anyshot keeps its own copy of the skill: `$XDG_DATA_HOME/anyshot` or
/// `~/.local/share/anyshot`, then `skills/anyshot`.
pub fn skill_source_dir() -> Result<PathBuf> {
    Ok(data_dir()?.join(NAME).join("skills").join(NAME))
}

fn data_dir() -> Result<PathBuf> {
    Ok(match std::env::var_os("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home()?.join(".local/share"),
    })
}

/// The skill, MCP server and data folder name from before the rename.
const LEGACY_NAME: &str = "teasr";

/// Where teasr kept its copy of the skill. Its presence means an earlier
/// teasr bootstrap registered the `teasr` skill and MCP server.
fn legacy_data_dir() -> Result<PathBuf> {
    Ok(data_dir()?.join(LEGACY_NAME))
}

/// Where anycontext keeps an installed skill.
pub fn installed_skill() -> Result<PathBuf> {
    Ok(home()?.join(".agents/skills").join(NAME).join("SKILL.md"))
}

/// True when the installed skill is the one in this binary.
pub fn installed_skill_is_current() -> bool {
    installed_skill()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|s| s == SKILL)
}

pub fn mcp_server() -> Value {
    json!({ "mcpServers": { NAME: { "command": NAME, "args": ["mcp", "serve"] } } })
}

/// True when the installed `teasr` skill is the one a teasr bootstrap wrote.
fn legacy_skill_installed() -> bool {
    home()
        .ok()
        .map(|h| h.join(".agents/skills").join(LEGACY_NAME).join("SKILL.md"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|s| s.starts_with("---\nname: teasr\n"))
}

/// The command tools should start for the MCP server: `anyshot` when it is on
/// PATH, otherwise this binary's full path. A copy reached as `teasr`, for
/// example after an old self-update, then still registers a server that runs.
fn mcp_command() -> String {
    let on_path = Command::new(NAME)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if on_path {
        return NAME.to_string();
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| NAME.to_string())
}

/// The resource manager on PATH: anycontext, or agentspec, its name before
/// the rename.
pub fn context_cli() -> Option<&'static str> {
    ["anycontext", "agentspec"].into_iter().find(|cli| {
        Command::new(cli)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

fn run(steps: &mut Vec<Step>, dry_run: bool, cli: &str, args: &[&str]) {
    // Shown to a person, who may paste it: quote an argument with a space.
    let shown: Vec<String> = args
        .iter()
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a.to_string()
            }
        })
        .collect();
    let command = format!("{cli} {}", shown.join(" "));
    if dry_run {
        steps.push(Step {
            command,
            ok: true,
            detail: "not run (dry run)".into(),
        });
        return;
    }
    let (ok, detail) = match Command::new(cli).args(args).output() {
        Ok(out) if out.status.success() => (true, String::new()),
        Ok(out) => (false, last_line(&out.stderr)),
        Err(e) => (false, e.to_string()),
    };
    steps.push(Step {
        command,
        ok,
        detail,
    });
}

fn last_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn write_skill(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("failed to create {}", dir.display()))?;
    let path = dir.join("SKILL.md");
    std::fs::write(&path, SKILL).with_context(|| format!("failed to write {}", path.display()))
}

/// Install the bundled skill and register the MCP server.
///
/// `force` replaces a different skill that already has the name `anyshot`.
/// Without it, that skill is kept: anycontext's rule is that the first
/// installed skill wins.
pub fn bootstrap(force: bool, dry_run: bool) -> Result<Report> {
    let source = skill_source_dir()?;
    let source_arg = source.to_string_lossy().into_owned();
    let cli = context_cli();
    let anycontext = cli.is_some();
    let mut steps = Vec::new();

    if !dry_run {
        write_skill(&source)?;
    }

    let command = mcp_command();
    let skill = if let Some(cli) = cli {
        // Retire what a teasr bootstrap registered before the rename: the
        // `teasr` skill and MCP server. A real failure stays visible, and
        // the marker folder is kept so the next run tries again.
        let legacy = legacy_data_dir()?;
        let legacy_skill = legacy_skill_installed();
        if legacy.is_dir() || legacy_skill {
            if legacy_skill {
                run(&mut steps, dry_run, cli, &["manage", "remove", LEGACY_NAME]);
            }
            // A server that was never registered is nothing to remove.
            run(&mut steps, dry_run, cli, &["mcp", "remove", LEGACY_NAME]);
            if let Some(step) = steps.last_mut() {
                step.ok = true;
            }
            if !dry_run && !legacy_skill_installed() && legacy.is_dir() {
                std::fs::remove_dir_all(&legacy)
                    .with_context(|| format!("failed to remove {}", legacy.display()))?;
            }
        }

        if force {
            run(&mut steps, dry_run, cli, &["manage", "remove", NAME]);
            // Nothing to remove on a fresh machine is not a failure.
            if let Some(step) = steps.last_mut() {
                step.ok = true;
            }
        }
        // `add` installs the first time and skips when the name exists.
        // `update` then refreshes a copy that came from this source.
        run(
            &mut steps,
            dry_run,
            cli,
            &["manage", "add", &source_arg, "--all-tools"],
        );
        run(&mut steps, dry_run, cli, &["manage", "update", NAME]);
        run(
            &mut steps,
            dry_run,
            cli,
            &[
                "mcp",
                "add",
                NAME,
                "--command",
                &command,
                "--args",
                "mcp serve",
            ],
        );
        if dry_run || installed_skill_is_current() {
            SkillState::Installed
        } else {
            SkillState::Kept
        }
    } else {
        SkillState::Written
    };

    Ok(Report {
        dry_run,
        skill_source: source.join("SKILL.md").to_string_lossy().into_owned(),
        skill,
        anycontext,
        steps,
        mcp_server: mcp_server(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_skill_is_the_anyshot_skill() {
        assert!(SKILL.starts_with("---\nname: anyshot\n"));
    }

    #[test]
    fn the_server_definition_starts_mcp_serve() {
        assert_eq!(
            mcp_server()["mcpServers"]["anyshot"],
            json!({ "command": "anyshot", "args": ["mcp", "serve"] })
        );
    }

    #[test]
    fn last_line_skips_trailing_blank_lines() {
        assert_eq!(
            last_line(b"first\n  error: bad thing  \n\n"),
            "error: bad thing"
        );
        assert_eq!(last_line(b""), "");
    }
}
