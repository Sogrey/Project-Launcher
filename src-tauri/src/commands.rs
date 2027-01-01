use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter};
use tauri_plugin_store::StoreExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

lazy_static::lazy_static! {
  static ref RUNNING_PROCESSES: Mutex<HashMap<String, Child>> = Mutex::new(HashMap::new());
  static ref SCRIPT_RE: Regex = Regex::new(r"^[a-zA-Z0-9_:-]+$").unwrap();
  static ref ANSI_RE: Regex = Regex::new(r"\x1b\[[0-9;]*[a-zA-Z]").unwrap();
  static ref PORT_URL_RE: Regex =
    Regex::new(r"(?i)(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\]):(\d{2,5})").unwrap();
  static ref PORT_FALLBACK_RE: Regex = Regex::new(r":(\d{4,5})\b").unwrap();
  // First `name = "…"` key in Cargo.toml (the [package] section in practice).
  static ref CARGO_NAME_RE: Regex = Regex::new(r#"(?m)^\s*name\s*=\s*\"([^\"]+)\""#).unwrap();
}

const LOG_FLUSH_INTERVAL: Duration = Duration::from_millis(200);
const LOG_FLUSH_LINES: usize = 50;
const MAX_PATH_LEN: usize = 4096;
/// Max length of a user-authored custom command (guards accidental paste).
const MAX_CUSTOM_COMMAND_LEN: usize = 4096;
/// Soft cap for all tracked scripts (dev + build + install, …).
const MAX_RUNNING_PROCESSES: usize = 20;

/// Hide console windows when spawning helper tools / child processes on Windows.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Keep the desktop responsive while many npm/pnpm jobs run.
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

fn script_from_run_id(run_id: &str) -> &str {
  run_id.rsplit_once('@').map(|(_, script)| script).unwrap_or(run_id)
}

fn admission_error(processes: &HashMap<String, Child>, project_id: &str, _script: &str) -> Option<String> {
  // Heavy build concurrency is enforced on the frontend via a queue.
  // Backend only guards duplicates + a hard safety cap.
  if processes.contains_key(project_id) {
    Some("该脚本已在运行中".to_string())
  } else if processes.len() >= MAX_RUNNING_PROCESSES {
    Some(format!(
      "同时运行进程数不能超过 {}",
      MAX_RUNNING_PROCESSES
    ))
  } else {
    None
  }
}

const DEFAULT_HEAVY_CONCURRENCY: u32 = 3;
const MIN_HEAVY_CONCURRENCY: u32 = 1;
const MAX_HEAVY_CONCURRENCY: u32 = 8;

fn default_heavy_concurrency_limit() -> u32 {
  DEFAULT_HEAVY_CONCURRENCY
}

fn clamp_heavy_concurrency(n: u32) -> u32 {
  n.clamp(MIN_HEAVY_CONCURRENCY, MAX_HEAVY_CONCURRENCY)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
  pub total_bytes: u64,
  pub available_bytes: u64,
  /// 0–100 from OS (Windows) or derived elsewhere.
  pub memory_load_percent: u32,
}

#[tauri::command]
pub fn get_memory_status() -> Result<MemoryStatus, String> {
  #[cfg(windows)]
  {
    #[repr(C)]
    struct MemoryStatusEx {
      length: u32,
      memory_load: u32,
      total_phys: u64,
      avail_phys: u64,
      total_page_file: u64,
      avail_page_file: u64,
      total_virtual: u64,
      avail_virtual: u64,
      avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
      fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut status = MemoryStatusEx {
      length: std::mem::size_of::<MemoryStatusEx>() as u32,
      memory_load: 0,
      total_phys: 0,
      avail_phys: 0,
      total_page_file: 0,
      avail_page_file: 0,
      total_virtual: 0,
      avail_virtual: 0,
      avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 {
      return Err("无法读取内存状态".to_string());
    }
    return Ok(MemoryStatus {
      total_bytes: status.total_phys,
      available_bytes: status.avail_phys,
      memory_load_percent: status.memory_load,
    });
  }

  #[cfg(target_os = "linux")]
  {
    let content =
      std::fs::read_to_string("/proc/meminfo").map_err(|e| format!("读取 meminfo 失败: {e}"))?;
    let mut total_kb = 0u64;
    let mut available_kb = 0u64;
    for line in content.lines() {
      if let Some(rest) = line.strip_prefix("MemTotal:") {
        total_kb = rest
          .split_whitespace()
          .next()
          .and_then(|s| s.parse().ok())
          .unwrap_or(0);
      } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
        available_kb = rest
          .split_whitespace()
          .next()
          .and_then(|s| s.parse().ok())
          .unwrap_or(0);
      }
    }
    if total_kb == 0 {
      return Err("无法解析 MemTotal".to_string());
    }
    let used = total_kb.saturating_sub(available_kb);
    let load = ((used as f64 / total_kb as f64) * 100.0).round() as u32;
    return Ok(MemoryStatus {
      total_bytes: total_kb * 1024,
      available_bytes: available_kb * 1024,
      memory_load_percent: load.min(100),
    });
  }

  #[cfg(not(any(windows, target_os = "linux")))]
  {
    Err("当前平台暂不支持内存检测".to_string())
  }
}

/// Fast-fail before spawn so a rejected build never starts allocating memory.
fn precheck_can_start(project_id: &str, script: &str) -> Result<(), String> {
  let processes = lock_processes();
  if let Some(message) = admission_error(&processes, project_id, script) {
    Err(message)
  } else {
    Ok(())
  }
}

fn spawn_creation_flags() -> u32 {
  #[cfg(windows)]
  {
    CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
  }
  #[cfg(not(windows))]
  {
    0
  }
}

fn lock_processes() -> MutexGuard<'static, HashMap<String, Child>> {
  RUNNING_PROCESSES
    .lock()
    .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn path_to_string(path: &Path) -> String {
  let s = path.to_string_lossy().to_string();
  #[cfg(windows)]
  {
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
      return stripped.to_string();
    }
  }
  s
}

/// Lightweight input checks (length / null bytes) without requiring the path to exist.
fn validate_path_input(path: &str) -> Result<(), String> {
  if path.is_empty() || path.len() > MAX_PATH_LEN {
    return Err("路径无效或过长".to_string());
  }
  if path.contains('\0') {
    return Err("路径包含非法字符".to_string());
  }
  Ok(())
}

/// Validate and canonicalize a directory path from the frontend.
pub(crate) fn validate_dir_path(path: &str) -> Result<PathBuf, String> {
  validate_path_input(path)?;

  let raw = Path::new(path);
  if !raw.is_dir() {
    return Err("路径不是有效目录".to_string());
  }

  let canonical = raw
    .canonicalize()
    .map_err(|e| format!("无法解析路径: {}", e))?;

  if !canonical.is_dir() {
    return Err("规范化后的路径不是目录".to_string());
  }

  Ok(canonical)
}

/// Encode path to a stable id. Non-alphanumeric chars become `_HEX_` so that
/// paths differing only by `-` vs `_` (or other punctuation) never collide.
///
/// Breaking change vs early builds that collapsed all non-alnum to `_`.
/// Run ids are in-memory only (not persisted in app config); restart the app
/// after upgrading if any external tooling assumed the old format.
fn project_id_from_path(path: &str) -> String {
  let mut out = String::with_capacity(path.len() * 2);
  for c in path.chars() {
    if c.is_alphanumeric() {
      out.push(c);
    } else {
      out.push('_');
      out.push_str(&format!("{:X}", c as u32));
      out.push('_');
    }
  }
  out
}

/// Unique run id so one project can run multiple scripts in parallel.
fn run_id_from(path: &str, script: &str) -> String {
  format!("{}@{}", project_id_from_path(path), script)
}

fn project_name_from_path(path: &Path) -> String {
  path
    .file_name()
    .and_then(|n| n.to_str())
    .unwrap_or("unknown")
    .to_string()
}

fn is_valid_script(script: &str) -> bool {
  !script.is_empty() && SCRIPT_RE.is_match(script)
}

/// Detect package.json "fake comment" / metadata script keys.
///
/// - Short-circuit vs `SCRIPT_RE` (redundant but explicit): prefixes like `//`, `#`, `@`,
///   `/*`, `*`, `!`, `?`, `;` are already rejected by `^[a-zA-Z0-9_:-]+$`.
/// - Necessary beyond the regex: reject names that match the regex but start with `-` or `:`
///   (allowed by charset, not treated as runnable listing names).
fn is_pseudo_comment_script_key(name: &str) -> bool {
  let trimmed = name.trim_start();
  if trimmed.is_empty() {
    return true;
  }
  // Explicit comment / metadata prefixes used in the wild (also rejected by SCRIPT_RE).
  if trimmed.starts_with("//")
    || trimmed.starts_with('#')
    || trimmed.starts_with('@')
    || trimmed.starts_with("/*")
    || trimmed.starts_with('*')
    || trimmed.starts_with('!')
    || trimmed.starts_with('?')
    || trimmed.starts_with(';')
  {
    return true;
  }
  // Necessary: must start with ASCII letter, digit, or underscore
  // (rejects leading `-` / `:` which SCRIPT_RE alone would allow).
  !matches!(
    trimmed.chars().next(),
    Some('a'..='z' | 'A'..='Z' | '0'..='9' | '_')
  )
}

/// Authoritative runnable script name check (scan + start/stop).
/// Keep in sync with frontend `isListedScriptName` in `src/stores/project.ts`.
fn is_listed_script_name(name: &str) -> bool {
  !is_pseudo_comment_script_key(name) && is_valid_script(name.trim())
}

fn is_valid_package_manager(pm: &str) -> bool {
  matches!(pm, "npm" | "pnpm" | "yarn" | "cargo")
}

fn strip_ansi(input: &str) -> String {
  ANSI_RE.replace_all(input, "").to_string()
}

fn extract_port_from_line(line: &str) -> Option<String> {
  let plain = strip_ansi(line);
  if let Some(captures) = PORT_URL_RE.captures(&plain) {
    return Some(captures[1].to_string());
  }

  let lower = plain.to_lowercase();
  if lower.contains("local:")
    || lower.contains("localhost")
    || lower.contains("network:")
    || lower.contains("127.0.0.1")
  {
    if let Some(captures) = PORT_FALLBACK_RE.captures(&plain) {
      return Some(captures[1].to_string());
    }
  }

  None
}

fn pm_program(package_manager: &str) -> &'static str {
  #[cfg(windows)]
  {
    match package_manager {
      "pnpm" => "pnpm.cmd",
      "yarn" => "yarn.cmd",
      // cargo.exe resolves via PATHEXT without the .cmd shim npm/pnpm need.
      "cargo" => "cargo",
      _ => "npm.cmd",
    }
  }
  #[cfg(not(windows))]
  {
    match package_manager {
      "pnpm" => "pnpm",
      "yarn" => "yarn",
      "cargo" => "cargo",
      _ => "npm",
    }
  }
}

