use serde::{Deserialize, Serialize};
use std::process::{Command, Output};

#[derive(Debug, Serialize, Deserialize)]
pub struct GitFileChange {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitStatusResult {
    pub is_repo: bool,
    pub branch: String,
    pub staged: Vec<GitFileChange>,
    pub unstaged: Vec<GitFileChange>,
    pub ahead: usize,
    pub behind: usize,
}

fn run_git(cwd: &str, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_get_status(cwd: String) -> Result<GitStatusResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_git(&cwd, &["status", "--porcelain=v1", "-b"])?;

        if !output.status.success() {
            return Ok(GitStatusResult {
                is_repo: false,
                branch: String::new(),
                staged: Vec::new(),
                unstaged: Vec::new(),
                ahead: 0,
                behind: 0,
            });
        }

        let out_str = String::from_utf8_lossy(&output.stdout);
        let mut branch = "main".to_string();
        let mut ahead = 0;
        let mut behind = 0;
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();

        for line in out_str.lines() {
            if let Some(b_info) = line.strip_prefix("## ") {
                if let Some(pos) = b_info.find("...") {
                    branch = b_info[..pos].to_string();
                    if let Some(ahead_pos) = b_info.find("ahead ") {
                        let num_str: String = b_info[ahead_pos + 6..]
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        ahead = num_str.parse().unwrap_or(0);
                    }
                    if let Some(behind_pos) = b_info.find("behind ") {
                        let num_str: String = b_info[behind_pos + 7..]
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        behind = num_str.parse().unwrap_or(0);
                    }
                } else {
                    branch = b_info
                        .split_whitespace()
                        .next()
                        .unwrap_or("main")
                        .to_string();
                }
                continue;
            }

            let mut chars = line.chars();
            let (Some(x), Some(y)) = (chars.next(), chars.next()) else {
                continue;
            };
            let Some(rest) = line.get(3..) else {
                continue;
            };
            let file_path = rest.trim().to_string();
            if file_path.is_empty() {
                continue;
            }

            if x == '?' && y == '?' {
                unstaged.push(GitFileChange {
                    path: file_path,
                    status: "U".to_string(),
                });
            } else {
                if x != ' ' && x != '?' {
                    staged.push(GitFileChange {
                        path: file_path.clone(),
                        status: x.to_string(),
                    });
                }
                if y != ' ' && y != '?' {
                    unstaged.push(GitFileChange {
                        path: file_path,
                        status: y.to_string(),
                    });
                }
            }
        }

        Ok(GitStatusResult {
            is_repo: true,
            branch,
            staged,
            unstaged,
            ahead,
            behind,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_stage(cwd: String, files: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new("git");
        cmd.current_dir(&cwd);
        if files.is_empty() || (files.len() == 1 && files[0] == ".") {
            cmd.args(["add", "-A"]);
        } else {
            cmd.arg("add").arg("--").args(&files);
        }
        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok("Staged successfully".to_string())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_unstage(cwd: String, files: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new("git");
        cmd.current_dir(&cwd);
        if files.is_empty() || (files.len() == 1 && files[0] == ".") {
            cmd.args(["restore", "--staged", "."]);
        } else {
            cmd.arg("restore").arg("--staged").arg("--").args(&files);
        }
        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok("Unstaged successfully".to_string())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_discard(cwd: String, files: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        for f in &files {
            let _ = run_git(&cwd, &["restore", "--", f]);
            let _ = run_git(&cwd, &["clean", "-fd", "--", f]);
        }
        Ok("Discarded changes".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_commit(cwd: String, message: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_git(&cwd, &["commit", "-m", &message])?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).to_string())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_push(cwd: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_git(&cwd, &["push"])?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).to_string())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).to_string();
            if err.trim().is_empty() {
                Ok(String::from_utf8_lossy(&output.stdout).to_string())
            } else {
                Err(err)
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_pull(cwd: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_git(&cwd, &["pull"])?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).to_string())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_log(cwd: String, limit: Option<usize>) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let limit_flag = format!("-n{}", limit.unwrap_or(10));
        let output = run_git(
            &cwd,
            &["log", &limit_flag, "--pretty=format:%h - %s (%cr) <%an>"],
        )?;

        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            Ok(stdout.lines().map(|s| s.to_string()).collect())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_checkout_branch(
    cwd: String,
    branch: String,
    create: bool,
) -> Result<String, String> {
    let trimmed = branch.trim().to_string();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err("Invalid branch name".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let mut args = vec!["checkout"];
        if create {
            args.push("-b");
        }
        args.push(&trimmed);

        let output = run_git(&cwd, &args)?;
        if output.status.success()
            || String::from_utf8_lossy(&output.stderr).contains("Switched to")
        {
            Ok(format!("Switched to branch {}", trimmed))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_list_branches(cwd: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_git(&cwd, &["branch", "--format=%(refname:short)"])?;

        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let branches: Vec<String> = stdout
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            Ok(branches)
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitDiffData {
    pub file_path: String,
    pub relative_path: String,
    pub original_content: String,
    pub modified_content: String,
    pub staged: bool,
}

#[tauri::command]
pub async fn git_get_file_diff(
    cwd: String,
    file: String,
    staged: bool,
) -> Result<GitDiffData, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = std::path::Path::new(&cwd);
        let target_path = std::path::Path::new(&file);

        let rel_path_buf = if target_path.is_absolute() {
            target_path
                .strip_prefix(root)
                .unwrap_or(target_path)
                .to_path_buf()
        } else {
            target_path.to_path_buf()
        };
        let rel_git_path = rel_path_buf.to_string_lossy().replace('\\', "/");
        let full_path = if target_path.is_absolute() {
            target_path.to_path_buf()
        } else {
            root.join(target_path)
        };

        // 1. Get original content from git HEAD
        let head_arg = format!("HEAD:{}", rel_git_path);
        let original_content = match run_git(&cwd, &["show", &head_arg]) {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            _ => String::new(),
        };

        // 2. Get modified content (from index if staged, or working disk)
        let modified_content = if staged {
            let index_arg = format!(":{}", rel_git_path);
            match run_git(&cwd, &["show", &index_arg]) {
                Ok(out) if out.status.success() => {
                    String::from_utf8_lossy(&out.stdout).into_owned()
                }
                _ => std::fs::read_to_string(&full_path).unwrap_or_default(),
            }
        } else {
            std::fs::read_to_string(&full_path).unwrap_or_default()
        };

        Ok(GitDiffData {
            file_path: full_path.to_string_lossy().into_owned(),
            relative_path: rel_git_path,
            original_content,
            modified_content,
            staged,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
