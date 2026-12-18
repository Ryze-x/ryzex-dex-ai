use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboundFormat {
    OpenAiChat,
    AnthropicMessages,
    OpenAiResponses,
}

impl InboundFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            InboundFormat::OpenAiChat => "openai_chat",
            InboundFormat::AnthropicMessages => "anthropic_messages",
            InboundFormat::OpenAiResponses => "openai_responses",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CanonicalGatewayRequest {
    pub inbound_format: InboundFormat,
    pub model: String,
    pub messages: Vec<Value>, // Normalized OpenAI Chat messages array
    pub tools: Option<Vec<Value>>, // Normalized OpenAI tools array
    pub stream: bool,
    pub max_tokens: Option<u64>,
    pub temperature: Option<f64>,
}

/// Parse an Anthropic `/v1/messages` body into Canonical OpenAI Chat messages + tools.
pub fn from_anthropic_messages(body: &Value) -> CanonicalGatewayRequest {
    let model = body["model"].as_str().unwrap_or("").trim().to_string();
    let stream = body["stream"].as_bool().unwrap_or(false);
    let max_tokens = body["max_tokens"].as_u64();
    let temperature = body["temperature"].as_f64();

    let mut out_msgs: Vec<Value> = Vec::new();

    // System prompt (can be string or array of text blocks)
    if let Some(sys) = body.get("system") {
        let sys_txt = if let Some(s) = sys.as_str() {
            s.to_string()
        } else if let Some(arr) = sys.as_array() {
            arr.iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            String::new()
        };
        if !sys_txt.trim().is_empty() {
            out_msgs.push(json!({ "role": "system", "content": sys_txt }));
        }
    }

    if let Some(msgs) = body["messages"].as_array() {
        for m in msgs {
            let role = m["role"].as_str().unwrap_or("user");
            if let Some(s) = m["content"].as_str() {
                out_msgs.push(json!({ "role": role, "content": s }));
                continue;
            }
            let Some(blocks) = m["content"].as_array() else {
                continue;
            };

            if role == "assistant" {
                let mut text_parts = Vec::new();
                let mut tool_calls = Vec::new();
                for b in blocks {
                    match b["type"].as_str().unwrap_or("") {
                        "text" => {
                            if let Some(t) = b["text"].as_str() {
                                text_parts.push(t.to_string());
                            }
                        }
                        "tool_use" => {
                            let id = b["id"].as_str().unwrap_or("").to_string();
                            let name = b["name"].as_str().unwrap_or("").to_string();
                            let args_str = serde_json::to_string(
                                b.get("input").unwrap_or(&json!({})),
                            )
                            .unwrap_or_else(|_| "{}".into());
                            tool_calls.push(json!({
                                "id": id,
                                "type": "function",
                                "function": { "name": name, "arguments": args_str }
                            }));
                        }
                        _ => {}
                    }
                }
                let mut obj = json!({
                    "role": "assistant",
                    "content": if text_parts.is_empty() { Value::Null } else { Value::String(text_parts.join("")) },
                });
                if !tool_calls.is_empty() {
                    obj["tool_calls"] = Value::Array(tool_calls);
                }
                out_msgs.push(obj);
            } else {
                let mut user_parts: Vec<Value> = Vec::new();
                for b in blocks {
                    match b["type"].as_str().unwrap_or("") {
                        "text" => {
                            if let Some(t) = b["text"].as_str() {
                                user_parts.push(json!({ "type": "text", "text": t }));
                            }
                        }
                        "image" => {
                            let media = b["source"]["media_type"].as_str().unwrap_or("image/png");
                            if let Some(data) = b["source"]["data"].as_str() {
                                user_parts.push(json!({
                                    "type": "image_url",
                                    "image_url": { "url": format!("data:{media};base64,{data}") }
                                }));
                            }
                        }
                        "tool_result" => {
                            let tool_use_id = b["tool_use_id"].as_str().unwrap_or("");
                            let txt = if let Some(s) = b["content"].as_str() {
                                s.to_string()
                            } else if let Some(arr) = b["content"].as_array() {
                                arr.iter()
                                    .filter_map(|x| x["text"].as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                b.get("content").map(|v| v.to_string()).unwrap_or_default()
                            };
                            out_msgs.push(json!({
                                "role": "tool",
                                "tool_call_id": tool_use_id,
                                "content": txt,
                            }));
                        }
                        _ => {}
                    }
                }
                if !user_parts.is_empty() {
                    if user_parts.len() == 1 && user_parts[0]["type"] == "text" {
                        out_msgs.push(json!({
                            "role": role,
                            "content": user_parts[0]["text"].clone(),
                        }));
                    } else {
                        out_msgs.push(json!({
                            "role": role,
                            "content": user_parts,
                        }));
                    }
                }
            }
        }
    }

    let tools = body["tools"].as_array().map(|arr| {
        arr.iter()
            .filter_map(|t| {
                let name = t["name"].as_str()?;
                Some(json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": t["description"].as_str().unwrap_or(""),
                        "parameters": t.get("input_schema").cloned().unwrap_or_else(|| json!({"type":"object","properties":{}}))
                    }
                }))
            })
            .collect::<Vec<_>>()
    });

    CanonicalGatewayRequest {
        inbound_format: InboundFormat::AnthropicMessages,
        model,
        messages: out_msgs,
        tools: tools.filter(|t| !t.is_empty()),
        stream,
        max_tokens,
        temperature,
    }
}

