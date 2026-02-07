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

function actionLabel(a: Action) {
  if (a.type === "quit_process") return `退出进程: ${a.names.join(", ")}`;
  if (a.type === "delete_path") return `删除路径(${a.mode}): ${a.path}`;
  return `删除凭据(${a.store}): ${a.selector}`;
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
    <main className="container" style={{ maxWidth: 980, margin: "0 auto" }}>
      <header style={{ display: "flex", justifyContent: "space-between", gap: 12 }}>
        <div style={{ textAlign: "left" }}>
          <h1 style={{ margin: 0 }}>Offboard</h1>
          <p style={{ marginTop: 8, opacity: 0.8 }}>
            MVP: WeChat, Telegram, Chrome, Edge
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <button onClick={doScan}>重新扫描</button>
          <button
            onClick={async () => {
              const ids = await invoke<string[]>("list_reports");
              if (ids.length > 0) await loadReport(ids[ids.length - 1]);
            }}
          >
            打开最近报告
          </button>
        </div>
      </header>

      {scanError && (
        <section
          style={{
            marginTop: 16,
            padding: 12,
            borderRadius: 12,
            border: "1px solid rgba(255,0,0,0.25)",
            background: "rgba(255,0,0,0.06)",
            color: "#111",
            textAlign: "left",
          }}
        >
          <div style={{ fontWeight: 700 }}>扫描失败</div>
          <div style={{ marginTop: 6, fontSize: 12, opacity: 0.9 }}>
            {scanError}
          </div>
        </section>
      )}

      {stage === "scan" && (
        <section style={{ marginTop: 24, textAlign: "left" }}>
          <h2>1. 扫描结果</h2>
          {scanResult ? (
            <div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                {scanResult.apps.map((a) => (
                  <div
                    key={a.app_id}
                    style={{
                      border: "1px solid rgba(0,0,0,0.12)",
                      borderRadius: 12,
                      padding: 12,
                      background: "white",
                      color: "#111",
                    }}
                  >
                    <label style={{ display: "flex", gap: 10, alignItems: "center" }}>
                      <input
                        type="checkbox"
                        checked={!!selectedApps[a.app_id]}
                        disabled={!a.installed}
                        onChange={(e) =>
                          setSelectedApps((s) => ({
                            ...s,
                            [a.app_id]: e.currentTarget.checked,
                          }))
                        }
                      />
                      <div style={{ flex: 1 }}>
                        <div style={{ fontWeight: 700 }}>{a.display_name}</div>
                        <div style={{ opacity: 0.75, fontSize: 13 }}>
                          app_id: {a.app_id} | 状态: {a.installed ? "已安装" : "未检测到"}
                        </div>
                      </div>
                    </label>

                    <div style={{ marginTop: 10, opacity: 0.9, fontSize: 13 }}>
                      证据路径: {a.evidence.paths.length} | 凭据: {a.evidence.credentials.length}
                    </div>

                    {a.risk_notes.length > 0 && (
                      <details style={{ marginTop: 8 }}>
                        <summary>风险提示</summary>
                        <ul>
                          {a.risk_notes.map((r, i) => (
                            <li key={i}>{r}</li>
                          ))}
                        </ul>
                      </details>
                    )}

                    <details style={{ marginTop: 8 }}>
                      <summary>查看证据</summary>
                      <div style={{ fontSize: 12, marginTop: 8 }}>
                        {a.evidence.paths.slice(0, 20).map((p) => (
                          <div key={p.path} style={{ padding: "2px 0" }}>
                            [{p.kind}] {p.path}
                          </div>
                        ))}
                        {a.evidence.paths.length > 20 && (
                          <div style={{ opacity: 0.7 }}>
                            还有 {a.evidence.paths.length - 20} 条未展示
                          </div>
                        )}
                        {a.evidence.credentials.map((c, idx) => (
                          <div key={idx} style={{ padding: "2px 0" }}>
                            [cred:{c.store}] {c.summary}
                          </div>
                        ))}
                      </div>
                    </details>
                  </div>
                ))}
              </div>

              <div
                style={{
                  marginTop: 16,
                  display: "flex",
                  gap: 12,
                  alignItems: "center",
                }}
              >
                <label style={{ display: "flex", gap: 8, alignItems: "center" }}>
                  删除模式
                  <select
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
                </label>

                <label style={{ display: "flex", gap: 8, alignItems: "center" }}>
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

                <button
                  onClick={doBuildPlan}
                  disabled={installedApps.length === 0}
                >
                  生成清理计划
                </button>
              </div>
            </div>
          ) : (
            <p>正在扫描...</p>
          )}
        </section>
      )}

      {stage === "plan" && plan && (
        <section style={{ marginTop: 24, textAlign: "left" }}>
          <h2>2. 清理计划</h2>
          {executeError && (
            <div
              style={{
                marginTop: 10,
                padding: 12,
                borderRadius: 12,
                border: "1px solid rgba(255,0,0,0.25)",
                background: "rgba(255,0,0,0.06)",
                color: "#111",
              }}
            >
              <div style={{ fontWeight: 700 }}>执行失败</div>
              <div style={{ marginTop: 6, fontSize: 12, opacity: 0.9 }}>
                {executeError}
              </div>
            </div>
          )}
          <p style={{ opacity: 0.8, fontSize: 13 }}>
            plan_id: {plan.plan_id} | hash: {plan.plan_hash.slice(0, 12)}… | actions: {plan.actions.length}
          </p>

          {plan.risk_notes.length > 0 && (
            <details style={{ marginBottom: 12 }}>
              <summary>风险提示</summary>
              <ul>
                {plan.risk_notes.map((r, i) => (
                  <li key={i}>{r}</li>
                ))}
              </ul>
            </details>
          )}

          <div
            style={{
              border: "1px solid rgba(0,0,0,0.12)",
              borderRadius: 12,
              background: "white",
              color: "#111",
              padding: 12,
            }}
          >
            {plan.actions.map((a, idx) => (
              <label
                key={idx}
                style={{ display: "flex", gap: 10, padding: "6px 0" }}
              >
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
                <div style={{ fontSize: 13 }}>{actionLabel(a)}</div>
              </label>
            ))}
          </div>

          <div style={{ marginTop: 12, display: "flex", gap: 12 }}>
            <button
              onClick={() => {
                setStage("scan");
              }}
            >
              返回扫描
            </button>
            <button onClick={doExecute}>执行（按勾选动作）</button>
          </div>
        </section>
      )}

      {stage === "execute" && (
        <section style={{ marginTop: 24, textAlign: "left" }}>
          <h2>3. 执行中</h2>
          {progress ? (
            <div>
              <div style={{ opacity: 0.85 }}>run_id: {progress.run_id}</div>
              <div style={{ marginTop: 6 }}>
                进度: {progress.action_index + 1}/{progress.total_actions}
              </div>
              <div style={{ marginTop: 10, fontSize: 13 }}>
                当前动作: {actionLabel(progress.action)}
              </div>
            </div>
          ) : (
            <p>等待进度事件...</p>
          )}

          {runId && (
            <button style={{ marginTop: 12 }} onClick={() => loadReport(runId)}>
              刷新报告
            </button>
          )}
        </section>
      )}

      {stage === "report" && report && (
        <section style={{ marginTop: 24, textAlign: "left" }}>
          <h2>4. 报告</h2>
          <p style={{ opacity: 0.85, fontSize: 13 }}>
            run_id: {report.run_id} | actions: {report.results.length}
          </p>

          <div
            style={{
              border: "1px solid rgba(0,0,0,0.12)",
              borderRadius: 12,
              background: "white",
              color: "#111",
              padding: 12,
            }}
          >
            {report.results.map((r, idx) => (
              <div
                key={idx}
                style={{
                  padding: "8px 0",
                  borderBottom: "1px solid rgba(0,0,0,0.06)",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between" }}>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>
                    {r.status.toUpperCase()} ({r.duration_ms}ms)
                  </div>
                  <div style={{ opacity: 0.7, fontSize: 12 }}>#{idx + 1}</div>
                </div>
                <div style={{ fontSize: 13, marginTop: 4 }}>
                  {actionLabel(r.action)}
                </div>
                <div style={{ fontSize: 12, marginTop: 2, opacity: 0.8 }}>
                  {r.message}
                </div>
              </div>
            ))}
          </div>

          <div style={{ marginTop: 12, display: "flex", gap: 12 }}>
            <button
              onClick={() => {
                setStage("scan");
              }}
            >
              返回扫描
            </button>
          </div>
        </section>
      )}

      <footer style={{ marginTop: 24, opacity: 0.6, fontSize: 12 }}>
        删除是高风险操作，默认建议使用回收站/废纸篓模式。
      </footer>
    </main>
  );
}

export default App;
