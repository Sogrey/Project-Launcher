//! Node.js project kind: `package.json`, scripts from its `scripts` map,
//! npm / pnpm / yarn as package managers.

use std::path::Path;

use crate::commands::{
  detect_package_manager_for_dir, is_listed_script_name, parse_package_json,
  path_to_string, project_name_from_path, Project,
};

use super::{ProjectKind, TaskSpec};

pub struct NodeKind;

fn pm_program(package_manager: &str) -> &'static str {
  #[cfg(windows)]
  {
    match package_manager {
      "pnpm" => "pnpm.cmd",
      "yarn" => "yarn.cmd",
      _ => "npm.cmd",
    }
  }
  #[cfg(not(windows))]
  {
    match package_manager {
      "pnpm" => "pnpm",
      "yarn" => "yarn",
      _ => "npm",
    }
  }
}

fn is_valid_pm(pm: &str) -> bool {
  matches!(pm, "npm" | "pnpm" | "yarn")
}

impl ProjectKind for NodeKind {
  fn type_key(&self) -> &'static str {
    "node"
  }

  fn has_manifest(&self, dir: &Path) -> bool {
    dir.join("package.json").is_file()
  }

  fn detect(&self, dir: &Path) -> Option<Project> {
    let scripts = parse_package_json(dir)?;
    Some(Project {
      name: project_name_from_path(dir),
      path: path_to_string(dir),
      scripts,
      project_type: "node".to_string(),
      package_manager: detect_package_manager_for_dir(dir),
    })
  }

  fn parse_error(&self) -> String {
    "package.json 存在但无法解析 scripts".to_string()
  }

  fn environment_tools(&self, _dir: &Path) -> Vec<(&'static str, &'static str, &'static str)> {
    vec![("node", "Node.js", "https://nodejs.org")]
  }

  fn task_spec(
    &self,
    _dir: &Path,
    script: &str,
    package_manager: &str,
  ) -> Result<TaskSpec, String> {
    if script == "install" {
      if !is_valid_pm(package_manager) {
        return Err("不支持的包管理器".to_string());
      }
      return Ok(TaskSpec {
        program: pm_program(package_manager).to_string(),
        args: vec!["install".to_string()],
        envs: vec![],
        started_message: "依赖安装已开始".to_string(),
      });
    }

    if !is_listed_script_name(script) {
      return Err(
        "非法脚本名：已过滤注释/元数据类脚本（//、#、@ 等），且须以字母数字或 _ 开头".to_string(),
      );
    }
    if !is_valid_pm(package_manager) {
      return Err("不支持的包管理器".to_string());
    }

    // yarn runs scripts without `run`; npm / pnpm need it.
    let args = if package_manager == "yarn" {
      vec![script.to_string()]
    } else {
      vec!["run".to_string(), script.to_string()]
    };

    Ok(TaskSpec {
      program: pm_program(package_manager).to_string(),
      args,
      envs: vec![("FORCE_COLOR".to_string(), "1".to_string())],
      started_message: "项目已启动".to_string(),
    })
  }
}
