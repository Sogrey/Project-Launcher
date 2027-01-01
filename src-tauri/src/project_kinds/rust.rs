//! Rust project kind: `Cargo.toml` with a `[package]` section, fixed cargo
//! task catalogue, cargo as the (only) build tool.

use std::path::Path;

use regex::Regex;

use super::{ProjectKind, TaskSpec};
use crate::commands::{path_to_string, project_name_from_path, Project};

lazy_static::lazy_static! {
  // First `name = "…"` key in Cargo.toml (the [package] section in practice).
  static ref CARGO_NAME_RE: Regex =
    Regex::new(r#"(?m)^\s*name\s*=\s*"([^"]+)""#).unwrap();
}

pub struct RustKind;

/// Fixed cargo task catalogue shown as the "script list" for Rust projects.
/// Keys must satisfy the script-name regex (they become part of runId);
/// values are the display command. Mirror of `cargo_args`.
fn script_actions() -> Vec<(String, String)> {
  vec![
    ("run".to_string(), "cargo run".to_string()),
    ("run-release".to_string(), "cargo run --release".to_string()),
    ("check".to_string(), "cargo check".to_string()),
    ("build".to_string(), "cargo build".to_string()),
    (
      "build-release".to_string(),
      "cargo build --release".to_string(),
    ),
    ("clippy".to_string(), "cargo clippy".to_string()),
    ("test".to_string(), "cargo test".to_string()),
  ]
}

/// Map a task key to `cargo` args (mirror of `script_actions`).
fn cargo_args(script: &str) -> Option<Vec<&'static str>> {
  match script {
    "run" => Some(vec!["run"]),
    "run-release" => Some(vec!["run", "--release"]),
    "check" => Some(vec!["check"]),
    "build" => Some(vec!["build"]),
    "build-release" => Some(vec!["build", "--release"]),
    "clippy" => Some(vec!["clippy"]),
    "test" => Some(vec!["test"]),
    _ => None,
  }
}

/// Package name from `[package] name = "…"`; falls back to the dir name.
fn cargo_package_name(path: &Path, content: &str) -> String {
  CARGO_NAME_RE
    .captures(content)
    .map(|c| c[1].to_string())
    .unwrap_or_else(|| project_name_from_path(path))
}

/// cargo.exe resolves via PATHEXT without the .cmd shim npm/pnpm need.
fn cargo_program() -> &'static str {
  "cargo"
}

impl ProjectKind for RustKind {
  fn type_key(&self) -> &'static str {
    "rust"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file()
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    // Skip cargo workspace roots without their own [package].
    let content = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    if !content.contains("[package]") {
      return None;
    }
    Some(Project {
      name: cargo_package_name(dir, &content),
      path: path_to_string(dir),
      scripts: script_actions(),
      project_type: "rust".to_string(),
      package_manager: "cargo".to_string(),
    })
  }

  fn parse_error(&self) -> String {
    "Cargo.toml 存在但无法解析（缺少 [package] 段？）".to_string()
  }

  fn environment_tools(&self, _dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![("cargo", "Rust 工具链", "https://rustup.rs")]
  }

  fn task_spec(
    &self,
    _dir: &Path,
    script: &str,
    _package_manager: &str,
  ) -> Result<TaskSpec, String> {
    if script == "install" {
      // Rust "install" equivalent: download deps without compiling.
      return Ok(TaskSpec {
        program: cargo_program().to_string(),
        args: vec!["fetch".to_string()],
        envs: vec![("CARGO_TERM_COLOR".to_string(), "always".to_string())],
        started_message: "依赖安装已开始".to_string(),
      });
    }

    let args = cargo_args(script).ok_or_else(|| "不支持的 cargo 任务".to_string())?;
    Ok(TaskSpec {
      program: cargo_program().to_string(),
      args: args.into_iter().map(String::from).collect(),
      // Cargo ignores FORCE_COLOR; use its own env switch for colorful logs.
      envs: vec![("CARGO_TERM_COLOR".to_string(), "always".to_string())],
      started_message: "项目已启动".to_string(),
    })
  }
}
