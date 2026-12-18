use crate::models::{FileApprovalDecision, FileApprovalPayload, SseEvent};
use crate::store::AppStore;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;
use tokio::process::Child;
use tokio::sync::{broadcast, oneshot, Mutex as AsyncMutex};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub enum ShellEvent {
    SetTheme(String),
    DragWindow,
    MinimizeWindow,
    ToggleMaximize,
    CloseWindow,
    ResizeWindow(tao::window::ResizeDirection),
}

pub struct ManagedOpenCodeServer {
    pub child: Child,
    pub url: String,
}

pub struct PendingFileApproval {
    pub payload: FileApprovalPayload,
    pub tx: oneshot::Sender<FileApprovalDecision>,
}

#[derive(Clone)]
pub struct AppState {
    pub store: AppStore,
    pub api_token: String,
    pub data_dir: PathBuf,
    pub bound_port: Arc<Mutex<u16>>,
    pub sse_tx: broadcast::Sender<SseEvent>,
    pub http: reqwest::Client,
    pub active_runs: Arc<Mutex<HashMap<String, (u64, CancellationToken)>>>,
    pub pending_approvals: Arc<Mutex<HashMap<String, PendingFileApproval>>>,
    pub run_seq: Arc<AtomicU64>,
    pub account_rr_cursor: Arc<AtomicUsize>,
    pub opencode_server: Arc<AsyncMutex<Option<ManagedOpenCodeServer>>>,
    pub router9_server: Arc<AsyncMutex<Option<ManagedOpenCodeServer>>>,
    pub opencode_models_cache: Arc<Mutex<Vec<String>>>,
    pub avatar_cache: Arc<Mutex<HashMap<i64, String>>>,
    pub game_meta_cache: Arc<Mutex<HashMap<u64, crate::models::RobloxGameInfo>>>,
    pub shell_proxy: Option<EventLoopProxy<ShellEvent>>,
}