fn kill_process_tree(child: &mut Child) {
  let pid = child.id();

  #[cfg(windows)]
  {
    // Without CREATE_NO_WINDOW, each taskkill flashes a black console and steals focus.
    let _ = Command::new("taskkill")
      .args(["/F", "/T", "/PID", &pid.to_string()])
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .creation_flags(CREATE_NO_WINDOW)
      .status();
  }

  #[cfg(unix)]
  {
    // Negative PID targets the process group created via process_group(0).
    let _ = Command::new("kill")
      .args(["-TERM", &format!("-{}", pid)])
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .status();
    thread::sleep(Duration::from_millis(200));
    let _ = Command::new("kill")
      .args(["-KILL", &format!("-{}", pid)])
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .status();
  }

  let _ = child.kill();
  let _ = child.wait();
}

fn kill_and_emit(app_handle: &AppHandle, project_id: String, mut child: Child) {
  kill_process_tree(&mut child);
  let _ = app_handle.emit("project:stopped", project_id);
}

/// Kill multiple process trees in parallel so batch stop does not wait serially.
fn kill_children_parallel(app_handle: AppHandle, children: Vec<(String, Child)>) {
  if children.is_empty() {
    return;
  }
  if children.len() == 1 {
    let (project_id, child) = children.into_iter().next().unwrap();
    kill_and_emit(&app_handle, project_id, child);
    return;
  }

  let mut handles = Vec::with_capacity(children.len());
  for (project_id, child) in children {
    let app = app_handle.clone();
    handles.push(thread::spawn(move || {
      kill_and_emit(&app, project_id, child);
    }));
  }
  for handle in handles {
    let _ = handle.join();
  }
}