/// Parse an OpenAI `/v1/responses` body into Canonical OpenAI Chat messages + tools.
pub fn from_openai_responses(body: &Value) -> CanonicalGatewayRequest {
    let model = body["model"].as_str().unwrap_or("").trim().to_string();
    let stream = body["stream"].as_bool().unwrap_or(false);
    let max_tokens = body["max_output_tokens"].as_u64().or_else(|| body["max_tokens"].as_u64());
    let temperature = body["temperature"].as_f64();

    let mut out_msgs: Vec<Value> = Vec::new();
    if let Some(inst) = body["instructions"].as_str().filter(|s| !s.trim().is_empty()) {
        out_msgs.push(json!({ "role": "system", "content": inst }));
    }

    if let Some(s) = body["input"].as_str() {
        out_msgs.push(json!({ "role": "user", "content": s }));
    } else if let Some(arr) = body["input"].as_array() {
        for item in arr {
            let item_type = item["type"].as_str().unwrap_or("message");
            if item_type == "function_call_output" {
                out_msgs.push(json!({
                    "role": "tool",
                    "tool_call_id": item["call_id"].as_str().unwrap_or(""),
                    "content": item["output"].as_str().unwrap_or(""),
                }));
                continue;
            }
            if item_type == "function_call" {
                out_msgs.push(json!({
                    "role": "assistant",
                    "content": Value::Null,
                    "tool_calls": [{
                        "id": item["call_id"].as_str().unwrap_or(""),
                        "type": "function",
                        "function": {
                            "name": item["name"].as_str().unwrap_or(""),
                            "arguments": item["arguments"].as_str().unwrap_or("{}"),
                        }
                    }]
                }));
                continue;
            }
            let role = item["role"].as_str().unwrap_or("user");
            if let Some(s) = item["content"].as_str() {
                out_msgs.push(json!({ "role": role, "content": s }));
            } else if let Some(parts) = item["content"].as_array() {
                let text = parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("");
                out_msgs.push(json!({ "role": role, "content": text }));
            }
        }
    }

    let tools = body["tools"].as_array().map(|arr| {
        arr.iter()
            .filter_map(|t| {
                if t.get("function").is_some() {
                    return Some(t.clone());
                }
                let name = t["name"].as_str()?;
                Some(json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": t["description"].as_str().unwrap_or(""),
                        "parameters": t.get("parameters").cloned().unwrap_or_else(|| json!({"type":"object","properties":{}}))
                    }
                }))
            })
            .collect::<Vec<_>>()
    });

    CanonicalGatewayRequest {
        inbound_format: InboundFormat::OpenAiResponses,
        model,
        messages: out_msgs,
        tools: tools.filter(|t| !t.is_empty()),
        stream,
        max_tokens,
        temperature,
    }
}

pub fn from_openai_chat(body: &Value) -> CanonicalGatewayRequest {
    CanonicalGatewayRequest {
        inbound_format: InboundFormat::OpenAiChat,
        model: body["model"].as_str().unwrap_or("").trim().to_string(),
        messages: body["messages"].as_array().cloned().unwrap_or_default(),
        tools: body["tools"]
            .as_array()
            .cloned()
            .filter(|t| !t.is_empty()),
        stream: body["stream"].as_bool().unwrap_or(false),
        max_tokens: body["max_tokens"]
            .as_u64()
            .or_else(|| body["max_completion_tokens"].as_u64()),
        temperature: body["temperature"].as_f64(),
    }
}