impl AppState {
    pub fn new(
        store: AppStore,
        api_token: String,
        data_dir: PathBuf,
        bound_port: u16,
        shell_proxy: Option<EventLoopProxy<ShellEvent>>,
    ) -> Self {
        let (sse_tx, _) = broadcast::channel(2048);
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(20))
            .read_timeout(std::time::Duration::from_secs(120))
            .user_agent("ryzex-dex-ai/0.1")
            .build()
            .expect("reqwest client");
        Self {
            store,
            api_token,
            data_dir,
            bound_port: Arc::new(Mutex::new(bound_port)),
            sse_tx,
            http,
            active_runs: Arc::new(Mutex::new(HashMap::new())),
            pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            run_seq: Arc::new(AtomicU64::new(1)),
            account_rr_cursor: Arc::new(AtomicUsize::new(0)),
            opencode_server: Arc::new(AsyncMutex::new(None)),
            router9_server: Arc::new(AsyncMutex::new(None)),
            opencode_models_cache: Arc::new(Mutex::new(Vec::new())),
            avatar_cache: Arc::new(Mutex::new(HashMap::new())),
            game_meta_cache: Arc::new(Mutex::new(HashMap::new())),
            shell_proxy,
        }
    }

    pub fn effective_base_url(&self) -> String {
        if let Ok(settings) = self.store.get_settings() {
            let pub_url = settings.public_base_url.trim().trim_end_matches('/');
            if pub_url.starts_with("http://") || pub_url.starts_with("https://") {
                return pub_url.to_string();
            }
        }
        let port = *self.bound_port.lock().expect("port lock");
        format!("http://127.0.0.1:{port}")
    }

    pub fn emit(&self, event: &str, chat_id: Option<&str>, data: Value) {
        let _ = self.sse_tx.send(SseEvent {
            event: event.to_string(),
            chat_id: chat_id.map(str::to_string),
            data,
        });
    }

    pub fn register_run(&self, chat_id: &str) -> (u64, CancellationToken) {
        let mut map = self.active_runs.lock().expect("runs lock");
        if let Some((_, old)) = map.remove(chat_id) {
            old.cancel();
        }
        let run_id = self.run_seq.fetch_add(1, Ordering::Relaxed);
        let tok = CancellationToken::new();
        map.insert(chat_id.to_string(), (run_id, tok.clone()));
        (run_id, tok)
    }

    pub fn cancel_run(&self, chat_id: &str) -> bool {
        self.cancel_approvals_for_chat(chat_id);
        let mut map = self.active_runs.lock().expect("runs lock");
        if let Some((_, tok)) = map.remove(chat_id) {
            tok.cancel();
            return true;
        }
        false
    }

    pub fn register_approval(
        &self,
        payload: FileApprovalPayload,
    ) -> oneshot::Receiver<FileApprovalDecision> {
        let (tx, rx) = oneshot::channel();
        let id = payload.approval_id.clone();
        self.pending_approvals
            .lock()
            .expect("approvals lock")
            .insert(id, PendingFileApproval { payload, tx });
        rx
    }

    pub fn resolve_approval(
        &self,
        chat_id: &str,
        approval_id: &str,
        decision: FileApprovalDecision,
    ) -> Result<FileApprovalPayload, String> {
        let mut map = self.pending_approvals.lock().expect("approvals lock");
        let belongs = map
            .get(approval_id)
            .map(|p| p.payload.chat_id == chat_id)
            .unwrap_or(false);
        if !belongs {
            return Err("approval request not found or already resolved".into());
        }
        let pending = map.remove(approval_id).expect("checked");
        let payload = pending.payload.clone();
        let _ = pending.tx.send(decision);
        Ok(payload)
    }

    pub fn remove_approval(&self, approval_id: &str) {
        self.pending_approvals
            .lock()
            .expect("approvals lock")
            .remove(approval_id);
    }

    pub fn list_pending_approvals(&self, chat_id: &str) -> Vec<FileApprovalPayload> {
        let map = self.pending_approvals.lock().expect("approvals lock");
        let mut list: Vec<FileApprovalPayload> = map
            .values()
            .filter(|p| p.payload.chat_id == chat_id)
            .map(|p| p.payload.clone())
            .collect();
        list.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        list
    }

    pub fn cancel_approvals_for_chat(&self, chat_id: &str) {
        let mut map = self.pending_approvals.lock().expect("approvals lock");
        let ids: Vec<String> = map
            .iter()
            .filter(|(_, p)| p.payload.chat_id == chat_id)
            .map(|(k, _)| k.clone())
            .collect();
        for id in ids {
            if let Some(pending) = map.remove(&id) {
                let _ = pending.tx.send(FileApprovalDecision {
                    decision: "deny".into(),
                    override_dir: None,
                    override_filename: None,
                    note: Some("cancelled".into()),
                });
            }
        }
    }

    /// Clears the active run only if `run_id` still owns `chat_id`.
    /// Returns `true` if this run was still current (not superseded by a newer run).
    pub fn is_running(&self, chat_id: &str) -> bool {
        self.active_runs
            .lock()
            .expect("runs lock")
            .contains_key(chat_id)
    }

    pub fn clear_run(&self, chat_id: &str, run_id: u64) -> bool {
        let mut map = self.active_runs.lock().expect("runs lock");
        match map.get(chat_id) {
            Some((cur_id, _)) if *cur_id == run_id => {
                map.remove(chat_id);
                true
            }
            Some(_) => false,
            None => true,
        }
    }

    pub async fn shutdown_all_async(&self) {
        {
            let mut approvals = self.pending_approvals.lock().expect("approvals lock");
            for (_, pending) in approvals.drain() {
                let _ = pending.tx.send(FileApprovalDecision {
                    decision: "deny".into(),
                    override_dir: None,
                    override_filename: None,
                    note: Some("app_shutdown".into()),
                });
            }
        }
        {
            let mut map = self.active_runs.lock().expect("runs lock");
            for (_, (_, tok)) in map.drain() {
                tok.cancel();
            }
        }
        let mut srv = self.opencode_server.lock().await;
        if let Some(mut handle) = srv.take() {
            let _ = handle.child.kill().await;
        }
        let mut r9 = self.router9_server.lock().await;
        if let Some(mut handle) = r9.take() {
            let _ = handle.child.kill().await;
        }
    }
}