fn default_package_manager() -> String {
  "npm".to_string()
}

fn default_project_type() -> String {
  "node".to_string()
}

/// Fixed cargo task catalogue shown as the "script list" for Rust projects.
/// Keys must satisfy SCRIPT_RE (they become part of runId);
/// values are the display command. Mirror of `cargo_script_args`.
fn rust_script_actions() -> Vec<(String, String)> {
  vec![
    ("run".to_string(), "cargo run".to_string()),
    ("run-release".to_string(), "cargo run --release".to_string()),
    ("check".to_string(), "cargo check".to_string()),
    ("build".to_string(), "cargo build".to_string()),
    (
      "build-release".to_string(),
      "cargo build --release".to_string()
    ),
    ("clippy".to_string(), "cargo clippy".to_string()),
    ("test".to_string(), "cargo test".to_string()),
  ]
}

/// Map a rust task key to `cargo` args (mirror of `rust_script_actions`).
fn cargo_script_args(script: &str) -> Option<Vec<&'static str>> {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
  pub name: String,
  pub path: String,
  pub scripts: Vec<(String, String)>,
  /// Project kind: `node` (package.json) or `rust` (Cargo.toml).
  #[serde(default = "default_project_type", rename = "projectType")]
  pub project_type: String,
  /// Preferred package manager for this project (`npm` | `pnpm` | `yarn` | `cargo`).
  #[serde(default = "default_package_manager", rename = "packageManager")]
  pub package_manager: String,
}

