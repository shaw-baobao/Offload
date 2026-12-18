import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

type CredentialStore = "keychain" | "credman";
type DeleteMode = "trash" | "permanent";

type EvidencePath = {
  path: string;
  kind: string;
  deletable: boolean;
  size_bytes?: number;
  modified_at_epoch_ms?: number;
};

type CredentialEvidence = {
  store: CredentialStore;
  summary: string;
};

type Evidence = {
  paths: EvidencePath[];
  credentials: CredentialEvidence[];
};

type AppScanResult = {
  app_id: string;
  display_name: string;
  installed: boolean;
  evidence: Evidence;
  risk_notes: string[];
};

type ScanResult = {
  apps: AppScanResult[];
};

type Action =
  | { type: "quit_process"; app_id: string; names: string[] }
  | { type: "delete_path"; app_id: string; path: string; mode: DeleteMode }
  | {
      type: "delete_credential";
      app_id: string;
      store: CredentialStore;
      selector: string;
    };

type Plan = {
  plan_id: string;
  plan_hash: string;
  actions: Action[];
  risk_notes: string[];
};

type ActionStatus = "success" | "failed" | "skipped";

type ActionResult = {
  action: Action;
  status: ActionStatus;
  message: string;
  duration_ms: number;
};

type ExecutionReport = {
  run_id: string;
  plan_hash: string;
  started_at_epoch_ms: number;
  completed_at_epoch_ms: number;
  results: ActionResult[];
};

type ExecutionProgress = {
  run_id: string;
  action_index: number;
  total_actions: number;
  action: Action;
};

type Stage = "scan" | "plan" | "execute" | "report";

type PlanOptions = {
  delete_mode: DeleteMode;
  include_credentials: boolean;
};

type MiniApp = {
  app_id: string;
  display_name: string;
  installed: boolean;
  evidence_paths: number;
  credential_evidence: number;
};

function actionLabel(a: Action) {
  if (a.type === "quit_process") return `退出进程: ${a.names.join(", ")}`;
  if (a.type === "delete_path") return `删除路径(${a.mode}): ${a.path}`;
  return `删除凭据(${a.store}): ${a.selector}`;
}

function appIconSeed(appId: string) {
  // English comment: deterministic color per app.
  let h = 0;
  for (let i = 0; i < appId.length; i++) {
    h = (h * 31 + appId.charCodeAt(i)) >>> 0;
  }
  return h;
}

function AppCard({
  app,
  selected,
  onToggle,
}: {
  app: MiniApp;
  selected: boolean;
  onToggle: (next: boolean) => void;
}) {
  const seed = appIconSeed(app.app_id);
  const c1 = `hsl(${seed % 360} 85% 62%)`;
  const c2 = `hsl(${(seed * 7) % 360} 85% 56%)`;

  return (
    <label className={`ob-app ${app.installed ? "" : "is-disabled"}`}>
      <div
        className="ob-app__icon"
        style={{ background: `linear-gradient(135deg, ${c1}, ${c2})` }}
      />
      <div className="ob-app__meta">
        <div className="ob-app__name">
          {app.display_name}
          <span className={`ob-badge ${app.installed ? "" : "is-off"}`}>
            {app.installed ? "已安装" : "未检测到"}
          </span>
        </div>
        <div className="ob-app__id">{app.app_id}</div>
        <div className="ob-app__stats">
          证据 {app.evidence_paths} · 凭据 {app.credential_evidence}
        </div>
      </div>
      <div className="ob-app__right">
        <input
          type="checkbox"
          checked={selected}
          disabled={!app.installed}
          onChange={(e) => onToggle(e.currentTarget.checked)}
        />
      </div>
    </label>
  );
}

