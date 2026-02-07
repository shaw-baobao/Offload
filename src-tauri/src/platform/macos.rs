use std::process::Command;

use crate::engine::types::{CredentialEvidence, CredentialStore};
use crate::engine::EngineError;

pub fn keychain_find_services(services: &[String]) -> Vec<CredentialEvidence> {
    let mut out = Vec::new();

    for s in services {
        if keychain_service_exists(s) {
            out.push(CredentialEvidence {
                store: CredentialStore::Keychain,
                summary: format!("service={}", s),
            });
        }
    }

    out
}

pub fn keychain_service_exists(service: &str) -> bool {
    let status = Command::new("security")
        .args(["find-generic-password", "-s", service])
        .status();

    match status {
        Ok(s) => s.success(),
        Err(_) => false,
    }
}

pub fn keychain_delete_service(service: &str) -> Result<(), EngineError> {
    let out = Command::new("security")
        .args(["delete-generic-password", "-s", service])
        .output()?;

    if out.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    Err(EngineError::CommandFailed {
        cmd: "security delete-generic-password".to_string(),
        detail: stderr,
    })
}
