//! Project kind registry (adapter pattern).
//!
//! Each supported project type lives in its own module (`node.rs`, `rust.rs`, …)
//! and exports a [`ProjectKind`] implementation. `commands.rs` stays a thin IPC
//! shell: it detects the kind via [`detect_project`] and routes task spawning
//! through [`KindRegistry`].
//!
//! Adding a new type = implement [`ProjectKind`] in a new module + push it into
//! [`KindRegistry::new`] (order = detection priority). Do NOT grow type-specific
//! branches in `commands.rs` — that is what this module exists to prevent.
//!
//! Runtime behaviour (spawn / process-tree kill / log streaming / port
//! extraction / heavy-task queueing) stays global in `commands.rs`; kinds only
//! define *what tasks exist* and *how a task maps to a command line*.

use std::path::Path;

use crate::commands::Project;

pub mod node;
pub mod python;
pub mod rust;

/// Description of how to spawn one task of a project kind.
#[derive(Debug, Clone)]
pub struct TaskSpec {
  /// Executable name (resolved via PATH / PATHEXT by the OS).
  pub program: &'static str,
  /// Command-line arguments for the task.
  pub args: Vec<String>,
  /// Extra env vars for this task (e.g. `CARGO_TERM_COLOR`).
  pub envs: Vec<(String, String)>,
  /// Success toast message once tracked.
  pub started_message: String,
}

/// One project kind adapter. See module docs for the contract.
pub trait ProjectKind: Send + Sync {
  /// Stable type key stored in config (`node`, `rust`, …).
  fn type_key(&self) -> &'static str;

  /// Fast manifest check used by directory scanning.
  fn has_manifest(&self, dir: &Path) -> bool;

  /// Try to recognize a project dir; `None` = manifest exists but unparseable
  /// (workspace root without `[package]`, broken JSON, …).
  fn detect(&self, dir: &Path) -> Option<Project>;

  /// Error text when `has_manifest` is true but `detect` returned `None`.
  fn parse_error(&self) -> String;

  /// Build the spawn spec for a task key (`run` / `dev` / `install` …).
  /// `Err` = the key is not a valid task of this kind.
  fn task_spec(&self, script: &str, package_manager: &str) -> Result<TaskSpec, String>;

  /// Tools that must exist on this machine for the kind to run at all.
  /// (program to resolve on PATH, display name, install hint).
  /// Shown as a warning so a fresh machine without the toolchain is guided
  /// to install it before tasks fail with obscure spawn errors.
  fn environment_tools(&self) -> Vec<(&'static str, &'static str, &'static str)> {
    Vec::new()
  }
}

/// Detection / routing registry. Order matters: first match wins
/// (node before rust so a Tauri repo root stays a Node project).
pub struct KindRegistry {
  kinds: Vec<Box<dyn ProjectKind>>,
}

impl KindRegistry {
  fn new() -> Self {
    KindRegistry {
      kinds: vec![
        Box::new(node::NodeKind),
        Box::new(rust::RustKind),
        Box::new(python::PythonKind),
      ],
    }
  }

  /// Global singleton; kind modules are stateless.
  pub fn get() -> &'static KindRegistry {
    use std::sync::OnceLock;
    static REGISTRY: OnceLock<KindRegistry> = OnceLock::new();
    REGISTRY.get_or_init(KindRegistry::new)
  }

  /// Detect a project dir by registry order; `Ok(None)` = no manifest at all.
  pub fn detect(&self, dir: &Path) -> Result<Option<Project>, String> {
    for kind in &self.kinds {
      if kind.has_manifest(dir) {
        return match kind.detect(dir) {
          Some(p) => Ok(Some(p)),
          None => Err(kind.parse_error()),
        };
      }
    }
    Ok(None)
  }

  /// Look up a kind by its config key (fallback: node for legacy configs).
  pub fn kind_for(&self, project_type: &str) -> &dyn ProjectKind {
    self
      .kinds
      .iter()
      .find(|k| k.type_key() == project_type)
      .map(|k| k.as_ref())
      .unwrap_or(self.kinds[0].as_ref())
  }
}

