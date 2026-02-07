use std::{path::Path, time::Instant};

use uuid::Uuid;

use super::{
    report::write_report,
    types::{
        Action, ActionResult, ActionStatus, DeleteMode, ExecuteResult, ExecutionProgress,
        ExecutionReport, Plan,
    },
    EngineError,
};

pub fn execute_plan<F>(
    plan: &Plan,
    mut on_progress: F,
) -> Result<(ExecuteResult, ExecutionReport), EngineError>
where
    F: FnMut(ExecutionProgress),
{
    let run_id = Uuid::new_v4().to_string();
    let started_at_epoch_ms = now_epoch_ms();

    let mut results: Vec<ActionResult> = Vec::with_capacity(plan.actions.len());

    for (idx, action) in plan.actions.iter().cloned().enumerate() {
        on_progress(ExecutionProgress {
            run_id: run_id.clone(),
            action_index: idx,
            total_actions: plan.actions.len(),
            action: action.clone(),
        });

        let t0 = Instant::now();
        let res = run_action(&action);
        let duration_ms = t0.elapsed().as_millis() as u64;

        match res {
            Ok(msg) => results.push(ActionResult {
                action,
                status: ActionStatus::Success,
                message: msg,
                duration_ms,
            }),
            Err(e) => results.push(ActionResult {
                action,
                status: ActionStatus::Failed,
                message: e.into_user_string(),
                duration_ms,
            }),
        }
    }

    let completed_at_epoch_ms = now_epoch_ms();

    let report = ExecutionReport {
        run_id: run_id.clone(),
        plan_hash: plan.plan_hash.clone(),
        started_at_epoch_ms,
        completed_at_epoch_ms,
        results,
    };

    let report_path = write_report(&run_id, &report)?
        .to_string_lossy()
        .to_string();

    Ok((
        ExecuteResult {
            run_id,
            report_path,
        },
        report,
    ))
}

fn run_action(action: &Action) -> Result<String, EngineError> {
    match action {
        Action::QuitProcess { names, .. } => {
            crate::platform::quit_processes(names)?;
            Ok("processes quit".to_string())
        }
        Action::DeletePath { path, mode, .. } => {
            let p = Path::new(path);
            if !p.exists() {
                return Ok("path not found (skipped)".to_string());
            }

            match mode {
                DeleteMode::Trash => {
                    crate::platform::move_to_trash(p)?;
                    Ok("moved to trash".to_string())
                }
                DeleteMode::Permanent => {
                    crate::platform::delete_permanent(p)?;
                    Ok("deleted".to_string())
                }
            }
        }
        Action::DeleteCredential {
            store, selector, ..
        } => match store {
            crate::engine::types::CredentialStore::Keychain => {
                let service = selector.strip_prefix("service=").unwrap_or(selector);
                crate::platform::keychain_delete_service(service)?;
                Ok("keychain entry deleted".to_string())
            }
            crate::engine::types::CredentialStore::Credman => {
                let target = selector.strip_prefix("target=").unwrap_or(selector);
                crate::platform::credman_delete_target(target)?;
                Ok("credman entry deleted".to_string())
            }
        },
    }
}

fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
