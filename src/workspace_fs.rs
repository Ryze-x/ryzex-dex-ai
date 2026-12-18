use crate::models::{FileApprovalDecision, FileApprovalPayload};
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const MAX_WRITE_BYTES: usize = 2 * 1024 * 1024;
const APPROVAL_TIMEOUT_SECS: u64 = 300;

/// Resolve `req_path` safely inside `base_dir`, blocking `..` traversal,
/// drive/root escapes, and symlink escapes outside `base_dir`.
pub fn resolve_inside_workspace(base_dir: &Path, req_path: &str) -> Result<PathBuf> {
    let trimmed = req_path.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("path must not be empty"));
    }
    if !base_dir.is_dir() {
        return Err(anyhow!(
            "workspace directory does not exist: {}",
            base_dir.display()
        ));
    }
    let canon_base = std::fs::canonicalize(base_dir)
        .with_context(|| format!("failed to canonicalize workspace {}", base_dir.display()))?;

    let raw_path = Path::new(trimmed);
    let rel_candidate = if raw_path.is_absolute() {
        if let Ok(canon_raw) = std::fs::canonicalize(raw_path) {
            if let Ok(stripped) = canon_raw.strip_prefix(&canon_base) {
                stripped.to_path_buf()
            } else {
                return Err(anyhow!("path escapes linked workspace directory"));
            }
        } else if let Ok(stripped) = raw_path.strip_prefix(base_dir) {
            stripped.to_path_buf()
        } else if let Ok(stripped) = raw_path.strip_prefix(&canon_base) {
            stripped.to_path_buf()
        } else {
            return Err(anyhow!("absolute path is outside linked workspace directory"));
        }
    } else {
        raw_path.to_path_buf()
    };

    let mut clean_rel = PathBuf::new();
    for comp in rel_candidate.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => clean_rel.push(seg),
            Component::ParentDir => {
                return Err(anyhow!("path traversal ('..') is not allowed"));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(anyhow!("root/prefix escape is not allowed"));
            }
        }
    }

    if clean_rel.as_os_str().is_empty() {
        return Ok(canon_base);
    }

    let joined = canon_base.join(&clean_rel);

    // Check deepest existing ancestor against symlink escapes
    if let Some(existing_ancestor) = joined.ancestors().find(|a| a.exists()) {
        let canon_ancestor = std::fs::canonicalize(existing_ancestor)
            .with_context(|| format!("failed to resolve {}", existing_ancestor.display()))?;
        if !canon_ancestor.starts_with(&canon_base) {
            return Err(anyhow!("symlink escape outside linked workspace directory"));
        }
    }

    Ok(joined)
}