/// Parse Corepack-style `packageManager` / `devEngines.packageManager` values.
fn pm_name_from_field(value: &serde_json::Value) -> Option<String> {
  match value {
    serde_json::Value::String(s) => {
      let name = s
        .trim()
        .trim_start_matches('^')
        .split('@')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
      match name.as_str() {
        "npm" | "pnpm" | "yarn" => Some(name),
        _ => None, // bun etc. — fall through to lockfile / default
      }
    }
    serde_json::Value::Object(map) => {
      let name = map
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
      match name.as_str() {
        "npm" | "pnpm" | "yarn" => Some(name),
        _ => None,
      }
    }
    _ => None,
  }
}

fn read_declared_package_manager(dir: &Path) -> Option<String> {
  let content = std::fs::read_to_string(dir.join("package.json")).ok()?;
  let json: serde_json::Value = serde_json::from_str(&content).ok()?;
  if let Some(pm) = json.get("packageManager").and_then(pm_name_from_field) {
    return Some(pm);
  }
  if let Some(pm) = json
    .get("devEngines")
    .and_then(|d| d.get("packageManager"))
    .and_then(pm_name_from_field)
  {
    return Some(pm);
  }
  None
}

fn read_lockfile_package_manager(dir: &Path) -> Option<String> {
  if dir.join("pnpm-lock.yaml").is_file() {
    return Some("pnpm".to_string());
  }
  if dir.join("yarn.lock").is_file() {
    return Some("yarn".to_string());
  }
  if dir.join("package-lock.json").is_file() || dir.join("npm-shrinkwrap.json").is_file() {
    return Some("npm".to_string());
  }
  None
}

/// Detect preferred PM: package.json declaration → lockfile → walk parents → default npm.
pub(crate) fn detect_package_manager_for_dir(start: &Path) -> String {
  let mut dir = start.to_path_buf();
  for _ in 0..5 {
    if let Some(pm) = read_declared_package_manager(&dir) {
      return pm;
    }
    if let Some(pm) = read_lockfile_package_manager(&dir) {
      return pm;
    }
    if !dir.pop() {
      break;
    }
  }
  default_package_manager()
}

fn project_from_dir(path: &Path) -> Option<Project> {
  if path.join("package.json").is_file() {
    let scripts = parse_package_json(path)?;
    Some(Project {
      name: project_name_from_path(path),
      path: path_to_string(path),
      scripts,
      project_type: "node".to_string(),
      package_manager: detect_package_manager_for_dir(path),
    })
  } else if path.join("Cargo.toml").is_file() {
    // Skip cargo workspace roots without their own [package].
    let content = std::fs::read_to_string(path.join("Cargo.toml")).ok()?;
    if !content.contains("[package]") {
      return None;
    }
    Some(Project {
      name: cargo_package_name(path, &content),
      path: path_to_string(path),
      scripts: rust_script_actions(),
      project_type: "rust".to_string(),
      package_manager: "cargo".to_string(),
    })
  } else {
    None
  }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StartResult {
  pub success: bool,
  pub message: String,
  pub project_id: String,
}

fn parse_package_json(path: &Path) -> Option<Vec<(String, String)>> {
  let content = std::fs::read_to_string(path.join("package.json")).ok()?;
  let json: serde_json::Value = serde_json::from_str(&content).ok()?;
  let scripts = json.get("scripts")?.as_object()?;
  Some(
    scripts
      .iter()
      .filter(|(k, _)| is_listed_script_name(k))
      .map(|(k, v)| (k.trim().to_string(), v.as_str().unwrap_or("").to_string()))
      .collect(),
  )
}

fn scan_directory_recursive(dir: &Path, depth: usize, max_depth: usize) -> Vec<Project> {
  let mut projects = Vec::new();

  if depth > max_depth {
    return projects;
  }

  let entries = match std::fs::read_dir(dir) {
    Ok(e) => e,
    Err(_) => return projects,
  };

  for entry in entries.flatten() {
    let path = entry.path();

    if path.is_dir() {
      if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name == "node_modules" || name == "target" || name.starts_with('.') {
          continue;
        }
      }

      let has_manifest =
        path.join("package.json").is_file() || path.join("Cargo.toml").is_file();
      if has_manifest {
        if let Some(project) = project_from_dir(&path) {
          projects.push(project);
        }
      } else {
        projects.extend(scan_directory_recursive(&path, depth + 1, max_depth));
      }
    }
  }

  projects
}

