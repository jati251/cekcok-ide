use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

pub struct TerminalProcess {
    pub child: Child,
    pub generation: u64,
}

pub struct TerminalState {
    pub processes: Arc<Mutex<HashMap<String, TerminalProcess>>>,
    next_generation: AtomicU64,
}

impl Default for TerminalState {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalState {
    pub fn new() -> Self {
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
            next_generation: AtomicU64::new(1),
        }
    }

    pub fn kill_all(&self) {
        let mut guard = self
            .processes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (_, mut proc) in guard.drain() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TerminalOutputPayload {
    pub session_id: String,
    pub data: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TerminalExitPayload {
    pub session_id: String,
    pub code: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub is_ignored: bool,
}

fn build_shell_command(cmd: &str, cwd: &str) -> Command {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = Command::new("powershell.exe");
        c.arg("-Command").arg(cmd);
        c
    };

    #[cfg(not(target_os = "windows"))]
    let mut command = {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    };

    command.current_dir(cwd);
    command
}

#[tauri::command]
pub async fn read_dir(path: String, show_hidden: Option<bool>) -> Result<Vec<FileNode>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut files = Vec::new();
        let dir_path = Path::new(&path);
        let allow_hidden = show_hidden.unwrap_or(true);

        if !dir_path.exists() || !dir_path.is_dir() {
            return Err(format!("Path {} is not a valid directory", path));
        }

        let entries = fs::read_dir(dir_path).map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let path_buf = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();

            let is_hidden = file_name.starts_with('.');
            let is_ignored = is_hidden_or_ignored_name(&file_name);

            if is_hidden && !allow_hidden {
                continue;
            }

            files.push(FileNode {
                name: file_name,
                path: path_buf.to_string_lossy().into_owned(),
                is_dir: path_buf.is_dir(),
                is_hidden,
                is_ignored,
            });
        }

        // Sort: directories first, then alphabetically
        files.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));

        Ok(files)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn is_hidden_or_ignored_name(name: &str) -> bool {
    matches!(
        name,
        "node_modules"
            | ".git"
            | "dist"
            | "build"
            | "target"
            | ".next"
            | ".turbo"
            | ".DS_Store"
            | ".cache"
            | "out"
            | "coverage"
    )
}