function App() {
  const [stage, setStage] = useState<Stage>("scan");
  const [scanResult, setScanResult] = useState<ScanResult | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [executeError, setExecuteError] = useState<string | null>(null);

  const [selectedApps, setSelectedApps] = useState<Record<string, boolean>>({});
  const [options, setOptions] = useState<PlanOptions>({
    delete_mode: "trash",
    include_credentials: false,
  });

  const [plan, setPlan] = useState<Plan | null>(null);
  const [selectedActions, setSelectedActions] = useState<Record<number, boolean>>({});

  const [progress, setProgress] = useState<ExecutionProgress | null>(null);
  const [runId, setRunId] = useState<string | null>(null);
  const [report, setReport] = useState<ExecutionReport | null>(null);

  const installedApps = useMemo(() => {
    return (scanResult?.apps ?? []).filter((a) => a.installed);
  }, [scanResult]);

  const miniApps: MiniApp[] = useMemo(() => {
    return (scanResult?.apps ?? []).map((a) => ({
      app_id: a.app_id,
      display_name: a.display_name,
      installed: a.installed,
      evidence_paths: a.evidence.paths.length,
      credential_evidence: a.evidence.credentials.length,
    }));
  }, [scanResult]);

  const selectedCount = useMemo(() => {
    return Object.values(selectedApps).filter(Boolean).length;
  }, [selectedApps]);

  useEffect(() => {
    // English comment: subscribe to backend progress events.
    let unlisten: (() => void) | null = null;
    listen<ExecutionProgress>("execution_progress", (event) => {
      setProgress(event.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  async function doScan() {
    setScanError(null);
    setScanResult(null);

    try {
      const res = await invoke<ScanResult>("scan", {
        req: { include_size: false },
      });
      setScanResult(res);

      const next: Record<string, boolean> = {};
      for (const a of res.apps) {
        if (a.installed) next[a.app_id] = true;
      }
      setSelectedApps(next);
      setStage("scan");
    } catch (e) {
      setScanError(String(e));
    }
  }

  async function doBuildPlan() {
    const appIds = Object.entries(selectedApps)
      .filter(([, v]) => v)
      .map(([k]) => k);

    const p = await invoke<Plan>("build_plan", {
      req: { selected_app_ids: appIds, options },
    });

    setPlan(p);

    const sel: Record<number, boolean> = {};
    p.actions.forEach((_, idx) => {
      sel[idx] = true;
    });
    setSelectedActions(sel);
    setStage("plan");
  }

  async function doExecute() {
    if (!plan) return;

    setExecuteError(null);

    const indexes = Object.entries(selectedActions)
      .filter(([, v]) => v)
      .map(([k]) => Number(k))
      .filter((n) => Number.isFinite(n))
      .sort((a, b) => a - b);

    const selected = indexes.map((i) => plan.actions[i]).filter(Boolean);
    const hasPermanent = selected.some(
      (a) => a.type === "delete_path" && a.mode === "permanent",
    );

    let confirmPermanent = false;
    if (hasPermanent) {
      // English comment: simple double confirmation for permanent deletion.
      const ok1 = window.confirm(
        "你选择了【永久删除】。这将不可恢复。确定继续吗？",
      );
      if (!ok1) return;
      const token = window.prompt('请输入 "DELETE" 以确认永久删除');
      if (token !== "DELETE") return;
      confirmPermanent = true;
    }

    setProgress(null);
    setReport(null);

    setStage("execute");

    try {
      const res = await invoke<{ run_id: string; report_path: string }>(
        "execute_plan_filtered",
        {
          plan_id: plan.plan_id,
          action_indexes: indexes,
          confirm_permanent: confirmPermanent,
        },
      );

      setRunId(res.run_id);

      const rep = await invoke<ExecutionReport>("get_report", {
        run_id: res.run_id,
      });
      setReport(rep);
      setStage("report");
    } catch (e) {
      // English comment: surface execution failures to the user.
      setExecuteError(String(e));
      setStage("plan");
    }
  }

  async function loadReport(id: string) {
    const rep = await invoke<ExecutionReport>("get_report", { run_id: id });
    setRunId(id);
    setReport(rep);
    setStage("report");
  }

  useEffect(() => {
    doScan().catch(() => {
      // English comment: scan errors are shown via scanError.
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="ob-root">
      <div className="ob-topbar">
        <div className="ob-topbar__title">
          <div className="ob-brand">Offboard</div>
          <div className="ob-sub">
            一键离职清理 | 已选应用 {selectedCount} | 当前阶段 {stage.toUpperCase()}
          </div>
        </div>

        <div className="ob-topbar__actions">
          <button className="ob-btn" onClick={doScan}>
            重新扫描
          </button>
          <button
            className="ob-btn ob-btn--ghost"
            onClick={async () => {
              const ids = await invoke<string[]>("list_reports");
              if (ids.length > 0) await loadReport(ids[ids.length - 1]);
            }}
          >
            打开最近报告
          </button>
        </div>
      </div>

      <div className="ob-grid">
        <section className="ob-panel">
          <div className="ob-panel__head">
            <h2 className="ob-panel__title">Apps</h2>
            <div className="ob-panel__right">
              <span className="ob-pill">MVP</span>
              <span className="ob-pill">WeChat / QQ / Chrome / Edge …</span>
            </div>
          </div>
          <div className="ob-panel__body">
            <div className="ob-help">
              勾选需要清理的应用。未检测到安装的应用不会执行任何动作。
            </div>

            {scanError && (
              <div className="ob-alert ob-alert--danger">
                <div className="ob-alert__title">扫描失败</div>
                <div className="ob-alert__body">{scanError}</div>
              </div>
            )}

            {!scanResult ? (
              <div className="ob-skeleton">正在扫描...</div>
            ) : (
              <div className="ob-app-list">
                {miniApps.map((a) => (
                  <AppCard
                    key={a.app_id}
                    app={a}
                    selected={!!selectedApps[a.app_id]}
                    onToggle={(next) =>
                      setSelectedApps((s) => ({
                        ...s,
                        [a.app_id]: next,
                      }))
                    }
                  />
                ))}
              </div>
            )}
          </div>
        </section>

        <section className="ob-panel">
          <div className="ob-panel__head">
            <h2 className="ob-panel__title">Options</h2>
            <div className="ob-panel__right">
              <span className="ob-pill">安全优先</span>
            </div>
          </div>
          <div className="ob-panel__body">
            <div className="ob-stack">
              <div className="ob-inline">
                <span className="ob-kv__k">删除模式</span>
                <select
                  className="ob-input"
                  value={options.delete_mode}
                  onChange={(e) =>
                    setOptions((o) => ({
                      ...o,
                      delete_mode: e.currentTarget.value as DeleteMode,
                    }))
                  }
                >
                  <option value="trash">回收站/废纸篓（推荐）</option>
                  <option value="permanent">永久删除（危险）</option>
                </select>
              </div>

              <label className="ob-inline">
                <input
                  type="checkbox"
                  checked={options.include_credentials}
                  onChange={(e) =>
                    setOptions((o) => ({
                      ...o,
                      include_credentials: e.currentTarget.checked,
                    }))
                  }
                />
                同时清理凭据（Keychain/CredMan）
              </label>

              <div className="ob-divider" />

              <button
                className="ob-btn"
                onClick={doBuildPlan}
                disabled={installedApps.length === 0}
              >
                生成清理计划
              </button>

              <div className="ob-help">
                永久删除需要二次确认，且不可恢复。MVP 建议始终使用回收站/废纸篓。
              </div>
            </div>
          </div>
        </section>

        <section className="ob-panel">
          <div className="ob-panel__head">
            <h2 className="ob-panel__title">Plan</h2>
            <div className="ob-panel__right">
              <span className="ob-pill">
                已选动作 {Object.values(selectedActions).filter(Boolean).length}
              </span>
            </div>
          </div>
          <div className="ob-panel__body">
            {!plan ? (
              <div className="ob-help">先生成清理计划，再勾选要执行的动作。</div>
            ) : (
              <div className="ob-stack">
                {executeError && (
                  <div className="ob-alert ob-alert--danger">
                    <div className="ob-alert__title">执行失败</div>
                    <div className="ob-alert__body">{executeError}</div>
                  </div>
                )}

                <div className="ob-kv">
                  <div className="ob-kv__k">plan_id</div>
                  <div className="ob-kv__v">{plan.plan_id}</div>
                </div>
                <div className="ob-kv">
                  <div className="ob-kv__k">hash</div>
                  <div className="ob-kv__v">{plan.plan_hash.slice(0, 12)}…</div>
                </div>
                <div className="ob-kv">
                  <div className="ob-kv__k">actions</div>
                  <div className="ob-kv__v">{plan.actions.length}</div>
                </div>

                {plan.risk_notes.length > 0 && (
                  <details>
                    <summary>风险提示</summary>
                    <ul>
                      {plan.risk_notes.map((r, i) => (
                        <li key={i}>{r}</li>
                      ))}
                    </ul>
                  </details>
                )}

                <div className="ob-actions">
                  {plan.actions.map((a, idx) => (
                    <label key={idx} className="ob-action">
                      <input
                        type="checkbox"
                        checked={!!selectedActions[idx]}
                        onChange={(e) =>
                          setSelectedActions((s) => ({
                            ...s,
                            [idx]: e.currentTarget.checked,
                          }))
                        }
                      />
                      <div className="ob-action__label">{actionLabel(a)}</div>
                    </label>
                  ))}
                </div>

                <button className="ob-btn" onClick={doExecute}>
                  执行（按勾选动作）
                </button>
              </div>
            )}
          </div>
        </section>

        <section className="ob-panel">
          <div className="ob-panel__head">
            <h2 className="ob-panel__title">Run & Report</h2>
            <div className="ob-panel__right">
              {progress ? (
                <span className="ob-pill">
                  {progress.action_index + 1}/{progress.total_actions}
                </span>
              ) : (
                <span className="ob-pill">idle</span>
              )}
            </div>
          </div>
          <div className="ob-panel__body">
            {stage === "execute" && (
              <div className="ob-stack">
                {progress ? (
                  <>
                    <div className="ob-kv">
                      <div className="ob-kv__k">run_id</div>
                      <div className="ob-kv__v">{progress.run_id}</div>
                    </div>
                    <div className="ob-help">当前动作：{actionLabel(progress.action)}</div>
                  </>
                ) : (
                  <div className="ob-help">等待进度事件...</div>
                )}

                {runId && (
                  <button className="ob-btn ob-btn--ghost" onClick={() => loadReport(runId)}>
                    刷新报告
                  </button>
                )}
              </div>
            )}

            {stage === "report" && report && (
              <div className="ob-report">
                {report.results.map((r, idx) => (
                  <div key={idx} className={`ob-report__row is-${r.status}`}>
                    <div className="ob-report__head">
                      <div className="ob-report__status">
                        {r.status.toUpperCase()}
                      </div>
                      <div className="ob-report__meta">
                        #{idx + 1} · {r.duration_ms}ms
                      </div>
                    </div>
                    <div className="ob-report__label">{actionLabel(r.action)}</div>
                    <div className="ob-report__msg">{r.message}</div>
                  </div>
                ))}
              </div>
            )}

            {stage !== "execute" && stage !== "report" && (
              <div className="ob-help">执行完成后会在此处显示进度与报告。</div>
            )}
          </div>
        </section>
      </div>

      <footer className="ob-footer">
        删除是高风险操作，默认建议使用回收站/废纸篓模式。
      </footer>
    </div>
  );
}

export default App;
