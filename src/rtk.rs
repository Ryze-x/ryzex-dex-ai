use serde_json::Value;

/// Rough token count heuristic (~3.7 chars per token across mixed EN/TH/code text).
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count();
    if chars == 0 {
        return 0;
    }
    ((chars as u64) + 3) / 4
}

/// Compress verbose tool outputs (e.g. long directory listings, diffs, repeated blank lines,
/// huge JSON arrays) without stripping essential structure or code signatures.
pub fn compress_tool_text(raw: &str, max_chars: usize) -> (String, u64) {
    let orig_tokens = estimate_tokens(raw);
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    let mut prev_norm: Option<String> = None;
    let mut dup_count = 0usize;

    for raw_line in raw.lines() {
        let trimmed_end = raw_line.trim_end();
        if trimmed_end.is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;

        let norm = trimmed_end.trim().to_string();
        if prev_norm.as_deref() == Some(norm.as_str()) {
            dup_count += 1;
            continue;
        }
        if dup_count > 0 {
            lines.push(format!("... [repeated {dup_count} identical line(s)]"));
            dup_count = 0;
        }
        prev_norm = Some(norm);
        lines.push(trimmed_end.to_string());
    }
    if dup_count > 0 {
        lines.push(format!("... [repeated {dup_count} identical line(s)]"));
    }

    let mut compact = lines.join("\n");
    let char_len = compact.chars().count();
    if char_len > max_chars && max_chars > 400 {
        let head_n = (max_chars * 68) / 100;
        let tail_n = (max_chars * 24) / 100;
        let head: String = compact.chars().take(head_n).collect();
        let tail: String = compact
            .chars()
            .skip(char_len.saturating_sub(tail_n))
            .collect();
        let skipped = char_len.saturating_sub(head_n + tail_n);
        compact = format!("{head}\n... [rtk compressed {skipped} chars] ...\n{tail}");
    }

    let new_tokens = estimate_tokens(&compact);
    let saved = orig_tokens.saturating_sub(new_tokens);
    (compact, saved)
}

/// Apply RTK compression across OpenAI-format `messages` for tool results and older verbose user/assistant blocks.
/// Preserves recent turn fidelity and never alters short (< 900 char) messages.
pub fn compress_openai_messages(messages: &mut [Value], enabled: bool) -> u64 {
    if !enabled || messages.is_empty() {
        return 0;
    }
    let total = messages.len();
    let recent_window_start = total.saturating_sub(3);
    let mut saved_total = 0u64;

    for (idx, msg) in messages.iter_mut().enumerate() {
        let role = msg["role"].as_str().unwrap_or("");
        let is_tool = role == "tool";
        let is_old = idx < recent_window_start;
        if !is_tool && !is_old {
            continue;
        }
        let max_chars = if is_tool {
            if is_old { 2400 } else { 7500 }
        } else if role == "assistant" {
            3200
        } else {
            6000
        };

        if let Some(s) = msg.get("content").and_then(|v| v.as_str()).map(str::to_string) {
            if s.chars().count() > 900 {
                let (compressed, saved) = compress_tool_text(&s, max_chars);
                if saved > 0 {
                    msg["content"] = Value::String(compressed);
                    saved_total = saved_total.saturating_add(saved);
                }
            }
        } else if let Some(arr) = msg.get_mut("content").and_then(|v| v.as_array_mut()) {
            for part in arr {
                let ptype = part["type"].as_str().unwrap_or("");
                if ptype == "tool_result" || (ptype == "text" && is_old) {
                    if let Some(txt) = part.get("text").and_then(|v| v.as_str()).map(str::to_string) {
                        if txt.chars().count() > 900 {
                            let (compressed, saved) = compress_tool_text(&txt, max_chars);
                            if saved > 0 {
                                part["text"] = Value::String(compressed);
                                saved_total = saved_total.saturating_add(saved);
                            }
                        }
                    } else if let Some(txt) =
                        part.get("content").and_then(|v| v.as_str()).map(str::to_string)
                    {
                        if txt.chars().count() > 900 {
                            let (compressed, saved) = compress_tool_text(&txt, max_chars);
                            if saved > 0 {
                                part["content"] = Value::String(compressed);
                                saved_total = saved_total.saturating_add(saved);
                            }
                        }
                    }
                }
            }
        }
    }

    saved_total
}
