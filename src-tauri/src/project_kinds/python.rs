//! Python project kind: `pyproject.toml` (+ optional `uv.lock`), uv as the
//! runner / dependency manager.
//!
//! Task set is derived from the project so it stays honest:
//! - `uv sync` as the install equivalent (creates .venv + installs deps)
//! - one run task per `[project.scripts]` console entry point (`uv run <name>`)
//! - `uv run pytest` when dependencies mention pytest
//!
//! Non-entry projects (library without scripts) still get sync/test — running
//! arbitrary code is what the one-off custom command box is for.

use std::path::Path;

use super::{ProjectKind, TaskSpec};
use crate::commands::{is_listed_script_name, path_to_string, project_name_from_path, Project};

pub struct PythonKind;

/// Minimal field scan without a TOML parser: the keys we need live in simple
/// `key = "value"` lines inside well-known sections.
fn pyproject_field(content: &str, section: &str, key: &str) -> Option<String> {
  let mut in_section = false;
  for line in content.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_section = trimmed == format!("[{}]", section)
        || trimmed == format!("[tool.{}]", section);
      continue;
    }
    if !in_section {
      continue;
    }
    if let Some((k, v)) = trimmed.split_once('=') {
      if k.trim().trim_matches('"') == key {
        return Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
      }
    }
  }
  None
}

/// Entry points from `[project.scripts]`, e.g. `app = "pkg.main:main"`.
fn entry_points(content: &str) -> Vec<(String, String)> {
  let mut in_section = false;
  let mut out = Vec::new();
  for line in content.lines() {
    let trimmed = line.trim();
    if trimmed.starts_with('[') {
      in_section = trimmed == "[project.scripts]";
      continue;
    }
    if !in_section || trimmed.is_empty() || trimmed.starts_with('#') {
      continue;
    }
    if let Some((k, _)) = trimmed.split_once('=') {
      let name = k.trim().trim_matches('"').trim_matches('\'');
      if !name.is_empty() && is_listed_script_name(name) {
        out.push((name.to_string(), format!("uv run {}", name)));
      }
    }
  }
  out
}

impl ProjectKind for PythonKind {
  fn type_key(&self) -> &'static str {
    "python"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    dir.join("pyproject.toml").is_file()
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    let content = std::fs::read_to_string(dir.join("pyproject.toml")).ok()?;
    // Must look like a project, not a tool-only config.
    if !(content.contains("[project]")
      || content.contains("[tool.poetry]")
      || content.contains("[tool.uv]"))
    {
      return None;
    }

    let name = pyproject_field(&content, "project", "name")
      .unwrap_or_else(|| project_name_from_path(dir));

    let mut scripts = vec![(
      "sync".to_string(),
      "uv sync · 安装依赖到 .venv".to_string(),
    )];
    scripts.extend(entry_points(&content));
    if content.to_lowercase().contains("pytest") {
      scripts.push(("test".to_string(), "uv run pytest".to_string()));
    }

    Some(Project {
      name,
      path: path_to_string(dir),
      scripts,
      project_type: "python".to_string(),
      package_manager: "uv".to_string(),
    })
  }

  fn parse_error(&self) -> String {
    "pyproject.toml 存在但无法识别为 Python 项目（缺少 [project] 段？）".to_string()
  }

  fn environment_tools(&self, _dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
      (
        "uv",
        "uv (Python 包管理)",
        "https://docs.astral.sh/uv/",
      ),
    ]
  }

  fn task_spec(
    &self,
    _dir: &Path,
    script: &str,
    _package_manager: &str,
  ) -> Result<TaskSpec, String> {
    let (args, started) = match script {
      "install" | "sync" => (
        vec!["sync".to_string()],
        "依赖同步已开始（uv sync）".to_string(),
      ),
      "test" => (vec!["run".to_string(), "pytest".to_string()], "测试已开始".to_string()),
      other if !is_listed_script_name(other) => {
        return Err("不支持的 Python 任务".to_string());
      }
      // Entry-point task: `uv run <name>`
      other => (vec!["run".to_string(), other.to_string()], "项目已启动".to_string()),
    };

    Ok(TaskSpec {
      program: "uv".to_string(),
      args,
      envs: vec![("UV_COLOR".to_string(), "1".to_string())],
      started_message: started,
    })
  }
}
