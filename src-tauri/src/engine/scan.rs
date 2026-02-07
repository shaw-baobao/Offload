use std::path::{Path, PathBuf};

use glob::glob;

use crate::engine::rules::{load_rule_pack, RulePlatform};
use crate::engine::types::{
    AppScanResult, CredentialEvidence, Evidence, EvidencePath, ScanRequest, ScanResult,
};
use crate::engine::EngineError;
use crate::platform;

pub fn scan(req: ScanRequest) -> Result<ScanResult, EngineError> {
    let pack = load_rule_pack()?;
    let platform_id = RulePlatform::current()?;

    let mut out = Vec::new();

    for app in pack.apps {
        if !app.platforms.contains(&platform_id) {
            continue;
        }

        let installations = platform::detect_installations(&app);
        let installed = !installations.is_empty();

        let evidence = build_evidence(&app, req.include_size)?;

        out.push(AppScanResult {
            app_id: app.app_id,
            display_name: app.display_name,
            installed,
            installations,
            evidence,
            risk_notes: app.risk_notes,
        });
    }

    out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    Ok(ScanResult { apps: out })
}

fn build_evidence(
    app: &crate::engine::rules::AppRule,
    include_size: bool,
) -> Result<Evidence, EngineError> {
    let mut ev = Evidence::default();

    if let Some(locs) = &app.data_locations {
        for group in locs.for_current()? {
            for pattern in group.paths {
                for p in expand_glob(&pattern)? {
                    if !p.exists() {
                        continue;
                    }

                    let meta = std::fs::metadata(&p).ok();
                    let modified = meta
                        .as_ref()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64);

                    let size = if include_size {
                        estimate_size_bytes(&p).ok()
                    } else {
                        None
                    };

                    ev.paths.push(EvidencePath {
                        path: platform::normalize_path_display(&p),
                        kind: group.kind.clone(),
                        deletable: true,
                        size_bytes: size,
                        modified_at_epoch_ms: modified,
                    });
                }
            }
        }
    }

    if let Some(browser) = &app.browser {
        if let Some(root) = browser.user_data_dir.for_current()? {
            let root = platform::expand_path_template(&root);
            let root_path = Path::new(&root);
            if root_path.exists() {
                // Evidence only. The plan builder expands profiles again with stable ordering.
                ev.paths.push(EvidencePath {
                    path: root.clone(),
                    kind: "profile_root".to_string(),
                    deletable: false,
                    size_bytes: None,
                    modified_at_epoch_ms: None,
                });

                for pat in &browser.profiles_dir_globs {
                    let globbed = platform::join_path(&platform::expand_path_template(&root), pat);
                    let globbed = platform::normalize_path_display(&globbed);

                    for m in glob(&globbed).map_err(|e| EngineError::Other(e.to_string()))? {
                        if let Ok(p) = m {
                            if p.exists() {
                                ev.paths.push(EvidencePath {
                                    path: platform::normalize_path_display(&p),
                                    kind: "profile".to_string(),
                                    deletable: true,
                                    size_bytes: None,
                                    modified_at_epoch_ms: None,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(creds) = &app.credentials {
        ev.credentials.extend(find_credential_evidence(creds));
    }

    ev.paths.sort_by(|a, b| a.path.cmp(&b.path));
    ev.paths.dedup_by(|a, b| a.path == b.path);

    Ok(ev)
}

fn find_credential_evidence(
    creds: &crate::engine::rules::CredentialsRule,
) -> Vec<CredentialEvidence> {
    if cfg!(target_os = "macos") {
        let services = creds.macos_keychain_services.clone().unwrap_or_default();
        return platform::keychain_find_services(&services);
    }

    if cfg!(target_os = "windows") {
        let prefixes = creds
            .windows_credman_target_prefixes
            .clone()
            .unwrap_or_default();
        return platform::credman_find_by_prefixes(&prefixes);
    }

    vec![]
}

fn expand_glob(input: &str) -> Result<Vec<PathBuf>, EngineError> {
    let expanded = platform::expand_path_template(input);

    // glob doesn't like Windows backslashes in patterns.
    let pattern = if cfg!(target_os = "windows") {
        expanded.replace('\\', "/")
    } else {
        expanded
    };

    // Evidence should remain lightweight. Avoid expanding '**' recursively which can be huge,
    // and some patterns like '/**' may not yield the base directory itself.
    if let Some(base) = platform::globstar_base_dir(&pattern) {
        return Ok(vec![PathBuf::from(base)]);
    }

    if pattern.contains('*') || pattern.contains('?') {
        let mut out = Vec::new();
        for entry in glob(&pattern).map_err(|e| EngineError::Other(e.to_string()))? {
            if let Ok(p) = entry {
                out.push(p);
            }
        }
        return Ok(out);
    }

    Ok(vec![PathBuf::from(pattern)])
}

fn estimate_size_bytes(path: &Path) -> Result<u64, EngineError> {
    if path.is_file() {
        return Ok(std::fs::metadata(path)?.len());
    }

    if !path.exists() {
        return Ok(0);
    }

    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(path).follow_links(false) {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let md = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if md.is_file() {
            total = total.saturating_add(md.len());
        }
    }

    Ok(total)
}
