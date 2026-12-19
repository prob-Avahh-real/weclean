import { useEffect, useMemo, useState } from "react";
import { api, formatBytes } from "./api";
import type {
  CleanConfig,
  CleanPlan,
  CleanResult,
  HistoryEntry,
  ScanReport,
} from "./types";

type Tab = "overview" | "clean" | "policy" | "schedule" | "history";

const WEEKDAYS = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

const defaultConfig: CleanConfig = {
  retention_days: 7,
  min_cache_mb: null,
  min_free_disk_gb: null,
  whitelist_app_ids: [],
  custom_paths: [],
  delete_mode: "trash",
  schedule: { weekday: 3, hour: 10, minute: 0, enabled: false },
};

export default function App() {
  const [tab, setTab] = useState<Tab>("overview");
  const [config, setConfig] = useState<CleanConfig>(defaultConfig);
  const [report, setReport] = useState<ScanReport | null>(null);
  const [plan, setPlan] = useState<CleanPlan | null>(null);
  const [result, setResult] = useState<CleanResult | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [status, setStatus] = useState("准备就绪");
  const [busy, setBusy] = useState(false);
  const [platform, setPlatform] = useState("macos");
  const [whitelistText, setWhitelistText] = useState("");
  const [customText, setCustomText] = useState("");
  const [schedulePreview, setSchedulePreview] = useState("");

  const maxCategory = useMemo(() => {
    if (!report) return 1;
    return Math.max(1, ...report.categories.map((c) => c.total_bytes));
  }, [report]);

  async function refreshHistory() {
    const log = await api.getHistory();
    setHistory(log.entries);
  }

  async function boot() {
    const runtime = await api.getRuntime();
    setPlatform(runtime.platform);
    setConfig(runtime.config);
    setWhitelistText(runtime.config.whitelist_app_ids.join("\n"));
    setCustomText(runtime.config.custom_paths.join("\n"));
    await refreshHistory();
  }

  useEffect(() => {
    boot().catch((err: unknown) => setStatus(String(err)));
  }, []);

  async function runScan() {
    setBusy(true);
    setStatus("正在扫描微信缓存…");
    try {
      const next = await api.scan();
      setReport(next);
      setStatus(`扫描完成，可清理 ${formatBytes(next.deletable_bytes)}`);
      setTab("overview");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function runPreview() {
    setBusy(true);
    setStatus("正在生成 dry-run 预览…");
    try {
      const next = await api.preview();
      setPlan(next);
      setReport(next.scan);
      setResult(null);
      setStatus(`预览完成：${next.files_planned} 个文件，${formatBytes(next.bytes_planned)}`);
      setTab("clean");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function runClean() {
    if (!plan) {
      await runPreview();
      return;
    }
    const confirmed = window.confirm(
      config.delete_mode === "permanent"
        ? "将永久删除预览中的缓存文件。聊天数据库与用户文件仍受保护。是否继续？"
        : "将把预览中的缓存移入回收站。聊天数据库与用户文件仍受保护。是否继续？",
    );
    if (!confirmed) return;
    setBusy(true);
    setStatus("正在清理…");
    try {
      const next = await api.apply(false);
      setResult(next);
      setStatus(
        next.errors.length
          ? `清理完成，但有 ${next.errors.length} 项失败`
          : `已释放 ${formatBytes(next.bytes_freed)}`,
      );
      await refreshHistory();
      const scanned = await api.scan();
      setReport(scanned);
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function persistConfig(next: CleanConfig) {
    setBusy(true);
    try {
      const saved = await api.saveConfig(next);
      setConfig(saved);
      setStatus("策略已保存");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function savePolicy() {
    const next: CleanConfig = {
      ...config,
      whitelist_app_ids: whitelistText
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean),
      custom_paths: customText
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean),
    };
    await persistConfig(next);
  }

  async function exportSchedule() {
    setBusy(true);
    try {
      await persistConfig(config);
      const exported = await api.exportSchedule(
        platform === "windows" ? "windows" : "macos",
      );
      setSchedulePreview(`${exported.filename}\n\n${exported.contents}\n\n${exported.install_hint}`);
      setStatus("已生成每周计划任务配置");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="logo">清</div>
          <div>
            <strong>WeClean</strong>
            <p>微信桌面端智能清理</p>
          </div>
        </div>
        <nav>
          {(
            [
              ["overview", "概览"],
              ["clean", "清理"],
              ["policy", "保留策略"],
              ["schedule", "每周计划"],
              ["history", "清理历史"],
            ] as [Tab, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              className={tab === id ? "nav active" : "nav"}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </nav>
        <div className="side-foot">
          <span>默认移入回收站</span>
          <span>聊天记录永不删除</span>
        </div>
      </aside>

      <main className="main">
        <header className="topbar">
          <div>
            <h1>
              {tab === "overview" && "磁盘占用概览"}
              {tab === "clean" && "预览与清理"}
              {tab === "policy" && "智能保留策略"}
              {tab === "schedule" && "每周自动清理"}
              {tab === "history" && "清理历史"}
            </h1>
            <p>{status}</p>
          </div>
          <div className="actions">
            <button disabled={busy} onClick={runScan}>
              扫描
            </button>
            <button disabled={busy} onClick={runPreview}>
              预览清理
            </button>
            <button className="primary" disabled={busy} onClick={runClean}>
              一键清理
            </button>
          </div>
        </header>

        {tab === "overview" && (
          <section className="panel">
            <div className="stats">
              <article>
                <span>可清理</span>
                <strong>{formatBytes(report?.deletable_bytes ?? 0)}</strong>
              </article>
              <article>
                <span>保留期内</span>
                <strong>{formatBytes(report?.retained_bytes ?? 0)}</strong>
              </article>
              <article>
                <span>白名单</span>
                <strong>{formatBytes(report?.whitelist_bytes ?? 0)}</strong>
              </article>
              <article>
                <span>磁盘剩余</span>
                <strong>{formatBytes(report?.disk.free_bytes ?? 0)}</strong>
              </article>
            </div>
            <div className="bars">
              {(report?.categories ?? []).map((cat) => (
                <div key={cat.category} className="bar-row">
                  <div className="bar-label">
                    <span>{cat.label}</span>
                    <em>
                      {formatBytes(cat.deletable_bytes)} / {formatBytes(cat.total_bytes)}
                    </em>
                  </div>
                  <div className="bar-track">
                    <div
                      className="bar-fill"
                      style={{ width: `${(cat.total_bytes / maxCategory) * 100}%` }}
                    />
                    <div
                      className="bar-fill deletable"
                      style={{ width: `${(cat.deletable_bytes / maxCategory) * 100}%` }}
                    />
                  </div>
                </div>
              ))}
            </div>
            <p className="hint">
              {report?.threshold.reason ?? "点击“扫描”查看微信小程序缓存、日志与临时文件占用。"}
            </p>
            <ul className="roots">
              {(report?.discovery.roots ?? []).map((root) => (
                <li key={root.path}>
                  <b>{root.exists ? "已发现" : "未找到"}</b>
                  <span>{root.label}</span>
                  <code>{root.path}</code>
                </li>
              ))}
            </ul>
          </section>
        )}

        {tab === "clean" && (
          <section className="panel">
            <div className="stats">
              <article>
                <span>计划文件</span>
                <strong>{plan?.files_planned ?? 0}</strong>
              </article>
              <article>
                <span>计划释放</span>
                <strong>{formatBytes(plan?.bytes_planned ?? 0)}</strong>
              </article>
              <article>
                <span>受保护跳过</span>
                <strong>{plan?.skipped_protected ?? 0}</strong>
              </article>
              <article>
                <span>删除方式</span>
                <strong>{config.delete_mode === "permanent" ? "永久删除" : "回收站"}</strong>
              </article>
            </div>
            {result && (
              <p className="hint">
                上次执行：删除 {result.files_deleted} 个文件，释放 {formatBytes(result.bytes_freed)}
              </p>
            )}
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>分类</th>
                    <th>路径</th>
                    <th>大小</th>
                  </tr>
                </thead>
                <tbody>
                  {(plan?.items ?? []).slice(0, 80).map((item) => (
                    <tr key={item.path}>
                      <td>{item.root_label}</td>
                      <td>
                        <code>{item.path}</code>
                      </td>
                      <td>{formatBytes(item.bytes)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {!plan && <p className="hint">请先执行“预览清理”。默认不会删除任何文件。</p>}
            </div>
          </section>
        )}

        {tab === "policy" && (
          <section className="panel form">
            <label>
              小程序保留天数
              <input
                type="number"
                min={0}
                value={config.retention_days}
                onChange={(e) =>
                  setConfig({ ...config, retention_days: Number(e.target.value) })
                }
              />
            </label>
            <label>
              缓存超过多少 MB 才清理（留空表示不限制）
              <input
                type="number"
                min={0}
                value={config.min_cache_mb ?? ""}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    min_cache_mb: e.target.value === "" ? null : Number(e.target.value),
                  })
                }
              />
            </label>
            <label>
              磁盘剩余低于多少 GB 才清理（留空表示不限制）
              <input
                type="number"
                min={0}
                step={0.1}
                value={config.min_free_disk_gb ?? ""}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    min_free_disk_gb: e.target.value === "" ? null : Number(e.target.value),
                  })
                }
              />
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={config.delete_mode === "permanent"}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    delete_mode: e.target.checked ? "permanent" : "trash",
                  })
                }
              />
              启用永久删除（默认关闭，推荐使用回收站）
            </label>
            <label>
              小程序白名单 AppID（每行一个）
              <textarea
                rows={4}
                value={whitelistText}
                onChange={(e) => setWhitelistText(e.target.value)}
              />
            </label>
            <label>
              自定义清理路径（每行一个，仍受聊天数据库保护）
              <textarea
                rows={4}
                value={customText}
                onChange={(e) => setCustomText(e.target.value)}
              />
            </label>
            <button className="primary" disabled={busy} onClick={savePolicy}>
              保存策略
            </button>
            <p className="hint">
              保护名单写死在核心库中：Msg/、MSG*.db、*.db、*.sqlite、登录配置与用户保存文件永远不会被删除。
            </p>
          </section>
        )}

        {tab === "schedule" && (
          <section className="panel form">
            <label className="check">
              <input
                type="checkbox"
                checked={config.schedule.enabled}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    schedule: { ...config.schedule, enabled: e.target.checked },
                  })
                }
              />
              启用每周计划
            </label>
            <label>
              星期
              <select
                value={config.schedule.weekday}
                onChange={(e) =>
                  setConfig({
                    ...config,
                    schedule: { ...config.schedule, weekday: Number(e.target.value) },
                  })
                }
              >
                {WEEKDAYS.map((label, idx) => (
                  <option key={label} value={idx}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
            <label>
              时间
              <div className="time-row">
                <input
                  type="number"
                  min={0}
                  max={23}
                  value={config.schedule.hour}
                  onChange={(e) =>
                    setConfig({
                      ...config,
                      schedule: { ...config.schedule, hour: Number(e.target.value) },
                    })
                  }
                />
                <span>:</span>
                <input
                  type="number"
                  min={0}
                  max={59}
                  value={config.schedule.minute}
                  onChange={(e) =>
                    setConfig({
                      ...config,
                      schedule: { ...config.schedule, minute: Number(e.target.value) },
                    })
                  }
                />
              </div>
            </label>
            <p className="hint">
              例如每周三 10:00。导出后可安装为 macOS launchd 或 Windows 任务计划。计划任务会调用
              `weclean clean --apply`。
            </p>
            <button className="primary" disabled={busy} onClick={exportSchedule}>
              导出计划任务
            </button>
            {schedulePreview && <pre className="preview">{schedulePreview}</pre>}
          </section>
        )}

        {tab === "history" && (
          <section className="panel">
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>时间</th>
                    <th>类型</th>
                    <th>计划</th>
                    <th>释放</th>
                    <th>文件</th>
                  </tr>
                </thead>
                <tbody>
                  {history.map((entry) => (
                    <tr key={entry.id}>
                      <td>{new Date(entry.timestamp).toLocaleString("zh-CN")}</td>
                      <td>{entry.dry_run ? "预览" : "执行"}</td>
                      <td>{formatBytes(entry.bytes_planned)}</td>
                      <td>{formatBytes(entry.bytes_freed)}</td>
                      <td>
                        {entry.files_deleted}/{entry.files_planned}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {history.length === 0 && <p className="hint">还没有清理记录。</p>}
            </div>
          </section>
        )}
      </main>
    </div>
  );
}
