use ignore::WalkBuilder;
use rayon::prelude::*;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResult {
    pub file_path: String,
    pub file_name: String,
    pub line_number: usize,
    pub line_text: String,
}

fn build_workspace_walker(root: &Path) -> WalkBuilder {
    let mut walker = WalkBuilder::new(root);
    walker
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .parents(true);
    walker
}

#[tauri::command]
pub async fn search_files(
    cwd: String,
    query: String,
    case_sensitive: bool,
) -> Result<Vec<SearchResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let root = Path::new(&cwd);
        if !root.exists() || !root.is_dir() {
            return Ok(Vec::new());
        }

        let re = RegexBuilder::new(&regex::escape(trimmed))
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|e| e.to_string())?;

        let entries: Vec<_> = build_workspace_walker(root)
            .build()
            .filter_map(|res| res.ok())
            .filter(|entry| entry.file_type().is_some_and(|ft| ft.is_file()))
            .map(|entry| entry.into_path())
            .collect();

        let results = Mutex::new(Vec::new());
        let match_count = AtomicUsize::new(0);
        let max_results = 200;

        entries.par_iter().for_each(|path| {
            if match_count.load(Ordering::Relaxed) >= max_results {
                return;
            }

            // Avoid searching massive binary files (> 5MB)
            if let Ok(metadata) = fs::metadata(path) {
                if metadata.len() > 5 * 1024 * 1024 {
                    return;
                }
            }

            if let Ok(content) = fs::read_to_string(path) {
                let mut file_matches = Vec::new();
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let file_path_str = path.to_string_lossy().into_owned();

                for (idx, line) in content.lines().enumerate() {
                    if re.is_match(line) {
                        file_matches.push(SearchResult {
                            file_path: file_path_str.clone(),
                            file_name: file_name.clone(),
                            line_number: idx + 1,
                            line_text: line.trim().to_string(),
                        });

                        if file_matches.len() >= 20 {
                            break;
                        }
                    }
                }

                if !file_matches.is_empty() {
                    let mut lock = results
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if lock.len() < max_results {
                        let remaining = max_results - lock.len();
                        let added = file_matches.len().min(remaining);
                        lock.extend(file_matches.into_iter().take(remaining));
                        match_count.fetch_add(added, Ordering::Relaxed);
                    }
                }
            }
        });

        let final_results = results
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(final_results)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkspaceFileEntry {
    pub name: String,
    pub path: String,
    pub relative_path: String,
}

#[tauri::command]
pub async fn find_workspace_files(
    cwd: String,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<WorkspaceFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = Path::new(&cwd);
        if !root.exists() || !root.is_dir() {
            return Ok(Vec::new());
        }

        let max_results = limit.unwrap_or(300);
        let filter_query = query.as_deref().unwrap_or("").trim().to_lowercase();

        let mut results = Vec::new();
        for entry in build_workspace_walker(root)
            .build()
            .filter_map(|res| res.ok())
        {
            if entry.file_type().is_some_and(|ft| ft.is_file()) {
                let path = entry.into_path();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let full_path = path.to_string_lossy().into_owned();
                let rel_path = path
                    .strip_prefix(root)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| name.clone());

                if filter_query.is_empty()
                    || name.to_lowercase().contains(&filter_query)
                    || rel_path.to_lowercase().contains(&filter_query)
                {
                    results.push(WorkspaceFileEntry {
                        name,
                        path: full_path,
                        relative_path: rel_path,
                    });
                    if results.len() >= max_results {
                        break;
                    }
                }
            }
        }

        Ok(results)
    })
    .await
    .map_err(|e| e.to_string())?
}
