//! Java / Gradle project kind: `build.gradle(.kts)` / `settings.gradle(.kts)`.
//!
//! Hard rule (PRD):任务一律通过项目自带的 Gradle Wrapper 执行（Windows 上是
//! `gradlew.bat`），不依赖全局 gradle 安装——wrapper 锁定 gradle 版本，团队
//! 机器免配置。缺失 wrapper 时启动被拒绝并给出 `gradle wrapper` 修复指引。
//!
//! Task set: `bootRun` for Spring Boot, `run` with the application plugin
//! (mirrors Maven's run inference), `build` / `test` always, install =
//! `gradlew dependencies`.

use std::path::{Path, PathBuf};

use regex::Regex;

use super::{ProjectKind, TaskSpec};
use crate::commands::{path_to_string, project_name_from_path, Project};

lazy_static::lazy_static! {
  // rootProject.name = 'demo' — Groovy and Kotlin DSL both use this spelling.
  static ref ROOT_PROJECT_NAME_RE: Regex =
    Regex::new(r#"rootProject\.name\s*=\s*["']([^"']+)["']"#).unwrap();
  // application plugin applied via plugins block (id 'application' / id("application"))
  // or legacy `apply plugin: 'application'`.
  static ref APPLICATION_PLUGIN_RE: Regex =
    Regex::new(r#"(?:\bid|\balias)\s*\(\s*["']application["']\s*\)|\bid\s+["']application["']|apply\s+plugin:\s*["']application["']"#).unwrap();
}

pub struct GradleKind;

/// How a Gradle project exposes a runnable entry ("run 任务从启动类推断").
/// Spring Boot's bootRun wins over the application plugin's run task.
enum RunTask {
  BootRun,
  ApplicationRun,
}

fn gradle_run_task(content: &str) -> Option<RunTask> {
  if is_spring_boot(content) {
    Some(RunTask::BootRun)
  } else if APPLICATION_PLUGIN_RE.is_match(content) {
    Some(RunTask::ApplicationRun)
  } else {
    None
  }
}

fn run_task_display(task: RunTask) -> &'static str {
  match task {
    RunTask::BootRun => "gradlew bootRun",
    RunTask::ApplicationRun => "gradlew run",
  }
}

fn run_task_args(task: RunTask) -> Vec<String> {
  match task {
    RunTask::BootRun => vec!["bootRun".to_string()],
    RunTask::ApplicationRun => vec!["run".to_string()],
  }
}

/// All manifests that can mark a Gradle project root.
pub const MANIFESTS: [&str; 4] = [
  "settings.gradle",
  "settings.gradle.kts",
  "build.gradle",
  "build.gradle.kts",
];

fn wrapper_file_name() -> &'static str {
  if cfg!(windows) {
    "gradlew.bat"
  } else {
    "gradlew"
  }
}

fn wrapper_path(dir: &Path) -> PathBuf {
  dir.join(wrapper_file_name())
}

/// Ensure the wrapper is executable. Unix checkouts frequently lose the
/// exec bit (e.g. zip exports, some git configurations on Windows hosts);
/// gradlew without it fails with a cryptic "Permission denied". Adding the
/// bit only grants what the user would run `chmod +x gradlew` for anyway
/// and never modifies file contents. No-op on Windows.
fn ensure_wrapper_executable(wrapper: &Path) {
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(wrapper) {
      let mut perms = meta.permissions();
      if perms.mode() & 0o111 == 0 {
        perms.set_mode(perms.mode() | 0o755);
        let _ = std::fs::set_permissions(wrapper, perms);
      }
    }
  }
  #[cfg(not(unix))]
  let _ = wrapper;
}

fn read_all_manifests(dir: &Path) -> String {
  let mut out = String::new();
  for name in MANIFESTS {
    if let Ok(content) = std::fs::read_to_string(dir.join(name)) {
      out.push_str(&content);
      out.push('\n');
    }
  }
  out
}

fn is_spring_boot(content: &str) -> bool {
  content.contains("springframework.boot") || content.contains("spring-boot")
}

/// Task catalogue; `run` appears only for runnable projects
/// (Spring Boot bootRun or application plugin run).
fn script_actions(run: Option<RunTask>) -> Vec<(String, String)> {
  let mut scripts = Vec::new();
  if let Some(task) = run {
    scripts.push(("run".to_string(), run_task_display(task).to_string()));
  }
  scripts.push(("build".to_string(), "gradlew build".to_string()));
  scripts.push(("test".to_string(), "gradlew test".to_string()));
  scripts
}

impl ProjectKind for GradleKind {
  fn type_key(&self) -> &'static str {
    "gradle"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    MANIFESTS.iter().any(|name| dir.join(name).is_file())
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    let content = read_all_manifests(dir);
    if content.is_empty() {
      return None;
    }
    let name = ROOT_PROJECT_NAME_RE
      .captures(&content)
      .map(|c| c[1].to_string())
      .unwrap_or_else(|| project_name_from_path(dir));

    Some(Project {
      name,
      path: path_to_string(dir),
      scripts: script_actions(gradle_run_task(&content)),
      project_type: "gradle".to_string(),
      package_manager: "gradle".to_string(),
    })
  }

  fn parse_error(&self) -> String {
    "build.gradle / settings.gradle 存在但无法解析".to_string()
  }

  fn environment_tools(&self, dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    // The wrapper makes the project self-sufficient; only require a global
    // gradle when the wrapper is missing (so `gradle wrapper` can fix it).
    if wrapper_path(dir).is_file() {
      Vec::new()
    } else {
      vec![("gradle", "Gradle", "https://gradle.org/releases/")]
    }
  }

  fn task_spec(
    &self,
    dir: &Path,
    script: &str,
    _package_manager: &str,
  ) -> Result<TaskSpec, String> {
    let wrapper = wrapper_path(dir);
    if !wrapper.is_file() {
      return Err(
        "未找到项目自带的 gradlew 包装器——请在项目目录运行 gradle wrapper 生成后再启动".to_string(),
      );
    }
    ensure_wrapper_executable(&wrapper);
    let program = path_to_string(&wrapper);

    if script == "install" {
      // Gradle "install" equivalent: resolve + download dependencies.
      return Ok(TaskSpec {
        program,
        args: vec!["dependencies".to_string()],
        envs: vec![("TERM".to_string(), "xterm".to_string())],
        started_message: "依赖下载已开始（gradlew dependencies）".to_string(),
      });
    }

    // Re-read manifests so a stale `run` from an old config is rejected on
    // non-runnable projects (same honesty rule the script list follows).
    let run_task = gradle_run_task(&read_all_manifests(dir));

    let args: Vec<String> = match script {
      "run" => match run_task {
        Some(task) => run_task_args(task),
        None => {
          return Err("该项目无可用入口（需 Spring Boot 或 application 插件）".to_string())
        }
      },
      "build" => vec!["build".to_string()],
      "test" => vec!["test".to_string()],
      _ => return Err("不支持的 Gradle 任务".to_string()),
    };

    Ok(TaskSpec {
      program,
      args,
      envs: vec![("TERM".to_string(), "xterm".to_string())],
      started_message: "项目已启动".to_string(),
    })
  }
}
