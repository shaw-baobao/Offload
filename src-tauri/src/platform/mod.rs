use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use directories::BaseDirs;
use sysinfo::{ProcessRefreshKind, RefreshKind, Signal, System};

use crate::engine::rules::AppRule;
use crate::engine::types::Installation;
use crate::engine::EngineError;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod macos {
    use crate::engine::types::CredentialEvidence;
    use crate::engine::EngineError;

    pub fn keychain_find_services(_services: &[String]) -> Vec<CredentialEvidence> {
        vec![]
    }

    pub fn keychain_service_exists(_service: &str) -> bool {
        false
    }

    pub fn keychain_delete_service(_service: &str) -> Result<(), EngineError> {
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(not(target_os = "windows"))]
mod windows {
    use crate::engine::types::CredentialEvidence;
    use crate::engine::EngineError;

    pub fn credman_find_by_prefixes(_prefixes: &[String]) -> Vec<CredentialEvidence> {
        vec![]
    }

    pub fn credman_delete_target(_target_name: &str) -> Result<(), EngineError> {
        Ok(())
    }
}

pub fn expand_path_template(input: &str) -> String {
    let mut out = input.to_string();

    if out.starts_with('~') {
        if let Some(base) = BaseDirs::new() {
            let home = base.home_dir().to_string_lossy().to_string();
            if out == "~" {
                out = home;
            } else if out.starts_with("~/") {
                out = format!("{home}/{}", out.trim_start_matches("~/"));
            }
        }
    }

    out = expand_percent_env_vars(&out);
    out
}

fn expand_percent_env_vars(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());

    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }

        // Find the next '%' to close the env var.
        let mut j = i + 1;
        while j < chars.len() && chars[j] != '%' {
            j += 1;
        }

        if j >= chars.len() {
            out.push('%');
            i += 1;
            continue;
        }

        let var_name: String = chars[i + 1..j].iter().collect();
        if var_name.is_empty() {
            out.push('%');
            i += 1;
            continue;
        }

        let value = std::env::var(&var_name)
            .or_else(|_| std::env::var(var_name.to_uppercase()))
            .or_else(|_| std::env::var(var_name.to_lowercase()));

        match value {
            Ok(v) => out.push_str(&v),
            Err(_) => {
                out.push('%');
                out.push_str(&var_name);
                out.push('%');
            }
        }

        i = j + 1;
    }

    out
}

pub fn detect_installations(rule: &AppRule) -> Vec<Installation> {
    #[cfg(target_os = "macos")]
    {
        return detect_installations_macos(rule);
    }

    #[cfg(target_os = "windows")]
    {
        return detect_installations_windows(rule);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = rule;
        return Vec::new();
    }
}

#[cfg(target_os = "macos")]
fn detect_installations_macos(rule: &AppRule) -> Vec<Installation> {
    let mut out = Vec::new();

    let app_paths = rule
        .detect
        .macos
        .as_ref()
        .and_then(|d| d.app_paths.as_ref())
        .cloned()
        .unwrap_or_default();

    for p in app_paths {
        let expanded = expand_path_template(&p);
        if Path::new(&expanded).exists() {
            out.push(Installation {
                path: expanded,
                version: None,
                bundle_id: rule
                    .detect
                    .macos
                    .as_ref()
                    .and_then(|d| d.bundle_ids.as_ref())
                    .and_then(|ids| ids.first())
                    .cloned(),
            });
        }
    }

    out
}

#[cfg(target_os = "windows")]
fn detect_installations_windows(rule: &AppRule) -> Vec<Installation> {
    let mut out = Vec::new();

    let exe_paths = rule
        .detect
        .windows
        .as_ref()
        .and_then(|d| d.exe_paths.as_ref())
        .cloned()
        .unwrap_or_default();

    for p in exe_paths {
        let expanded = expand_path_template(&p);
        if Path::new(&expanded).exists() {
            out.push(Installation {
                path: expanded,
                version: None,
                bundle_id: None,
            });
        }
    }

    out
}