#[tauri::command]
pub async fn read_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || fs::read_to_string(path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_file_bytes(path: String) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || fs::read(path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn write_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        fs::write(path, content).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn write_file_bytes(path: String, bytes: Vec<u8>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || fs::write(path, bytes).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_file(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        fs::File::create(p).map(|_| ()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_dir(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || fs::create_dir_all(path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_path(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        if !p.exists() {
            return Err(format!("Path {} does not exist", path));
        }

        if p.is_dir() {
            fs::remove_dir_all(p).map_err(|e| e.to_string())
        } else {
            fs::remove_file(p).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rename_path(old_path: String, new_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        fs::rename(old_path, new_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn copy_dir_all(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> Result<(), std::io::Error> {
    fs::create_dir_all(&dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_all(entry.path(), dst.as_ref().join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), dst.as_ref().join(entry.file_name()))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn copy_path(source_path: String, target_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = Path::new(&source_path);
        let dst = Path::new(&target_path);

        if !src.exists() {
            return Err(format!("Source path {} does not exist", source_path));
        }

        if src.is_dir() {
            if let Ok(canon_src) = src.canonicalize() {
                if let Some(dst_parent) = dst.parent() {
                    if let Ok(canon_parent) = dst_parent.canonicalize() {
                        let resolved_dst = dst
                            .file_name()
                            .map(|name| canon_parent.join(name))
                            .unwrap_or(canon_parent);
                        if resolved_dst.starts_with(&canon_src) {
                            return Err("Cannot copy a directory into itself".to_string());
                        }
                    }
                }
            }
            copy_dir_all(src, dst).map_err(|e| e.to_string())
        } else {
            fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn duplicate_path(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = Path::new(&path);
        if !src.exists() {
            return Err(format!("Path {} does not exist", path));
        }

        let parent = src.parent().unwrap_or(Path::new(""));
        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("untitled");
        let ext = src.extension().and_then(|s| s.to_str());

        let mut counter = 1;
        let mut new_path_buf;
        loop {
            let new_name = if let Some(e) = ext {
                format!("{} copy {}.{}", stem, counter, e)
            } else {
                format!("{} copy {}", stem, counter)
            };
            new_path_buf = parent.join(new_name);
            if !new_path_buf.exists() {
                break;
            }
            counter += 1;
        }

        let new_path = new_path_buf.to_string_lossy().to_string();
        if src.is_dir() {
            copy_dir_all(src, &new_path_buf).map_err(|e| e.to_string())?;
        } else {
            fs::copy(src, &new_path_buf).map_err(|e| e.to_string())?;
        }

        Ok(new_path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(format!("Path {} does not exist", path));
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path))
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = p.parent() {
            Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn execute_shell(cmd: String, cwd: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = build_shell_command(&cmd, &cwd)
            .output()
            .map_err(|e| e.to_string())?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = format!("{}{}", stdout, stderr);

        if output.status.success() {
            Ok(combined)
        } else {
            Err(combined)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn change_dir(current: String, target: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let curr_path = Path::new(&current);
        let target_path = Path::new(&target);

        let resolved = if target_path.is_absolute() {
            target_path.to_path_buf()
        } else {
            curr_path.join(target_path)
        };

        let canonical = resolved.canonicalize().map_err(|e| e.to_string())?;
        if !canonical.is_dir() {
            return Err(format!("{} is not a directory", target));
        }

        Ok(canonical.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn spawn_shell(
    app: AppHandle,
    state: State<'_, TerminalState>,
    cmd: &str,
    cwd: &str,
    session_id: Option<String>,
) -> Result<(), String> {
    let sid = session_id.unwrap_or_else(|| "term-1".to_string());

    // Kill any existing process for this session before spawning a new one
    let _ = kill_shell(state.clone(), Some(sid.clone()));

    let mut command = build_shell_command(cmd, cwd);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    let stdout = child.stdout.take().ok_or("Failed to capture stdout")?;
    let stderr = child.stderr.take().ok_or("Failed to capture stderr")?;
    let generation = state.next_generation.fetch_add(1, Ordering::Relaxed);

    {
        let mut processes_guard = state
            .processes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        processes_guard.insert(sid.clone(), TerminalProcess { child, generation });
    }

    let app_out = app.clone();
    let sid_out = sid.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            let _ = app_out.emit(
                "terminal-output",
                TerminalOutputPayload {
                    session_id: sid_out.clone(),
                    data: format!("{}\r\n", line),
                },
            );
        }
    });

    let app_err = app.clone();
    let sid_err = sid.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            let _ = app_err.emit(
                "terminal-output",
                TerminalOutputPayload {
                    session_id: sid_err.clone(),
                    data: format!("\x1b[31m{}\x1b[0m\r\n", line),
                },
            );
        }
    });

    // Wait for this specific generation's process to exit
    let app_exit = app;
    let processes = state.processes.clone();
    let sid_exit = sid;
    std::thread::spawn(move || {
        let mut exit_status = None;
        let mut still_active_generation = true;

        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let mut guard = processes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match guard.get_mut(&sid_exit) {
                Some(proc) if proc.generation == generation => match proc.child.try_wait() {
                    Ok(Some(status)) => {
                        exit_status = Some(status);
                        guard.remove(&sid_exit);
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        guard.remove(&sid_exit);
                        break;
                    }
                },
                _ => {
                    // Process was killed or replaced by a newer command in this session
                    still_active_generation = false;
                    break;
                }
            }
        }

        if still_active_generation {
            let _ = app_exit.emit(
                "terminal-exit",
                TerminalExitPayload {
                    session_id: sid_exit,
                    code: exit_status.and_then(|s| s.code()),
                },
            );
        }
    });

    Ok(())
}

#[tauri::command]
pub fn kill_shell(
    state: State<'_, TerminalState>,
    session_id: Option<String>,
) -> Result<(), String> {
    let mut processes_guard = state
        .processes
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(sid) = session_id {
        if let Some(mut proc) = processes_guard.remove(&sid) {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    } else {
        for (_, mut proc) in processes_guard.drain() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
        }
    }
    Ok(())
}