/// Convenience: detect through the global registry.
pub fn detect_project(dir: &Path) -> Result<Option<Project>, String> {
  KindRegistry::get().detect(dir)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn node() -> &'static KindRegistry {
    KindRegistry::get()
  }

  #[test]
  fn node_task_spec_matches_legacy_command_lines() {
    let reg = node();
    let kind = reg.kind_for("node");

    // npm / pnpm scripts: `pm run <script>`
    for pm in ["npm", "pnpm"] {
      let spec = kind.task_spec("dev", pm).unwrap();
      assert_eq!(spec.program, pm_shim(pm));
      assert_eq!(spec.args, vec!["run", "dev"]);
    }

    // yarn scripts: `yarn <script>` (no `run`)
    let spec = kind.task_spec("dev", "yarn").unwrap();
    assert_eq!(spec.args, vec!["dev"]);

    // install task
    let spec = kind.task_spec("install", "pnpm").unwrap();
    assert_eq!(spec.args, vec!["install"]);

    // invalid pm / pseudo-comment script names rejected
    assert!(kind.task_spec("dev", "bun").is_err());
    assert!(kind.task_spec("//comment", "npm").is_err());
  }

  fn pm_shim(pm: &str) -> String {
    if cfg!(windows) {
      format!("{}.cmd", pm)
    } else {
      pm.to_string()
    }
  }

  #[test]
  fn rust_task_spec_matches_legacy_command_lines() {
    let reg = node();
    let kind = reg.kind_for("rust");

    let cases: &[(&str, Vec<&str>)] = &[
      ("run", vec!["run"]),
      ("run-release", vec!["run", "--release"]),
      ("check", vec!["check"]),
      ("build", vec!["build"]),
      ("build-release", vec!["build", "--release"]),
      ("clippy", vec!["clippy"]),
      ("test", vec!["test"]),
    ];
    for (script, expected) in cases {
      let spec = kind.task_spec(script, "cargo").unwrap();
      assert_eq!(spec.program, "cargo");
      assert_eq!(spec.args, *expected);
      assert!(spec
        .envs
        .iter()
        .any(|(k, v)| k == "CARGO_TERM_COLOR" && v == "always"));
    }

    // install == fetch
    let spec = kind.task_spec("install", "cargo").unwrap();
    assert_eq!(spec.args, vec!["fetch"]);

    // unknown task rejected
    assert!(kind.task_spec("foo", "cargo").is_err());
  }

  #[test]
  fn detect_node_priority_over_rust() {
    // A dir with BOTH manifests must be detected as node (Tauri app root).
    let dir = std::env::temp_dir().join("pl_kind_test_both");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#);
    let _ = std::fs::write(
      dir.join("Cargo.toml"),
      "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    );
    let project = detect_project(&dir).unwrap().unwrap();
    assert_eq!(project.project_type, "node");
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn detect_rust_project_and_skip_workspace_root() {
    let reg = node();

    let dir = std::env::temp_dir().join("pl_kind_test_rust");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
      dir.join("Cargo.toml"),
      "[package]\nname = \"voicenote\"\nversion = \"0.1.0\"\n",
    );
    let project = detect_project(&dir).unwrap().unwrap();
    assert_eq!(project.project_type, "rust");
    assert_eq!(project.name, "voicenote");
    assert_eq!(project.scripts.len(), reg.kind_for("rust").detect(&dir).unwrap().scripts.len());

    // workspace root without [package] is not a runnable project
    let ws = std::env::temp_dir().join("pl_kind_test_ws");
    let _ = std::fs::create_dir_all(&ws);
    let _ = std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"a\"]\n");
    assert!(detect_project(&ws).is_err());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&ws);
  }

  #[test]
  fn python_task_spec_and_detection() {
    let reg = KindRegistry::get();
    let kind = reg.kind_for("python");

    // sync == install equivalent
    let spec = kind.task_spec("sync", "uv").unwrap();
    assert_eq!(spec.program, "uv");
    assert_eq!(spec.args, vec!["sync"]);
    let spec = kind.task_spec("install", "uv").unwrap();
    assert_eq!(spec.args, vec!["sync"]);

    // entry point task: `uv run <name>`
    let spec = kind.task_spec("app", "uv").unwrap();
    assert_eq!(spec.args, vec!["run", "app"]);

    // invalid names rejected
    assert!(kind.task_spec("//bad", "uv").is_err());

    // detection: entries + pytest picked up
    let dir = std::env::temp_dir().join("pl_kind_test_python");
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(
      dir.join("pyproject.toml"),
      "[project]\nname = \"mytool\"\n\n[project.scripts]\nmytool = \"mytool.cli:main\"\n\n[dependency-groups]\ndev = [\"pytest\"]\n",
    )
    .unwrap();
    let project = detect_project(&dir).unwrap().unwrap();
    assert_eq!(project.project_type, "python");
    assert_eq!(project.name, "mytool");
    let names: Vec<&str> = project.scripts.iter().map(|(k, _)| k.as_str()).collect();
    assert!(names.contains(&"sync"));
    assert!(names.contains(&"mytool"));
    assert!(names.contains(&"test"));

    // tool-only pyproject.toml (no project section) is not detected
    let tool_only = std::env::temp_dir().join("pl_kind_test_python_tool");
    let _ = std::fs::create_dir_all(&tool_only);
    std::fs::write(
      tool_only.join("pyproject.toml"),
      "[tool.black]\nline-length = 88\n",
    )
    .unwrap();
    assert!(detect_project(&tool_only).is_err());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&tool_only);
  }
}