pub fn quit_processes(process_names: &[String]) -> Result<(), EngineError> {
    if process_names.is_empty() {
        return Ok(());
    }

    let name_set: HashSet<String> = process_names.iter().map(|s| s.to_lowercase()).collect();

    let mut system = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::everything()),
    );

    system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let mut targets = Vec::new();
    for (pid, p) in system.processes() {
        let n = p.name().to_string_lossy().to_lowercase();
        if name_set.contains(&n) {
            targets.push(*pid);
        }
    }

    if targets.is_empty() {
        return Ok(());
    }

    // First try a gentle terminate if supported.
    for pid in &targets {
        if let Some(p) = system.process(*pid) {
            let _ = p.kill_with(Signal::Term);
        }
    }

    if wait_for_exit(&mut system, &targets, Duration::from_secs(5)) {
        return Ok(());
    }

    // Fallback to kill.
    for pid in &targets {
        if let Some(p) = system.process(*pid) {
            let _ = p.kill();
        }
    }

    let _ = wait_for_exit(&mut system, &targets, Duration::from_secs(3));
    Ok(())
}

fn wait_for_exit(system: &mut System, pids: &[sysinfo::Pid], timeout: Duration) -> bool {
    let started = std::time::Instant::now();

    while started.elapsed() < timeout {
        system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let mut any_alive = false;
        for pid in pids {
            if system.process(*pid).is_some() {
                any_alive = true;
                break;
            }
        }

        if !any_alive {
            return true;
        }

        std::thread::sleep(Duration::from_millis(200));
    }

    false
}

pub fn move_to_trash(path: &Path) -> Result<(), EngineError> {
    trash::delete(path).map_err(|e| EngineError::Other(e.to_string()))
}

pub fn delete_permanent(path: &Path) -> Result<(), EngineError> {
    if !path.exists() {
        return Ok(());
    }

    let md = path.metadata()?;
    if md.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

pub fn keychain_find_services(
    services: &[String],
) -> Vec<crate::engine::types::CredentialEvidence> {
    macos::keychain_find_services(services)
}

pub fn keychain_service_exists(service: &str) -> bool {
    macos::keychain_service_exists(service)
}

pub fn keychain_delete_service(service: &str) -> Result<(), EngineError> {
    macos::keychain_delete_service(service)
}

pub fn credman_find_by_prefixes(
    prefixes: &[String],
) -> Vec<crate::engine::types::CredentialEvidence> {
    windows::credman_find_by_prefixes(prefixes)
}

pub fn credman_delete_target(target_name: &str) -> Result<(), EngineError> {
    windows::credman_delete_target(target_name)
}

pub fn normalize_path_display(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

pub fn join_path(base: &str, child: &str) -> PathBuf {
    Path::new(base).join(child)
}

pub fn globstar_base_dir(pattern: &str) -> Option<String> {
    // English comment: Treat globstar patterns as directory-level operations to avoid
    // recursive expansion and excessive plan/evidence size.
    if !pattern.contains("**") {
        return None;
    }

    let base = pattern.split("**").next().unwrap_or("");
    let base = base.trim_end_matches('/').trim_end_matches('\\');
    if base.is_empty() {
        return None;
    }

    Some(base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globstar_base_dir_trims_separators() {
        assert_eq!(globstar_base_dir("/a/b/**").as_deref(), Some("/a/b"));
        assert_eq!(globstar_base_dir("/a/b/**/").as_deref(), Some("/a/b"));
        assert_eq!(globstar_base_dir("/a/b/**//").as_deref(), Some("/a/b"));
    }

    #[test]
    fn globstar_base_dir_none_when_missing() {
        assert_eq!(globstar_base_dir("/a/b/*"), None);
        assert_eq!(globstar_base_dir("/a/b"), None);
    }

    #[test]
    fn expand_path_template_percent_env_vars() {
        // English comment: %VAR% expansion is supported across platforms.
        std::env::set_var("OFFBOARD_TEST_VAR", "abc");
        let out = expand_path_template("%OFFBOARD_TEST_VAR%/x");
        assert!(out.contains("abc"));
        assert!(out.ends_with("/x") || out.ends_with("\\x"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn expand_path_template_tilde_home() {
        let home = std::env::var("HOME").expect("HOME");
        let out = expand_path_template("~/x");
        assert_eq!(out, format!("{home}/x"));
    }
}
