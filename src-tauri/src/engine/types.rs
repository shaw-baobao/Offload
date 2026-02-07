use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanRequest {
    pub include_size: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub apps: Vec<AppScanResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppScanResult {
    pub app_id: String,
    pub display_name: String,
    pub installed: bool,
    pub installations: Vec<Installation>,
    pub evidence: Evidence,
    pub risk_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installation {
    pub path: String,
    pub version: Option<String>,
    pub bundle_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Evidence {
    pub paths: Vec<EvidencePath>,
    pub credentials: Vec<CredentialEvidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidencePath {
    pub path: String,
    pub kind: String,
    pub deletable: bool,
    pub size_bytes: Option<u64>,
    pub modified_at_epoch_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialEvidence {
    pub store: CredentialStore,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CredentialStore {
    Keychain,
    Credman,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildPlanRequest {
    pub selected_app_ids: Vec<String>,
    pub options: PlanOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanOptions {
    pub delete_mode: DeleteMode,
    pub include_credentials: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeleteMode {
    Trash,
    Permanent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub plan_id: String,
    pub plan_hash: String,
    pub actions: Vec<Action>,
    pub risk_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    QuitProcess {
        app_id: String,
        names: Vec<String>,
    },
    DeletePath {
        app_id: String,
        path: String,
        mode: DeleteMode,
    },
    DeleteCredential {
        app_id: String,
        store: CredentialStore,
        selector: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteResult {
    pub run_id: String,
    pub report_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionProgress {
    pub run_id: String,
    pub action_index: usize,
    pub total_actions: usize,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub run_id: String,
    pub plan_hash: String,
    pub started_at_epoch_ms: i64,
    pub completed_at_epoch_ms: i64,
    pub results: Vec<ActionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub action: Action,
    pub status: ActionStatus,
    pub message: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionStatus {
    Success,
    Failed,
    Skipped,
}

impl Action {
    pub fn sort_key(&self) -> (u8, String, String) {
        match self {
            Action::QuitProcess { app_id, .. } => (10, app_id.clone(), String::new()),
            Action::DeleteCredential {
                app_id, selector, ..
            } => (20, app_id.clone(), selector.clone()),
            Action::DeletePath { app_id, path, .. } => (30, app_id.clone(), path.clone()),
        }
    }
}