/// Convert Canonical OpenAI Chat messages -> Anthropic `/v1/messages` payload (`system`, `messages`, `tools`).
pub fn to_anthropic_payload(req: &CanonicalGatewayRequest, target_model: &str) -> Value {
    let mut sys_parts: Vec<String> = Vec::new();
    let mut anth_msgs: Vec<Value> = Vec::new();

    for m in &req.messages {
        let role = m["role"].as_str().unwrap_or("user");
        if role == "system" {
            if let Some(s) = m["content"].as_str() {
                sys_parts.push(s.to_string());
            }
            continue;
        }
        if role == "tool" {
            let tid = m["tool_call_id"].as_str().unwrap_or("");
            let content = m["content"].as_str().unwrap_or("");
            anth_msgs.push(json!({
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": tid,
                    "content": content,
                }]
            }));
            continue;
        }
        if role == "assistant" {
            let mut blocks = Vec::new();
            if let Some(s) = m["content"].as_str().filter(|s| !s.is_empty()) {
                blocks.push(json!({ "type": "text", "text": s }));
            }
            if let Some(tcs) = m["tool_calls"].as_array() {
                for tc in tcs {
                    let id = tc["id"].as_str().unwrap_or("");
                    let name = tc["function"]["name"].as_str().unwrap_or("");
                    let input: Value = tc["function"]["arguments"]
                        .as_str()
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_else(|| json!({}));
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": id,
                        "name": name,
                        "input": input,
                    }));
                }
            }
            if !blocks.is_empty() {
                anth_msgs.push(json!({ "role": "assistant", "content": blocks }));
            }
            continue;
        }
        // user
        if let Some(s) = m["content"].as_str() {
            anth_msgs.push(json!({ "role": "user", "content": s }));
        } else if let Some(arr) = m["content"].as_array() {
            let mut blocks = Vec::new();
            for p in arr {
                match p["type"].as_str().unwrap_or("") {
                    "text" => {
                        if let Some(t) = p["text"].as_str() {
                            blocks.push(json!({ "type": "text", "text": t }));
                        }
                    }
                    "image_url" => {
                        if let Some(du) = p["image_url"]["url"].as_str() {
                            if let Some((meta, b64)) = du.split_once(',') {
                                let mt = meta
                                    .strip_prefix("data:")
                                    .and_then(|x| x.strip_suffix(";base64"))
                                    .unwrap_or("image/png");
                                blocks.push(json!({
                                    "type": "image",
                                    "source": { "type": "base64", "media_type": mt, "data": b64 }
                                }));
                            }
                        }
                    }
                    _ => {}
                }
            }
            if !blocks.is_empty() {
                anth_msgs.push(json!({ "role": "user", "content": blocks }));
            }
        }
    }

    let mut payload = json!({
        "model": target_model,
        "max_tokens": req.max_tokens.unwrap_or(4096),
        "messages": anth_msgs,
        "stream": req.stream,
    });
    if !sys_parts.is_empty() {
        payload["system"] = Value::String(sys_parts.join("\n\n"));
    }
    if let Some(temp) = req.temperature {
        payload["temperature"] = json!(temp);
    }
    if let Some(ref tools) = req.tools {
        let anth_tools: Vec<Value> = tools
            .iter()
            .filter_map(|t| {
                let f = t.get("function")?;
                Some(json!({
                    "name": f["name"],
                    "description": f["description"].as_str().unwrap_or(""),
                    "input_schema": f.get("parameters").cloned().unwrap_or_else(|| json!({"type":"object","properties":{}})),
                }))
            })
            .collect();
        if !anth_tools.is_empty() {
            payload["tools"] = Value::Array(anth_tools);
        }
    }
    payload
}

