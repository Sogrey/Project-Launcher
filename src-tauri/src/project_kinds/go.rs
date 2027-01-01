//! Go project kind: `go.mod` module, go toolchain tasks.
//!
//! Task set is fixed like the Rust kind: run / build / test / vet plus
//! `go mod download` as the install equivalent (go.sum downloads).

use std::path::Path;

use super::{ProjectKind, TaskSpec};
use crate::commands::{path_to_string, project_name_from_path, Project};

pub struct GoKind;

/// Fixed go task catalogue shown as the "script list" for Go projects.
/// Mirror of `go_args`.
fn script_actions() -> Vec<(String, String)> {
  vec![
    ("run".to_string(), "go run .".to_string()),
    ("build".to_string(), "go build ./...".to_string()),
    ("test".to_string(), "go test ./...".to_string()),
    ("vet".to_string(), "go vet ./...".to_string()),
  ]
}

/// Map a task key to `go` args (mirror of `script_actions`).
fn go_args(script: &str) -> Option<Vec<&'static str>> {
  match script {
    "run" => Some(vec!["run", "."]),
    "build" => Some(vec!["build", "./..."]),
    "test" => Some(vec!["test", "./..."]),
    "vet" => Some(vec!["vet", "./..."]),
    _ => None,
  }
}

/// Short name from `module github.com/foo/bar` → `bar`; falls back to the dir.
fn module_short_name(path: &Path, content: &str) -> String {
  for line in content.lines() {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("module ") {
      let module = rest.trim();
      let short = module.rsplit('/').next().unwrap_or(module);
      if !short.is_empty() {
        return short.to_string();
      }
    }
  }
  project_name_from_path(path)
}

impl ProjectKind for GoKind {
  fn type_key(&self) -> &'static str {
    "go"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    dir.join("go.mod").is_file()
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    let content = std::fs::read_to_string(dir.join("go.mod")).ok()?;
    Some(Project {
      name: module_short_name(dir, &content),
      path: path_to_string(dir),
      scripts: script_actions(),
      project_type: "go".to_string(),
      package_manager: "go".to_string(),
    })
  }

  fn parse_error(&self) -> String {
    "go.mod 存在但无法解析".to_string()
  }

  fn environment_tools(&self, _dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![("go", "Go 工具链（go）", "https://go.dev/dl/")]
  }

  fn task_spec(
    &self,
    _dir: &Path,
    script: &str,
    _package_manager: &str,
  ) -> Result<TaskSpec, String> {
    if script == "install" {
      // Go "install" equivalent: download modules into the local cache.
      return Ok(TaskSpec {
        program: "go".to_string(),
        args: vec!["mod".to_string(), "download".to_string()],
        envs: vec![],
        started_message: "依赖下载已开始（go mod download）".to_string(),
      });
    }

    let args = go_args(script).ok_or_else(|| "不支持的 go 任务".to_string())?;
    Ok(TaskSpec {
      program: "go".to_string(),
      args: args.into_iter().map(String::from).collect(),
      envs: vec![],
      started_message: "项目已启动".to_string(),
    })
  }
}
