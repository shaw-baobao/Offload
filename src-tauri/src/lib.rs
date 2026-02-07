// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/

use engine::plan::PlanStore;
use tauri::{Emitter, State};

mod engine;
mod platform;

#[derive(Default)]
struct AppState {
    plan_store: PlanStore,
}

#[tauri::command]
fn scan(req: engine::types::ScanRequest) -> Result<engine::types::ScanResult, String> {
    engine::scan::scan(req).map_err(|e| e.into_user_string())
}

#[tauri::command]
fn build_plan(
    state: State<'_, AppState>,
    req: engine::types::BuildPlanRequest,
) -> Result<engine::types::Plan, String> {
    engine::plan::build_plan(&state.plan_store, req).map_err(|e| e.into_user_string())
}

#[tauri::command]
fn get_plan(state: State<'_, AppState>, plan_id: String) -> Result<engine::types::Plan, String> {
    state
        .plan_store
        .get(&plan_id)
        .ok_or_else(|| "plan not found".to_string())
}

#[tauri::command]
fn execute_plan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plan_id: String,
) -> Result<engine::types::ExecuteResult, String> {
    let plan = state
        .plan_store
        .get(&plan_id)
        .ok_or_else(|| "plan not found".to_string())?;

    // English comment: For safety, don't allow permanent deletion through the legacy API.
    if plan
        .actions
        .iter()
        .any(|a| matches!(a, engine::types::Action::DeletePath { mode, .. } if *mode == engine::types::DeleteMode::Permanent))
    {
        return Err("永久删除需要二次确认，请使用 execute_plan_filtered".to_string());
    }

    let (res, _report) = engine::execute::execute_plan(&plan, |p| {
        let _ = app.emit("execution_progress", p);
    })
    .map_err(|e| e.into_user_string())?;

    Ok(res)
}

#[tauri::command]
fn execute_plan_filtered(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plan_id: String,
    action_indexes: Vec<usize>,
    confirm_permanent: bool,
) -> Result<engine::types::ExecuteResult, String> {
    let plan = state
        .plan_store
        .get(&plan_id)
        .ok_or_else(|| "plan not found".to_string())?;

    // English comment: Preserve the frontend's index-based selection and ordering.
    // We sort/dedup indexes for determinism, but we do not re-sort actions by sort_key,
    // otherwise users can perceive the checked list and execution order as mismatched.
    let mut indexes = action_indexes;
    indexes.sort_unstable();
    indexes.dedup();

    let mut actions = Vec::with_capacity(indexes.len());
    for idx in indexes {
        if let Some(a) = plan.actions.get(idx) {
            actions.push(a.clone());
        }
    }

    let has_permanent = actions.iter().any(|a| {
        matches!(a, engine::types::Action::DeletePath { mode, .. } if *mode == engine::types::DeleteMode::Permanent)
    });

    if has_permanent && !confirm_permanent {
        return Err("永久删除需要二次确认".to_string());
    }

    let filtered_plan = engine::types::Plan {
        plan_id: plan.plan_id.clone(),
        plan_hash: plan.plan_hash.clone(),
        actions,
        risk_notes: plan.risk_notes.clone(),
    };

    let (res, _report) = engine::execute::execute_plan(&filtered_plan, |p| {
        let _ = app.emit("execution_progress", p);
    })
    .map_err(|e| e.into_user_string())?;

    Ok(res)
}

#[tauri::command]
fn list_reports() -> Result<Vec<String>, String> {
    engine::report::list_reports().map_err(|e| e.into_user_string())
}

#[tauri::command]
fn get_report(run_id: String) -> Result<engine::types::ExecutionReport, String> {
    engine::report::read_report(&run_id).map_err(|e| e.into_user_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            scan,
            build_plan,
            get_plan,
            execute_plan,
            execute_plan_filtered,
            list_reports,
            get_report
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