/// Convert Canonical OpenAI Chat response JSON -> target InboundFormat JSON.
pub fn translate_openai_response_to(
    format: InboundFormat,
    openai_body: &Value,
    requested_model: &str,
) -> Value {
    match format {
        InboundFormat::OpenAiChat => openai_body.clone(),
        InboundFormat::AnthropicMessages => {
            let msg = &openai_body["choices"][0]["message"];
            let mut content_blocks: Vec<Value> = Vec::new();
            if let Some(txt) = msg["content"].as_str().filter(|s| !s.is_empty()) {
                content_blocks.push(json!({ "type": "text", "text": txt }));
            }
            let mut stop_reason = "end_turn";
            if let Some(tcs) = msg["tool_calls"].as_array() {
                if !tcs.is_empty() {
                    stop_reason = "tool_use";
                }
                for tc in tcs {
                    let input: Value = tc["function"]["arguments"]
                        .as_str()
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_else(|| json!({}));
                    content_blocks.push(json!({
                        "type": "tool_use",
                        "id": tc["id"].as_str().unwrap_or(""),
                        "name": tc["function"]["name"].as_str().unwrap_or(""),
                        "input": input,
                    }));
                }
            }
            if content_blocks.is_empty() {
                content_blocks.push(json!({ "type": "text", "text": "" }));
            }
            json!({
                "id": openai_body["id"].as_str().unwrap_or("msg_ryzex"),
                "type": "message",
                "role": "assistant",
                "model": requested_model,
                "content": content_blocks,
                "stop_reason": stop_reason,
                "stop_sequence": Value::Null,
                "usage": {
                    "input_tokens": openai_body["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                    "output_tokens": openai_body["usage"]["completion_tokens"].as_u64().unwrap_or(0),
                }
            })
        }
        InboundFormat::OpenAiResponses => {
            let msg = &openai_body["choices"][0]["message"];
            let mut output: Vec<Value> = Vec::new();
            if let Some(txt) = msg["content"].as_str() {
                if !txt.is_empty() {
                    output.push(json!({
                        "id": format!("msg_{}", uuid::Uuid::new_v4().simple()),
                        "type": "message",
                        "status": "completed",
                        "role": "assistant",
                        "content": [{ "type": "output_text", "text": txt, "annotations": [] }],
                    }));
                }
            }
            if let Some(tcs) = msg["tool_calls"].as_array() {
                for tc in tcs {
                    output.push(json!({
                        "id": format!("fc_{}", uuid::Uuid::new_v4().simple()),
                        "type": "function_call",
                        "call_id": tc["id"].as_str().unwrap_or(""),
                        "name": tc["function"]["name"].as_str().unwrap_or(""),
                        "arguments": tc["function"]["arguments"].as_str().unwrap_or("{}"),
                    }));
                }
            }
            json!({
                "id": openai_body["id"].as_str().unwrap_or("resp_ryzex"),
                "object": "response",
                "status": "completed",
                "model": requested_model,
                "output": output,
                "usage": {
                    "input_tokens": openai_body["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                    "output_tokens": openai_body["usage"]["completion_tokens"].as_u64().unwrap_or(0),
                    "total_tokens": openai_body["usage"]["total_tokens"].as_u64().unwrap_or(0),
                }
            })
        }
    }
}

/// Convert Anthropic `/v1/messages` non-stream JSON response into Canonical OpenAI Chat JSON.
pub fn anthropic_response_to_openai(anth_body: &Value, model: &str) -> Value {
    let mut text_parts = Vec::new();
    let mut tool_calls = Vec::new();
    if let Some(blocks) = anth_body["content"].as_array() {
        for b in blocks {
            match b["type"].as_str().unwrap_or("") {
                "text" => {
                    if let Some(t) = b["text"].as_str() {
                        text_parts.push(t.to_string());
                    }
                }
                "tool_use" => {
                    let args_str = serde_json::to_string(b.get("input").unwrap_or(&json!({})))
                        .unwrap_or_else(|_| "{}".into());
                    tool_calls.push(json!({
                        "id": b["id"].as_str().unwrap_or(""),
                        "type": "function",
                        "function": {
                            "name": b["name"].as_str().unwrap_or(""),
                            "arguments": args_str,
                        }
                    }));
                }
                _ => {}
            }
        }
    }
    let in_tok = anth_body["usage"]["input_tokens"].as_u64().unwrap_or(0);
    let out_tok = anth_body["usage"]["output_tokens"].as_u64().unwrap_or(0);
    let mut message = json!({
        "role": "assistant",
        "content": text_parts.join(""),
    });
    if !tool_calls.is_empty() {
        message["tool_calls"] = Value::Array(tool_calls);
    }
    json!({
        "id": anth_body["id"].as_str().unwrap_or("chatcmpl-ryzex"),
        "object": "chat.completion",
        "created": chrono::Utc::now().timestamp(),
        "model": model,
        "choices": [{
            "index": 0,
            "message": message,
            "finish_reason": if message.get("tool_calls").is_some() { "tool_calls" } else { "stop" },
        }],
        "usage": {
            "prompt_tokens": in_tok,
            "completion_tokens": out_tok,
            "total_tokens": in_tok + out_tok,
        }
    })
}

/// Format an OpenAI SSE line for a downstream `InboundFormat` client.
pub fn format_stream_delta_sse(
    format: InboundFormat,
    resp_id: &str,
    model: &str,
    delta_text: &str,
) -> String {
    match format {
        InboundFormat::OpenAiChat => {
            let chunk = json!({
                "id": resp_id,
                "object": "chat.completion.chunk",
                "created": chrono::Utc::now().timestamp(),
                "model": model,
                "choices": [{
                    "index": 0,
                    "delta": { "content": delta_text },
                    "finish_reason": Value::Null,
                }]
            });
            format!("data: {}\n\n", chunk)
        }
        InboundFormat::AnthropicMessages => {
            let chunk = json!({
                "type": "content_block_delta",
                "index": 0,
                "delta": { "type": "text_delta", "text": delta_text }
            });
            format!("event: content_block_delta\ndata: {}\n\n", chunk)
        }
        InboundFormat::OpenAiResponses => {
            let chunk = json!({
                "type": "response.output_text.delta",
                "delta": delta_text,
            });
            format!("event: response.output_text.delta\ndata: {}\n\n", chunk)
        }
    }
}

pub fn format_stream_start_sse(format: InboundFormat, resp_id: &str, model: &str) -> String {
    match format {
        InboundFormat::OpenAiChat => String::new(),
        InboundFormat::AnthropicMessages => {
            let s1 = json!({
                "type": "message_start",
                "message": {
                    "id": resp_id,
                    "type": "message",
                    "role": "assistant",
                    "model": model,
                    "content": [],
                    "stop_reason": Value::Null,
                    "usage": { "input_tokens": 0, "output_tokens": 0 }
                }
            });
            let s2 = json!({
                "type": "content_block_start",
                "index": 0,
                "content_block": { "type": "text", "text": "" }
            });
            format!("event: message_start\ndata: {s1}\n\nevent: content_block_start\ndata: {s2}\n\n")
        }
        InboundFormat::OpenAiResponses => {
            let s1 = json!({
                "type": "response.created",
                "response": { "id": resp_id, "object": "response", "status": "in_progress", "model": model }
            });
            format!("event: response.created\ndata: {s1}\n\n")
        }
    }
}

pub fn format_stream_end_sse(
    format: InboundFormat,
    resp_id: &str,
    model: &str,
    full_text: &str,
    in_tok: u64,
    out_tok: u64,
) -> String {
    match format {
        InboundFormat::OpenAiChat => {
            let chunk = json!({
                "id": resp_id,
                "object": "chat.completion.chunk",
                "created": chrono::Utc::now().timestamp(),
                "model": model,
                "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }],
                "usage": {
                    "prompt_tokens": in_tok,
                    "completion_tokens": out_tok,
                    "total_tokens": in_tok + out_tok,
                }
            });
            format!("data: {chunk}\n\ndata: [DONE]\n\n")
        }
        InboundFormat::AnthropicMessages => {
            let b_stop = json!({ "type": "content_block_stop", "index": 0 });
            let m_delta = json!({
                "type": "message_delta",
                "delta": { "stop_reason": "end_turn", "stop_sequence": Value::Null },
                "usage": { "output_tokens": out_tok }
            });
            let m_stop = json!({ "type": "message_stop" });
            format!(
                "event: content_block_stop\ndata: {b_stop}\n\nevent: message_delta\ndata: {m_delta}\n\nevent: message_stop\ndata: {m_stop}\n\n"
            )
        }
        InboundFormat::OpenAiResponses => {
            let done = json!({
                "type": "response.completed",
                "response": {
                    "id": resp_id,
                    "object": "response",
                    "status": "completed",
                    "model": model,
                    "output": [{
                        "type": "message",
                        "role": "assistant",
                        "content": [{ "type": "output_text", "text": full_text }]
                    }],
                    "usage": {
                        "input_tokens": in_tok,
                        "output_tokens": out_tok,
                        "total_tokens": in_tok + out_tok
                    }
                }
            });
            format!("event: response.completed\ndata: {done}\n\n")
        }
    }
}
