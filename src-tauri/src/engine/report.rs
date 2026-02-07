use std::{fs, path::PathBuf};

use directories::ProjectDirs;

use crate::engine::types::ExecutionReport;
use crate::engine::EngineError;

pub fn reports_dir() -> Result<PathBuf, EngineError> {
    let proj = ProjectDirs::from("com", "offboard", "Offboard")
        .ok_or_else(|| EngineError::Other("cannot resolve app data dir".to_string()))?;

    let dir = proj.data_dir().join("reports");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn write_report(run_id: &str, report: &ExecutionReport) -> Result<PathBuf, EngineError> {
    let dir = reports_dir()?;
    let path = dir.join(format!("{run_id}.json"));

    let bytes = serde_json::to_vec_pretty(report)?;
    fs::write(&path, bytes)?;
    Ok(path)
}

pub fn read_report(run_id: &str) -> Result<ExecutionReport, EngineError> {
    let dir = reports_dir()?;
    let path = dir.join(format!("{run_id}.json"));
    let bytes = fs::read(&path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn list_reports() -> Result<Vec<String>, EngineError> {
    let dir = reports_dir()?;

    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }

        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            out.push(stem.to_string());
        }
    }

    out.sort();
    Ok(out)
}

// English comment: keep the API minimal for MVP.