/// Sanitize a filename or relative path when no workspace is bound yet.
pub fn sanitize_relative_path(req_path: &str) -> Result<PathBuf> {
    let trimmed = req_path.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return Err(anyhow!("path must not be empty"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(&trimmed).components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => out.push(seg),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(anyhow!("invalid relative path: {trimmed}"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(anyhow!("invalid relative path: {trimmed}"));
    }
    Ok(out)
}

pub fn atomic_write_file(target: &Path, content: &[u8], create_dirs: bool) -> Result<()> {
    if content.len() > MAX_WRITE_BYTES {
        return Err(anyhow!(
            "file exceeds maximum allowed size ({} bytes > {} bytes)",
            content.len(),
            MAX_WRITE_BYTES
        ));
    }
    if let Some(parent) = target.parent() {
        if !parent.exists() {
            if create_dirs {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create directory {}", parent.display()))?;
            } else {
                return Err(anyhow!(
                    "parent directory does not exist: {}",
                    parent.display()
                ));
            }
        }
    }

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_name = format!(".{file_name}.ryzex.tmp.{}", uuid::Uuid::new_v4().simple());
    let tmp_path = target.with_file_name(tmp_name);
    std::fs::write(&tmp_path, content)
        .with_context(|| format!("failed to write temp file {}", tmp_path.display()))?;

    #[cfg(windows)]
    {
        if target.exists() {
            let _ = std::fs::remove_file(target);
        }
    }
    if let Err(e) = std::fs::rename(&tmp_path, target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(anyhow!(
            "failed to commit file {}: {}",
            target.display(),
            e
        ));
    }
    Ok(())
}

/// Snapshot existing file bytes before overwriting so the user can Undo in 1 click.
pub fn snapshot_file_backup(data_dir: &Path, target: &Path) -> Option<String> {
    if !target.is_file() {
        return None;
    }
    let old_bytes = std::fs::read(target).ok()?;
    if old_bytes.len() > MAX_WRITE_BYTES {
        return None;
    }
    let backup_dir = data_dir.join("file_backups");
    std::fs::create_dir_all(&backup_dir).ok()?;
    let backup_id = format!("bak_{}", uuid::Uuid::new_v4().simple());
    use base64::Engine as _;
    let record = json!({
        "id": backup_id,
        "target_path": target.to_string_lossy(),
        "content_b64": base64::engine::general_purpose::STANDARD.encode(&old_bytes),
        "bytes": old_bytes.len(),
        "created_at": Utc::now().to_rfc3339(),
    });
    let meta_path = backup_dir.join(format!("{backup_id}.json"));
    std::fs::write(&meta_path, serde_json::to_vec(&record).ok()?).ok()?;

    // Prune older backups beyond latest 30
    if let Ok(rd) = std::fs::read_dir(&backup_dir) {
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
            .filter_map(Result::ok)
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let t = m.modified().ok()?;
                Some((t, e.path()))
            })
            .collect();
        if files.len() > 30 {
            files.sort_by_key(|(t, _)| *t);
            for (_, p) in files.iter().take(files.len() - 30) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    Some(backup_id)
}

/// Restore a previously backed-up file by `backup_id`.
pub fn undo_file_backup(data_dir: &Path, backup_id: &str) -> Result<Value> {
    let clean_id: String = backup_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if clean_id.is_empty() {
        return Err(anyhow!("invalid backup id"));
    }
    let meta_path = data_dir.join("file_backups").join(format!("{clean_id}.json"));
    let raw = std::fs::read_to_string(&meta_path)
        .with_context(|| format!("backup not found: {clean_id}"))?;
    let val: Value = serde_json::from_str(&raw)?;
    let target_str = val["target_path"]
        .as_str()
        .ok_or_else(|| anyhow!("corrupt backup metadata"))?;
    let b64 = val["content_b64"]
        .as_str()
        .ok_or_else(|| anyhow!("corrupt backup content"))?;
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
    let target = PathBuf::from(target_str);
    atomic_write_file(&target, &bytes, true)?;
    Ok(json!({
        "ok": true,
        "backup_id": clean_id,
        "restored_path": target_str,
        "bytes": bytes.len(),
    }))
}

pub fn build_unified_diff(old: &str, new: &str, max_lines: usize) -> String {
    let old_norm = old.replace("\r\n", "\n");
    let new_norm = new.replace("\r\n", "\n");
    let old_lines: Vec<&str> = old_norm.lines().collect();
    let new_lines: Vec<&str> = new_norm.lines().collect();

    // Find common prefix and suffix for compact diff preview
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > prefix
        && new_end > prefix
        && old_lines[old_end - 1] == new_lines[new_end - 1]
    {
        old_end -= 1;
        new_end -= 1;
    }

    let ctx_start = prefix.saturating_sub(2);
    let ctx_after_end = (old_end + 2).min(old_lines.len());

    let mut out = Vec::new();
    out.push(format!(
        "@@ -{},{} +{},{} @@",
        ctx_start + 1,
        (old_end - ctx_start).max(1),
        ctx_start + 1,
        (new_end - ctx_start).max(1)
    ));
    for line in &old_lines[ctx_start..prefix] {
        out.push(format!(" {line}"));
    }
    for line in &old_lines[prefix..old_end] {
        out.push(format!("-{line}"));
    }
    for line in &new_lines[prefix..new_end] {
        out.push(format!("+{line}"));
    }
    for line in &old_lines[old_end..ctx_after_end] {
        out.push(format!(" {line}"));
    }

    if out.len() > max_lines {
        out.truncate(max_lines);
        out.push("... (diff truncated)".to_string());
    }
    out.join("\n")
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_chars).collect();
        format!("{cut}\n... (preview truncated)")
    }
}

pub fn list_workspace_tree(
    base_dir: &Path,
    subpath: Option<&str>,
    max_depth: usize,
    max_entries: usize,
) -> Result<Value> {
    let target = match subpath.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => resolve_inside_workspace(base_dir, sub)?,
        None => std::fs::canonicalize(base_dir)?,
    };
    if !target.is_dir() {
        return Err(anyhow!("not a directory: {}", target.display()));
    }
    let canon_base = std::fs::canonicalize(base_dir)?;
    let mut entries: Vec<Value> = Vec::new();
    let mut truncated = false;

    fn walk(
        dir: &Path,
        base: &Path,
        depth: usize,
        max_depth: usize,
        max_entries: usize,
        out: &mut Vec<Value>,
        truncated: &mut bool,
    ) {
        if depth > max_depth || out.len() >= max_entries {
            if out.len() >= max_entries {
                *truncated = true;
            }
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<std::fs::DirEntry> = rd.filter_map(Result::ok).collect();
        items.sort_by_key(|e| e.file_name());
        for entry in items {
            if out.len() >= max_entries {
                *truncated = true;
                return;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" || name == "node_modules" || name == "target" {
                continue;
            }
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            out.push(json!({
                "path": rel,
                "name": name,
                "kind": if is_dir { "dir" } else { "file" },
                "size": size,
            }));
            if is_dir && depth < max_depth {
                walk(&path, base, depth + 1, max_depth, max_entries, out, truncated);
            }
        }
    }

    walk(
        &target,
        &canon_base,
        1,
        max_depth.clamp(1, 5),
        max_entries.clamp(10, 400),
        &mut entries,
        &mut truncated,
    );

    Ok(json!({
        "ok": true,
        "workspace_dir": canon_base.to_string_lossy(),
        "count": entries.len(),
        "truncated": truncated,
        "entries": entries,
    }))
}

pub fn read_workspace_text(
    base_dir: &Path,
    req_path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> Result<Value> {
    let target = resolve_inside_workspace(base_dir, req_path)?;
    if !target.is_file() {
        return Err(anyhow!("file not found: {}", req_path));
    }
    let bytes = std::fs::read(&target)?;
    if bytes.len() > MAX_WRITE_BYTES {
        return Err(anyhow!("file too large to read ({} bytes)", bytes.len()));
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    let all_lines: Vec<&str> = text.lines().collect();
    let total_lines = all_lines.len();
    let s = start_line.unwrap_or(1).max(1);
    let e = end_line.unwrap_or(total_lines.min(s + 399)).min(total_lines);
    let slice = if s <= e && total_lines > 0 {
        all_lines[s - 1..e].join("\n")
    } else {
        String::new()
    };
    let canon_base = std::fs::canonicalize(base_dir)?;
    let rel = target
        .strip_prefix(&canon_base)
        .unwrap_or(&target)
        .to_string_lossy()
        .replace('\\', "/");

    Ok(json!({
        "ok": true,
        "path": rel,
        "full_path": target.to_string_lossy(),
        "total_lines": total_lines,
        "start_line": s,
        "end_line": e,
        "content": truncate_preview(&slice, 24000),
    }))
}

async fn await_user_approval(
    state: &AppState,
    payload: FileApprovalPayload,
    cancel: CancellationToken,
) -> Result<FileApprovalDecision> {
    let approval_id = payload.approval_id.clone();
    let chat_id = payload.chat_id.clone();
    let rx = state.register_approval(payload.clone());

    state.emit("file_approval_requested", Some(&chat_id), json!(payload));

    let res = tokio::select! {
        _ = cancel.cancelled() => {
            state.remove_approval(&approval_id);
            state.emit("file_approval_resolved", Some(&chat_id), json!({
                "approval_id": approval_id,
                "decision": "cancelled",
            }));
            Err(anyhow!("cancelled"))
        }
        _ = tokio::time::sleep(Duration::from_secs(APPROVAL_TIMEOUT_SECS)) => {
            state.remove_approval(&approval_id);
            state.emit("file_approval_resolved", Some(&chat_id), json!({
                "approval_id": approval_id,
                "decision": "timeout",
            }));
            Err(anyhow!("approval request timed out after {APPROVAL_TIMEOUT_SECS}s"))
        }
        recv = rx => {
            match recv {
                Ok(decision) => {
                    state.emit("file_approval_resolved", Some(&chat_id), json!({
                        "approval_id": approval_id,
                        "decision": decision.decision,
                    }));
                    Ok(decision)
                }
                Err(_) => Err(anyhow!("approval channel closed")),
            }
        }
    };
    res
}

fn resolve_target_from_decision(
    state: &AppState,
    chat_id: &str,
    existing_workspace: Option<&str>,
    requested_path: &str,
    decision: &FileApprovalDecision,
) -> Result<(PathBuf, PathBuf)> {
    let chosen_dir = decision
        .override_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| existing_workspace.map(str::trim).filter(|s| !s.is_empty()))
        .ok_or_else(|| anyhow!("ยังไม่ได้เลือกโฟลเดอร์ปลายทางสำหรับบันทึกไฟล์"))?;

    let base = PathBuf::from(chosen_dir);
    if !base.is_dir() {
        return Err(anyhow!("โฟลเดอร์ปลายทางไม่ถูกต้อง: {}", base.display()));
    }

    let rel_name = decision
        .override_filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(requested_path);

    let target = resolve_inside_workspace(&base, rel_name)?;

    if decision.decision == "approve_and_trust" {
        if let Ok(Some(updated)) =
            state
                .store
                .update_chat_workspace(chat_id, Some(chosen_dir), Some("auto_workspace"))
        {
            state.emit("chat_updated", Some(chat_id), json!(updated));
        }
    } else if existing_workspace.is_none() {
        // Bind the picked folder to the chat while keeping 'ask' policy
        if let Ok(Some(updated)) =
            state
                .store
                .update_chat_workspace(chat_id, Some(chosen_dir), None)
        {
            state.emit("chat_updated", Some(chat_id), json!(updated));
        }
    }

    Ok((base, target))
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_write_file_tool(
    state: &AppState,
    chat_id: &str,
    tool_call_id: &str,
    req_path: &str,
    content: &str,
    reason: &str,
    create_dirs: bool,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let chat = match state.store.get_chat(chat_id) {
        Ok(Some((c, _))) => c,
        _ => {
            return (
                false,
                "ไม่พบแชทสำหรับเขียนไฟล์".into(),
                json!({ "ok": false, "error": "chat not found" }),
            );
        }
    };

    if content.len() > MAX_WRITE_BYTES {
        return (
            false,
            format!("ไฟล์ใหญ่เกินขีดจำกัด {} MB", MAX_WRITE_BYTES / (1024 * 1024)),
            json!({ "ok": false, "error": "file exceeds 2MB limit" }),
        );
    }

    if chat.workspace_write_policy == "deny" {
        return (
            false,
            "แชทนี้ปิดการเขียนไฟล์ไว้ (policy = deny)".into(),
            json!({ "ok": false, "denied_by_policy": true, "hint": "Show the code inside the chat response instead." }),
        );
    }

    let ws_dir = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // Auto-write path when workspace is linked and trusted
    if chat.workspace_write_policy == "auto_workspace" {
        if let Some(dir_str) = ws_dir {
            let base = Path::new(dir_str);
            match resolve_inside_workspace(base, req_path) {
                Ok(target) => {
                    let existed = target.exists();
                    let backup_id = snapshot_file_backup(&state.data_dir, &target);
                    match atomic_write_file(&target, content.as_bytes(), create_dirs) {
                        Ok(()) => {
                            let display = target.to_string_lossy().to_string();
                            state.emit(
                                "workspace_files_changed",
                                Some(chat_id),
                                json!({ "path": req_path, "full_path": display, "backup_id": backup_id }),
                            );
                            return (
                                true,
                                format!("บันทึกไฟล์อัตโนมัติแล้ว: {req_path}"),
                                json!({
                                    "ok": true,
                                    "mode": "auto_workspace",
                                    "existed": existed,
                                    "backup_id": backup_id,
                                    "path": req_path,
                                    "full_path": display,
                                    "bytes": content.len(),
                                }),
                            );
                        }
                        Err(e) => {
                            return (
                                false,
                                format!("เขียนไฟล์ไม่สำเร็จ: {e}"),
                                json!({ "ok": false, "error": e.to_string() }),
                            );
                        }
                    }
                }
                Err(e) => {
                    return (
                        false,
                        format!("พาธอยู่นอกโฟลเดอร์ที่เชื่อม: {e}"),
                        json!({ "ok": false, "error": e.to_string() }),
                    );
                }
            }
        }
    }

    // Build approval payload (with diff if existing)
    let (resolved_str, exists, diff_preview) = if let Some(dir_str) = ws_dir {
        match resolve_inside_workspace(Path::new(dir_str), req_path) {
            Ok(target) => {
                let exists = target.is_file();
                let diff = if exists {
                    std::fs::read_to_string(&target)
                        .ok()
                        .map(|old| build_unified_diff(&old, content, 120))
                } else {
                    None
                };
                (target.to_string_lossy().to_string(), exists, diff)
            }
            Err(e) => {
                return (
                    false,
                    format!("พาธไม่ถูกต้อง: {e}"),
                    json!({ "ok": false, "error": e.to_string() }),
                );
            }
        }
    } else {
        match sanitize_relative_path(req_path) {
            Ok(rel) => (rel.to_string_lossy().to_string(), false, None),
            Err(e) => {
                return (
                    false,
                    format!("ชื่อไฟล์ไม่ถูกต้อง: {e}"),
                    json!({ "ok": false, "error": e.to_string() }),
                );
            }
        }
    };

    let payload = FileApprovalPayload {
        approval_id: format!("apr_{}", uuid::Uuid::new_v4().simple()),
        chat_id: chat_id.to_string(),
        tool_call_id: tool_call_id.to_string(),
        action: if exists { "edit_file" } else { "write_file" }.into(),
        requested_path: req_path.to_string(),
        resolved_path: resolved_str,
        workspace_dir: ws_dir.map(str::to_string),
        exists,
        is_new_folder: false,
        reason: reason.to_string(),
        content_preview: truncate_preview(content, 12000),
        diff_preview,
        bytes: content.len(),
        created_at: Utc::now().to_rfc3339(),
    };

    let decision = match await_user_approval(state, payload, cancel).await {
        Ok(d) => d,
        Err(e) => {
            return (
                false,
                format!("การขออนุญาตถูกยกเลิกหรือหมดเวลา: {e}"),
                json!({ "ok": false, "error": e.to_string() }),
            );
        }
    };

    if decision.decision == "deny" {
        return (
            false,
            format!("ผู้ใช้ปฏิเสธการเขียนไฟล์ {req_path}"),
            json!({
                "ok": false,
                "denied_by_user": true,
                "note": decision.note,
                "hint": "The user declined writing to disk. Do not retry the write tool; provide the code directly in the chat reply instead."
            }),
        );
    }

    match resolve_target_from_decision(state, chat_id, ws_dir, req_path, &decision) {
        Ok((_base, target)) => {
            let backup_id = snapshot_file_backup(&state.data_dir, &target);
            match atomic_write_file(&target, content.as_bytes(), true) {
                Ok(()) => {
                    let full = target.to_string_lossy().to_string();
                    state.emit(
                        "workspace_files_changed",
                        Some(chat_id),
                        json!({ "path": req_path, "full_path": full, "backup_id": backup_id }),
                    );
                    (
                        true,
                        format!(
                            "เขียนไฟล์สำเร็จ: {}",
                            target
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(req_path)
                        ),
                        json!({
                            "ok": true,
                            "approved": true,
                            "backup_id": backup_id,
                            "path": req_path,
                            "full_path": full,
                            "bytes": content.len(),
                        }),
                    )
                }
                Err(e) => (
                    false,
                    format!("เขียนไฟล์ไม่สำเร็จ: {e}"),
                    json!({ "ok": false, "error": e.to_string() }),
                ),
            }
        }
        Err(e) => (
            false,
            format!("ระบุพาธไม่สำเร็จ: {e}"),
            json!({ "ok": false, "error": e.to_string() }),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_edit_file_tool(
    state: &AppState,
    chat_id: &str,
    tool_call_id: &str,
    req_path: &str,
    target_text: &str,
    replacement: &str,
    reason: &str,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let Some((chat, _)) = state.store.get_chat(chat_id).ok().flatten() else {
        return (
            false,
            "ไม่พบแชท".into(),
            json!({ "ok": false, "error": "chat not found" }),
        );
    };
    let Some(dir_str) = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            false,
            "ยังไม่ได้เชื่อมโฟลเดอร์สำหรับแก้ไขไฟล์เดิม".into(),
            json!({ "ok": false, "error": "no workspace directory linked", "hint": "Use write_workspace_file to propose creating a new file or ask the user to link a workspace folder." }),
        );
    };

    let target = match resolve_inside_workspace(Path::new(dir_str), req_path) {
        Ok(p) => p,
        Err(e) => {
            return (
                false,
                format!("พาธไม่ถูกต้อง: {e}"),
                json!({ "ok": false, "error": e.to_string() }),
            );
        }
    };
    if !target.is_file() {
        return (
            false,
            format!("ไม่พบไฟล์ {req_path}"),
            json!({ "ok": false, "error": format!("file not found: {req_path}") }),
        );
    }
    let old_content = match std::fs::read_to_string(&target) {
        Ok(s) => s,
        Err(e) => {
            return (
                false,
                format!("อ่านไฟล์เดิมไม่ได้: {e}"),
                json!({ "ok": false, "error": e.to_string() }),
            );
        }
    };
    if target_text.is_empty() || !old_content.contains(target_text) {
        return (
            false,
            format!("ไม่พบข้อความต้นฉบับที่จะแก้ใน {req_path}"),
            json!({ "ok": false, "error": "target snippet not found in file; read_workspace_file first to verify exact text" }),
        );
    }
    let new_content = old_content.replacen(target_text, replacement, 1);
    execute_write_file_tool(
        state,
        chat_id,
        tool_call_id,
        req_path,
        &new_content,
        reason,
        false,
        cancel,
    )
    .await
}

pub async fn execute_create_folder_tool(
    state: &AppState,
    chat_id: &str,
    tool_call_id: &str,
    req_path: &str,
    reason: &str,
    cancel: CancellationToken,
) -> (bool, String, Value) {
    let Some((chat, _)) = state.store.get_chat(chat_id).ok().flatten() else {
        return (
            false,
            "ไม่พบแชท".into(),
            json!({ "ok": false, "error": "chat not found" }),
        );
    };
    if chat.workspace_write_policy == "deny" {
        return (
            false,
            "แชทนี้ปิดการสร้างโฟลเดอร์ไว้".into(),
            json!({ "ok": false, "denied_by_policy": true }),
        );
    }
    let ws_dir = chat
        .workspace_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if chat.workspace_write_policy == "auto_workspace" {
        if let Some(dir_str) = ws_dir {
            match resolve_inside_workspace(Path::new(dir_str), req_path) {
                Ok(target) => match std::fs::create_dir_all(&target) {
                    Ok(()) => {
                        return (
                            true,
                            format!("สร้างโฟลเดอร์อัตโนมัติแล้ว: {req_path}"),
                            json!({
                                "ok": true,
                                "path": req_path,
                                "full_path": target.to_string_lossy(),
                            }),
                        );
                    }
                    Err(e) => {
                        return (
                            false,
                            format!("สร้างโฟลเดอร์ไม่สำเร็จ: {e}"),
                            json!({ "ok": false, "error": e.to_string() }),
                        );
                    }
                },
                Err(e) => {
                    return (
                        false,
                        format!("พาธไม่ถูกต้อง: {e}"),
                        json!({ "ok": false, "error": e.to_string() }),
                    );
                }
            }
        }
    }

    let resolved_str = if let Some(dir_str) = ws_dir {
        match resolve_inside_workspace(Path::new(dir_str), req_path) {
            Ok(p) => p.to_string_lossy().to_string(),
            Err(e) => {
                return (
                    false,
                    format!("พาธไม่ถูกต้อง: {e}"),
                    json!({ "ok": false, "error": e.to_string() }),
                );
            }
        }
    } else {
        match sanitize_relative_path(req_path) {
            Ok(rel) => rel.to_string_lossy().to_string(),
            Err(e) => {
                return (
                    false,
                    format!("ชื่อโฟลเดอร์ไม่ถูกต้อง: {e}"),
                    json!({ "ok": false, "error": e.to_string() }),
                );
            }
        }
    };

    let payload = FileApprovalPayload {
        approval_id: format!("apr_{}", uuid::Uuid::new_v4().simple()),
        chat_id: chat_id.to_string(),
        tool_call_id: tool_call_id.to_string(),
        action: "create_folder".into(),
        requested_path: req_path.to_string(),
        resolved_path: resolved_str,
        workspace_dir: ws_dir.map(str::to_string),
        exists: false,
        is_new_folder: true,
        reason: reason.to_string(),
        content_preview: String::new(),
        diff_preview: None,
        bytes: 0,
        created_at: Utc::now().to_rfc3339(),
    };

    let decision = match await_user_approval(state, payload, cancel).await {
        Ok(d) => d,
        Err(e) => {
            return (
                false,
                format!("การขออนุญาตสร้างโฟลเดอร์ถูกยกเลิก: {e}"),
                json!({ "ok": false, "error": e.to_string() }),
            );
        }
    };

    if decision.decision == "deny" {
        return (
            false,
            format!("ผู้ใช้ปฏิเสธการสร้างโฟลเดอร์ {req_path}"),
            json!({ "ok": false, "denied_by_user": true }),
        );
    }

    match resolve_target_from_decision(state, chat_id, ws_dir, req_path, &decision) {
        Ok((_base, target)) => match std::fs::create_dir_all(&target) {
            Ok(()) => (
                true,
                format!("สร้างโฟลเดอร์สำเร็จ: {req_path}"),
                json!({
                    "ok": true,
                    "approved": true,
                    "path": req_path,
                    "full_path": target.to_string_lossy(),
                }),
            ),
            Err(e) => (
                false,
                format!("สร้างโฟลเดอร์ไม่สำเร็จ: {e}"),
                json!({ "ok": false, "error": e.to_string() }),
            ),
        },
        Err(e) => (
            false,
            format!("ระบุโฟลเดอร์ไม่สำเร็จ: {e}"),
            json!({ "ok": false, "error": e.to_string() }),
        ),
    }
}