fn flush_logs(app: &AppHandle, project_id: &str, buffer: &mut Vec<String>) {
  if buffer.is_empty() {
    return;
  }
  let chunk = buffer.join("\n") + "\n";
  buffer.clear();
  let _ = app.emit("project:log", (project_id.to_string(), chunk));
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(
  app: AppHandle,
  project_id: String,
  reader: R,
  readers_done: Arc<AtomicUsize>,
) {
  thread::spawn(move || {
    let mut reader = BufReader::new(reader);
    let mut line_buf = String::new();
    let mut batch: Vec<String> = Vec::new();
    let mut last_flush = Instant::now();

    loop {
      match reader.read_line(&mut line_buf) {
        Ok(0) => break,
        Ok(_) => {
          let line = line_buf.trim_end_matches(['\r', '\n']).to_string();
          line_buf.clear();

          if let Some(port) = extract_port_from_line(&line) {
            let _ = app.emit("project:port", (project_id.clone(), port));
          }

          batch.push(line);
          if batch.len() >= LOG_FLUSH_LINES || last_flush.elapsed() >= LOG_FLUSH_INTERVAL {
            flush_logs(&app, &project_id, &mut batch);
            last_flush = Instant::now();
          }
        }
        Err(_) => break,
      }
    }

    flush_logs(&app, &project_id, &mut batch);

    if readers_done.fetch_add(1, Ordering::SeqCst) == 1 {
      reap_and_emit_exit(&app, &project_id);
    }
  });
}

fn begin_tracked_process(
  app_handle: AppHandle,
  project_id: String,
  mut child: Child,
) -> Result<(), String> {
  let stdout = match child.stdout.take() {
    Some(s) => s,
    None => {
      let _ = child.kill();
      return Err("无法获取标准输出".to_string());
    }
  };

  let stderr = match child.stderr.take() {
    Some(s) => s,
    None => {
      let _ = child.kill();
      return Err("无法获取错误输出".to_string());
    }
  };

  // Check + insert under one lock; kill rejected orphans only after releasing
  // the mutex so taskkill / wait cannot block other stop/start commands (R3-01).
  let mut orphan: Option<Child> = Some(child);
  let rejected: Option<String> = {
    let mut processes = lock_processes();
    let script = script_from_run_id(&project_id);
    if let Some(message) = admission_error(&processes, &project_id, script) {
      Some(message)
    } else if let Some(admitted) = orphan.take() {
      processes.insert(project_id.clone(), admitted);
      None
    } else {
      Some("内部错误：进程句柄丢失".to_string())
    }
  };

  if let Some(message) = rejected {
    if let Some(mut child) = orphan {
      kill_process_tree(&mut child);
    }
    return Err(message);
  }

  let readers_done = Arc::new(AtomicUsize::new(0));
  spawn_log_reader(
    app_handle.clone(),
    project_id.clone(),
    stdout,
    readers_done.clone(),
  );
  spawn_log_reader(app_handle, project_id, stderr, readers_done);
  Ok(())
}

fn reap_and_emit_exit(app: &AppHandle, project_id: &str) {
  let mut processes = lock_processes();
  if let Some(mut child) = processes.remove(project_id) {
    let code = match child.wait() {
      Ok(status) => status.code().unwrap_or(-1),
      Err(_) => -1,
    };
    let success = code == 0;
    let _ = app.emit(
      "project:exited",
      json!({
        "project_id": project_id,
        "code": code,
        "success": success,
      }),
    );
  }
}

#[tauri::command]
pub fn scan_project(path: String) -> Result<Option<Project>, String> {
  let dir = validate_dir_path(&path)?;

  if dir.join("package.json").is_file() {
    return match project_from_dir(&dir) {
      Some(p) => Ok(Some(p)),
      None => Err("package.json 存在但无法解析 scripts".to_string()),
    };
  }

  if dir.join("Cargo.toml").is_file() {
    return match project_from_dir(&dir) {
      Some(p) => Ok(Some(p)),
      None => Err("Cargo.toml 存在但无法解析（缺少 [package] 段？）".to_string()),
    };
  }

  Ok(None)
}

#[tauri::command]
pub fn scan_directory(path: String) -> Result<Vec<Project>, String> {
  let dir = validate_dir_path(&path)?;
  Ok(scan_directory_recursive(&dir, 0, 3))
}

/// Re-detect preferred package manager for an existing project directory.
#[tauri::command]
pub fn detect_package_manager(path: String) -> Result<String, String> {
  let dir = validate_dir_path(&path)?;
  Ok(detect_package_manager_for_dir(&dir))
}

#[tauri::command]
pub fn start_project(
  app_handle: AppHandle,
  path: String,
  script: String,
  package_manager: String,
) -> StartResult {
  let validated_path = match validate_dir_path(&path) {
    Ok(p) => p,
    Err(message) => {
      return StartResult {
        success: false,
        message,
        project_id: run_id_from(&path, &script),
      };
    }
  };

  if !is_listed_script_name(&script) {
    return StartResult {
      success: false,
      message: "非法脚本名：已过滤注释/元数据类脚本（//、#、@ 等），且须以字母数字或 _ 开头"
        .to_string(),
      project_id: run_id_from(&path, &script),
    };
  }

  let project_id = run_id_from(&path, &script);

  if !is_valid_package_manager(&package_manager) {
    return StartResult {
      success: false,
      message: "不支持的包管理器".to_string(),
      project_id,
    };
  }

  if let Err(message) = precheck_can_start(&project_id, &script) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  let program = pm_program(&package_manager);
  let mut cmd = Command::new(program);
  match package_manager.as_str() {
    "cargo" => {
      let args = match cargo_script_args(&script) {
        Some(a) => a,
        None => {
          return StartResult {
            success: false,
            message: "不支持的 cargo 任务".to_string(),
            project_id,
          };
        }
      };
      for a in args {
        cmd.arg(a);
      }
      // Cargo ignores FORCE_COLOR; use its own env switch for colorful logs.
      cmd.env("CARGO_TERM_COLOR", "always");
    }
    "yarn" => {
      cmd.arg(&script);
    }
    _ => {
      cmd.arg("run").arg(&script);
    }
  }
  let workdir = path_to_string(&validated_path);
  cmd.current_dir(&workdir);
  cmd.env("FORCE_COLOR", "1");
  cmd.stdin(Stdio::null());
  cmd.stdout(Stdio::piped());
  cmd.stderr(Stdio::piped());

  #[cfg(windows)]
  cmd.creation_flags(spawn_creation_flags());

  #[cfg(unix)]
  {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
  }

  let child = match cmd.spawn() {
    Ok(c) => c,
    Err(e) => {
      return StartResult {
        success: false,
        message: format!("启动失败: {}", e),
        project_id,
      };
    }
  };

  if let Err(message) = begin_tracked_process(app_handle, project_id.clone(), child) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  StartResult {
    success: true,
    message: "项目已启动".to_string(),
    project_id,
  }
}

#[tauri::command]
pub fn install_project(
  app_handle: AppHandle,
  path: String,
  package_manager: String,
) -> StartResult {
  let script = "install".to_string();
  let validated_path = match validate_dir_path(&path) {
    Ok(p) => p,
    Err(message) => {
      return StartResult {
        success: false,
        message,
        project_id: run_id_from(&path, &script),
      };
    }
  };
  let project_id = run_id_from(&path, &script);

  if !is_valid_package_manager(&package_manager) {
    return StartResult {
      success: false,
      message: "不支持的包管理器".to_string(),
      project_id,
    };
  }

  if let Err(message) = precheck_can_start(&project_id, &script) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  let program = pm_program(&package_manager);
  let mut cmd = Command::new(program);
  match package_manager.as_str() {
    // Rust "install" equivalent: fetch registry deps without compiling.
    "cargo" => {
      cmd.arg("fetch");
      cmd.env("CARGO_TERM_COLOR", "always");
    }
    _ => {
      cmd.arg("install");
    }
  }
  let workdir = path_to_string(&validated_path);
  cmd.current_dir(&workdir);
  cmd.env("FORCE_COLOR", "1");
  cmd.stdin(Stdio::null());
  cmd.stdout(Stdio::piped());
  cmd.stderr(Stdio::piped());

  #[cfg(windows)]
  cmd.creation_flags(spawn_creation_flags());

  #[cfg(unix)]
  {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
  }

  let child = match cmd.spawn() {
    Ok(c) => c,
    Err(e) => {
      return StartResult {
        success: false,
        message: format!("安装启动失败: {}", e),
        project_id,
      };
    }
  };

  if let Err(message) = begin_tracked_process(app_handle, project_id.clone(), child) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  StartResult {
    success: true,
    message: "依赖安装已开始".to_string(),
    project_id,
  }
}

/// Build a shell that runs one user-authored command inside the project dir.
fn custom_command_shell(command: &str) -> Command {
  #[cfg(windows)]
  {
    let mut cmd = Command::new("cmd");
    // /D skips AutoRun; /C runs the command then exits. Pass the text verbatim:
    // std's normal quoting escapes inner quotes with backslashes, which cmd.exe
    // does not understand (e.g. `python -c "print(1)"`).
    cmd.raw_arg(format!("/D /C {}", command));
    cmd
  }
  #[cfg(not(windows))]
  {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", command]);
    cmd
  }
}

/// Run an arbitrary command (beyond package.json scripts) in the project dir.
/// It is tracked exactly like package scripts: logs, ports, stop, stop-all.
#[tauri::command]
pub fn start_custom_command(
  app_handle: AppHandle,
  path: String,
  command: String,
  key: String,
) -> StartResult {
  let key = key.trim().to_string();
  let fallback_id = run_id_from(&path, &key);

  let validated_path = match validate_dir_path(&path) {
    Ok(p) => p,
    Err(message) => {
      return StartResult {
        success: false,
        message,
        project_id: fallback_id,
      };
    }
  };

  if key == "install" || !is_listed_script_name(&key) {
    return StartResult {
      success: false,
      message: "非法自定义命令标识".to_string(),
      project_id: fallback_id,
    };
  }

  let command = command.trim().to_string();
  if command.is_empty() {
    return StartResult {
      success: false,
      message: "请输入要执行的命令".to_string(),
      project_id: fallback_id,
    };
  }
  if command.len() > MAX_CUSTOM_COMMAND_LEN {
    return StartResult {
      success: false,
      message: format!("命令过长（上限 {} 字符）", MAX_CUSTOM_COMMAND_LEN),
      project_id: fallback_id,
    };
  }
  if command.contains('\0') || command.contains('\r') || command.contains('\n') {
    return StartResult {
      success: false,
      message: "命令不能包含换行或空字符，请用 && 连接多条命令".to_string(),
      project_id: fallback_id,
    };
  }

  let project_id = run_id_from(&path, &key);

  if let Err(message) = precheck_can_start(&project_id, &key) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  let mut cmd = custom_command_shell(&command);
  let workdir = path_to_string(&validated_path);
  cmd.current_dir(&workdir);
  cmd.env("FORCE_COLOR", "1");
  cmd.stdin(Stdio::null());
  cmd.stdout(Stdio::piped());
  cmd.stderr(Stdio::piped());

  #[cfg(windows)]
  cmd.creation_flags(spawn_creation_flags());

  #[cfg(unix)]
  {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
  }

  let child = match cmd.spawn() {
    Ok(c) => c,
    Err(e) => {
      return StartResult {
        success: false,
        message: format!("启动失败: {}", e),
        project_id,
      };
    }
  };

  if let Err(message) = begin_tracked_process(app_handle, project_id.clone(), child) {
    return StartResult {
      success: false,
      message,
      project_id,
    };
  }

  StartResult {
    success: true,
    message: "自定义命令已启动".to_string(),
    project_id,
  }
}

#[tauri::command]
pub fn stop_project(app_handle: AppHandle, path: String, script: String) -> Result<bool, String> {
  validate_path_input(&path)?;
  if script != "install" && !is_listed_script_name(&script) {
    return Err("非法脚本名".to_string());
  }
  let project_id = run_id_from(&path, &script);

  let child = {
    let mut processes = lock_processes();
    processes.remove(&project_id)
  };

  if let Some(child) = child {
    kill_and_emit(&app_handle, project_id, child);
    Ok(true)
  } else {
    Ok(false)
  }
}

/// Stop every running script that belongs to a project path (parallel kill).
#[tauri::command]
pub fn stop_scripts_for_path(app_handle: AppHandle, path: String) -> Result<usize, String> {
  validate_path_input(&path)?;
  let prefix = format!("{}@", project_id_from_path(&path));

  let children: Vec<(String, Child)> = {
    let mut processes = lock_processes();
    let keys: Vec<String> = processes
      .keys()
      .filter(|id| id.starts_with(&prefix))
      .cloned()
      .collect();
    keys
      .into_iter()
      .filter_map(|id| processes.remove(&id).map(|child| (id, child)))
      .collect()
  };

  let count = children.len();
  kill_children_parallel(app_handle, children);
  Ok(count)
}

#[tauri::command]
pub fn stop_all_projects(app_handle: AppHandle) -> usize {
  let children: Vec<(String, Child)> = {
    let mut processes = lock_processes();
    processes.drain().collect()
  };
  let count = children.len();
  kill_children_parallel(app_handle, children);
  count
}

fn open_config_store(app_handle: &AppHandle) -> Option<std::sync::Arc<tauri_plugin_store::Store<tauri::Wry>>> {
  app_handle.store("config.json").ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
  pub id: String,
  pub name: String,
  pub projects: Vec<Project>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
  pub active_workspace_id: String,
  pub workspaces: Vec<Workspace>,
  /// Max concurrent build/install-class jobs; extras wait in a frontend queue.
  #[serde(default = "default_heavy_concurrency_limit")]
  pub heavy_concurrency_limit: u32,
}

fn new_workspace_id() -> String {
  format!(
    "ws_{}",
    std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map(|d| d.as_millis())
      .unwrap_or(0)
  )
}

fn default_app_config() -> AppConfig {
  let id = "ws_default".to_string();
  AppConfig {
    active_workspace_id: id.clone(),
    workspaces: vec![Workspace {
      id,
      name: "默认".to_string(),
      projects: Vec::new(),
    }],
    heavy_concurrency_limit: DEFAULT_HEAVY_CONCURRENCY,
  }
}

fn read_app_config_from_store(
  store: &std::sync::Arc<tauri_plugin_store::Store<tauri::Wry>>,
) -> AppConfig {
  // New format
  if let Some(value) = store.get("app_config") {
    if let Ok(config) = serde_json::from_value::<AppConfig>(value.clone()) {
      if !config.workspaces.is_empty() {
        return config;
      }
    }
  }

  // Migrate legacy flat projects / workspace_path
  let legacy_projects: Vec<Project> = store
    .get("projects")
    .and_then(|v| serde_json::from_value(v.clone()).ok())
    .unwrap_or_default();

  let mut config = default_app_config();
  if let Some(ws) = config.workspaces.first_mut() {
    ws.projects = legacy_projects;
  }

  store.set("app_config".to_string(), json!(config));
  let _ = store.delete("projects");
  let _ = store.delete("workspace_path");
  let _ = store.save();

  config
}

#[tauri::command]
pub fn load_app_config(app_handle: AppHandle) -> Result<AppConfig, String> {
  let store = open_config_store(&app_handle).ok_or_else(|| "无法打开配置存储".to_string())?;
  let config = read_app_config_from_store(&store);
  Ok(config)
}

#[tauri::command]
pub fn save_app_config(app_handle: AppHandle, mut config: AppConfig) -> Result<bool, String> {
  if config.workspaces.is_empty() {
    return Err("至少需要一个工作区".to_string());
  }
  if !config
    .workspaces
    .iter()
    .any(|w| w.id == config.active_workspace_id)
  {
    return Err("activeWorkspaceId 不存在".to_string());
  }

  config.heavy_concurrency_limit = clamp_heavy_concurrency(config.heavy_concurrency_limit);

  let store = open_config_store(&app_handle).ok_or_else(|| "无法打开配置存储".to_string())?;
  store.set("app_config".to_string(), json!(config));
  // Ensure legacy keys are gone after adopting the new model.
  let _ = store.delete("projects");
  let _ = store.delete("workspace_path");
  store
    .save()
    .map(|_| true)
    .map_err(|e| format!("保存配置失败: {}", e))
}

/// Helper kept for generating ids from the frontend when creating workspaces.
#[tauri::command]
pub fn create_workspace_id() -> String {
  new_workspace_id()
}
