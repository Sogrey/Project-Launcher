//! Java / Gradle project kind: `build.gradle(.kts)` / `settings.gradle(.kts)`.
//!
//! Hard rule (PRD):任务一律通过项目自带的 Gradle Wrapper 执行（Windows 上是
//! `gradlew.bat`），不依赖全局 gradle 安装——wrapper 锁定 gradle 版本，团队
//! 机器免配置。缺失 wrapper 时启动被拒绝并给出 `gradle wrapper` 修复指引。
//!
//! Task set: `bootRun` only for Spring Boot projects (mirrors Maven kind),
//! `build` / `test` always, install = `gradlew dependencies`.

use std::path::{Path, PathBuf};

use regex::Regex;

use super::{ProjectKind, TaskSpec};
use crate::commands::{path_to_string, project_name_from_path, Project};

lazy_static::lazy_static! {
  // rootProject.name = 'demo' — Groovy and Kotlin DSL both use this spelling.
  static ref ROOT_PROJECT_NAME_RE: Regex =
    Regex::new(r#"rootProject\.name\s*=\s*["']([^"']+)["']"#).unwrap();
}

pub struct GradleKind;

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

/// Task catalogue; `run` (bootRun) appears only for Spring Boot projects.
fn script_actions(spring_boot: bool) -> Vec<(String, String)> {
  let mut scripts = Vec::new();
  if spring_boot {
    scripts.push(("run".to_string(), "gradlew bootRun".to_string()));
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
      scripts: script_actions(is_spring_boot(&content)),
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
    // non-Spring projects (same honesty rule the script list follows).
    let spring_boot = is_spring_boot(&read_all_manifests(dir));

    let args: Vec<String> = match script {
      "run" if spring_boot => vec!["bootRun".to_string()],
      "build" => vec!["build".to_string()],
      "test" => vec!["test".to_string()],
      "run" => return Err("该项目不是 Spring Boot 工程，无 bootRun 任务".to_string()),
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
