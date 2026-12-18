use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::engine::rules::{load_rule_pack, RulePlatform};
use crate::engine::types::{Action, BuildPlanRequest, DeleteMode, Plan};
use crate::engine::EngineError;
use crate::platform;

#[derive(Clone, Default)]
pub struct PlanStore {
    inner: Arc<Mutex<HashMap<String, Plan>>>,
}

impl PlanStore {
    pub fn put(&self, plan: Plan) {
        let mut g = self.inner.lock().expect("plan store lock");
        g.insert(plan.plan_id.clone(), plan);
    }

    pub fn get(&self, plan_id: &str) -> Option<Plan> {
        let g = self.inner.lock().expect("plan store lock");
        g.get(plan_id).cloned()
    }
}

pub fn build_plan(store: &PlanStore, req: BuildPlanRequest) -> Result<Plan, EngineError> {
    let pack = load_rule_pack()?;
    let platform = RulePlatform::current()?;

    let mut actions: Vec<Action> = Vec::new();
    let mut risk_notes: Vec<String> = Vec::new();

    let selected: Vec<String> = {
        let mut ids = req.selected_app_ids.clone();
        ids.sort();
        ids.dedup();
        ids
    };

    for app in pack.apps {
        if !app.platforms.contains(&platform) {
            continue;
        }

        if !selected.contains(&app.app_id) {
            continue;
        }

        // Only plan for installed apps.
        if platform::detect_installations(&app).is_empty() {
            continue;
        }

        risk_notes.extend(app.risk_notes.clone());

        let processes = app.processes.for_current()?;
        if !processes.is_empty() {
            actions.push(Action::QuitProcess {
                app_id: app.app_id.clone(),
                names: processes,
            });
        }

        if req.options.include_credentials {
            if let Some(creds) = app.credentials.as_ref() {
                if cfg!(target_os = "macos") {
                    for service in creds.macos_keychain_services.clone().unwrap_or_default() {
                        if platform::keychain_service_exists(&service) {
                            actions.push(Action::DeleteCredential {
                                app_id: app.app_id.clone(),
                                store: crate::engine::types::CredentialStore::Keychain,
                                selector: format!("service={}", service),
                            });
                        }
                    }
                }

                if cfg!(target_os = "windows") {
                    for prefix in creds
                        .windows_credman_target_prefixes
                        .clone()
                        .unwrap_or_default()
                    {
                        let hits =
                            platform::credman_find_by_prefixes(std::slice::from_ref(&prefix));
                        for h in hits {
                            actions.push(Action::DeleteCredential {
                                app_id: app.app_id.clone(),
                                store: crate::engine::types::CredentialStore::Credman,
                                selector: h.summary,
                            });
                        }
                    }
                }
            }
        }

        let delete_mode = req.options.delete_mode;

        // Browser rules (profiles).
        if let Some(browser) = app.browser.as_ref() {
            if let Some(user_data_dir) = browser.user_data_dir.for_current()? {
                let user_data_dir = platform::expand_path_template(&user_data_dir);
                for pat in &browser.profiles_dir_globs {
                    let globbed = platform::join_path(&user_data_dir, pat);
                    let globbed = platform::normalize_path_display(&globbed);

                    let mut matches: Vec<String> = glob::glob(&globbed)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(|m| m.ok())
                        .filter(|p| p.exists())
                        .map(|p| platform::normalize_path_display(&p))
                        .collect();

                    matches.sort();
                    matches.dedup();

                    for p in matches {
                        actions.push(Action::DeletePath {
                            app_id: app.app_id.clone(),
                            path: p,
                            mode: delete_mode,
                        });
                    }
                }
            }
        }

        // Data locations: keep directory-level actions. Avoid expanding '**' recursively.
        if let Some(loc) = app.data_locations.as_ref() {
            for group in loc.for_current()? {
                for p in group.paths {
                    let expanded = platform::expand_path_template(&p);
                    if let Some(base) = platform::globstar_base_dir(&expanded) {
                        actions.push(Action::DeletePath {
                            app_id: app.app_id.clone(),
                            path: base,
                            mode: delete_mode,
                        });
                        continue;
                    }

                    if expanded.contains('*') || expanded.contains('?') {
                        let mut matches: Vec<String> = glob::glob(&expanded)
                            .ok()
                            .into_iter()
                            .flatten()
                            .filter_map(|m| m.ok())
                            .filter(|p| p.exists())
                            .map(|p| platform::normalize_path_display(&p))
                            .collect();

                        matches.sort();
                        matches.dedup();

                        for m in matches {
                            actions.push(Action::DeletePath {
                                app_id: app.app_id.clone(),
                                path: m,
                                mode: delete_mode,
                            });
                        }
                        continue;
                    }

                    actions.push(Action::DeletePath {
                        app_id: app.app_id.clone(),
                        path: expanded,
                        mode: delete_mode,
                    });
                }
            }
        }
    }

    // Deterministic ordering.
    actions.sort_by_key(|a| a.sort_key());

    // De-dup exact actions.
    actions.dedup_by(|a, b| serde_json::to_string(a).ok() == serde_json::to_string(b).ok());

    risk_notes.sort();
    risk_notes.dedup();

    let plan_hash = compute_plan_hash(&actions, &risk_notes, req.options.delete_mode);

    let plan = Plan {
        plan_id: Uuid::new_v4().to_string(),
        plan_hash,
        actions,
        risk_notes,
    };

    store.put(plan.clone());
    Ok(plan)
}

fn compute_plan_hash(actions: &[Action], risk_notes: &[String], mode: DeleteMode) -> String {
    let mut h = Sha256::new();
    h.update(format!("mode={:?}", mode));
    h.update(serde_json::to_vec(actions).unwrap_or_default());
    h.update(serde_json::to_vec(risk_notes).unwrap_or_default());
    hex::encode(h.finalize())
}
