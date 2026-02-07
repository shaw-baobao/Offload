use crate::engine::types::{CredentialEvidence, CredentialStore};
use crate::engine::EngineError;

#[cfg(target_os = "windows")]
use windows::core::PCWSTR;
#[cfg(target_os = "windows")]
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredEnumerateW, CredFree, CREDENTIALW, CRED_ENUMERATE_FLAGS,
};

#[cfg(target_os = "windows")]
fn pwstr_to_string(p: windows::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }

    unsafe {
        let mut len = 0usize;
        while *p.0.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(p.0, len);
        String::from_utf16_lossy(slice)
    }
}

#[cfg(target_os = "windows")]
fn utf16_null(s: &str) -> Vec<u16> {
    // English comment: Windows APIs expect null-terminated UTF-16.
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
struct CredList {
    ptr: *mut *mut CREDENTIALW,
}

#[cfg(target_os = "windows")]
impl Drop for CredList {
    fn drop(&mut self) {
        // English comment: CredEnumerateW allocates a single buffer for the list.
        if !self.ptr.is_null() {
            unsafe { CredFree(self.ptr as _) };
        }
    }
}

pub fn credman_find_by_prefixes(prefixes: &[String]) -> Vec<CredentialEvidence> {
    // English comment: Be conservative. If no prefixes are configured, return nothing.
    if prefixes.is_empty() {
        return vec![];
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = prefixes;
        return vec![];
    }

    #[cfg(target_os = "windows")]
    unsafe {
        use std::collections::BTreeSet;

        let mut seen: BTreeSet<String> = BTreeSet::new();

        for prefix in prefixes.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            // English comment: CredEnumerateW supports wildcards; use prefix* for prefix match.
            let filter = if prefix.contains('*') || prefix.contains('?') {
                prefix.to_string()
            } else {
                format!("{}*", prefix)
            };

            let wide = utf16_null(&filter);
            let mut count: u32 = 0;
            let mut creds: *mut *mut CREDENTIALW = std::ptr::null_mut();

            if CredEnumerateW(
                PCWSTR(wide.as_ptr()),
                Some(CRED_ENUMERATE_FLAGS(0)),
                &mut count,
                &mut creds,
            )
            .is_err()
                || creds.is_null()
            {
                continue;
            }

            let _guard = CredList { ptr: creds };
            let list = std::slice::from_raw_parts(creds, count as usize);
            for c in list {
                if c.is_null() {
                    continue;
                }

                let target = pwstr_to_string((**c).TargetName);
                if target.is_empty() {
                    continue;
                }

                if !prefix.contains('*') && !prefix.contains('?') && !target.starts_with(prefix) {
                    continue;
                }

                // English comment: selector encodes both target and type, so delete can be accurate.
                seen.insert(format!("target={}|type={}", target, (**c).Type.0));
            }
        }

        seen.into_iter()
            .map(|summary| CredentialEvidence {
                store: CredentialStore::Credman,
                summary,
            })
            .collect()
    }
}

pub fn credman_delete_target(selector: &str) -> Result<(), EngineError> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = selector;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    unsafe {
        // English comment: Accept both "target=...|type=..." and raw target strings.
        let mut target_name = selector;
        let mut cred_type: u32 = 1; // CRED_TYPE_GENERIC

        if let Some(rest) = selector.strip_prefix("target=") {
            target_name = rest;
        }

        if let Some((t, ty)) = target_name.split_once("|type=") {
            target_name = t;
            if let Ok(v) = ty.parse::<u32>() {
                cred_type = v;
            }
        }

        let wide = utf16_null(target_name);
        let ty = windows::Win32::Security::Credentials::CRED_TYPE(cred_type);

        CredDeleteW(PCWSTR(wide.as_ptr()), ty, Some(0))
            .map_err(|e| EngineError::Other(format!("CredDeleteW failed: {e}")))?;

        Ok(())
    }
}
