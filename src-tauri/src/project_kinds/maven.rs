//! Java / Maven project kind: `pom.xml`, global `mvn` as the runner.
//!
//! Task set is honest like the Python kind: `mvn spring-boot:run` only shows
//! up when the pom actually references Spring Boot; `mvn package -DskipTests`
//! and `mvn test` are always available; install = `mvn dependency:resolve`.

use std::path::Path;

use regex::Regex;

use super::{ProjectKind, TaskSpec};
use crate::commands::{path_to_string, project_name_from_path, Project};

lazy_static::lazy_static! {
  // First <artifactId> in the pom (the project's own, before any dependency).
  static ref ARTIFACT_ID_RE: Regex =
    Regex::new(r"(?s)<artifactId>\s*([^<]+?)\s*</artifactId>").unwrap();
}

pub struct MavenKind;

/// mvn is a cmd script on Windows (mvn.cmd), a plain executable elsewhere.
fn mvn_program() -> &'static str {
  if cfg!(windows) {
    "mvn.cmd"
  } else {
    "mvn"
  }
}

fn is_spring_boot(pom: &str) -> bool {
  pom.contains("spring-boot")
}

/// Task catalogue; `run` appears only for Spring Boot projects.
fn script_actions(spring_boot: bool) -> Vec<(String, String)> {
  let mut scripts = Vec::new();
  if spring_boot {
    scripts.push(("run".to_string(), "mvn spring-boot:run".to_string()));
  }
  scripts.push((
    "package".to_string(),
    "mvn package -DskipTests".to_string(),
  ));
  scripts.push(("test".to_string(), "mvn test".to_string()));
  scripts
}

fn project_name(path: &Path, pom: &str) -> String {
  ARTIFACT_ID_RE
    .captures(pom)
    .map(|c| c[1].to_string())
    .unwrap_or_else(|| project_name_from_path(path))
}

impl ProjectKind for MavenKind {
  fn type_key(&self) -> &'static str {
    "maven"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    dir.join("pom.xml").is_file()
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    let content = std::fs::read_to_string(dir.join("pom.xml")).ok()?;
    Some(Project {
      name: project_name(dir, &content),
      path: path_to_string(dir),
      scripts: script_actions(is_spring_boot(&content)),
      project_type: "maven".to_string(),
      package_manager: "mvn".to_string(),
    })
  }

  fn parse_error(&self) -> String {
    "pom.xml 存在但无法解析".to_string()
  }

  fn environment_tools(&self, _dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![("mvn", "Maven（mvn）", "https://maven.apache.org/download.cgi")]
  }

  fn task_spec(
    &self,
    dir: &Path,
    script: &str,
    _package_manager: &str,
  ) -> Result<TaskSpec, String> {
    if script == "install" {
      // Maven "install" equivalent: resolve + download dependencies.
      return Ok(TaskSpec {
        program: mvn_program().to_string(),
        args: vec!["dependency:resolve".to_string()],
        envs: vec![("MAVEN_OPTS".to_string(), "-Dstyle.color=always".to_string())],
        started_message: "依赖下载已开始（mvn dependency:resolve）".to_string(),
      });
    }

    // Re-read the pom so a stale `run` from an old config is rejected on
    // non-Spring projects (same honesty rule the script list follows).
    let spring_boot = std::fs::read_to_string(dir.join("pom.xml"))
      .map(|content| is_spring_boot(&content))
      .unwrap_or(false);

    let args: Vec<String> = match script {
      "run" if spring_boot => vec!["spring-boot:run".to_string()],
      "package" => vec!["package".to_string(), "-DskipTests".to_string()],
      "test" => vec!["test".to_string()],
      "run" => return Err("该项目不是 Spring Boot 工程，无 mvn spring-boot:run 任务".to_string()),
      _ => return Err("不支持的 Maven 任务".to_string()),
    };

    Ok(TaskSpec {
      program: mvn_program().to_string(),
      args,
      envs: vec![("MAVEN_OPTS".to_string(), "-Dstyle.color=always".to_string())],
      started_message: "项目已启动".to_string(),
    })
  }
}
