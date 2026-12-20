import { useState } from "react";
import type { JobStatus, RunningProgress, Summary, VideoItem } from "./api";
import { fmtEta, fmtNum, fmtSize, t, tCode } from "./i18n";

export interface FinishedRow {
  id: number;
  status: JobStatus;
  code: string;
  detail: string;
  inBytes: number;
  outBytes: number;
  deleted: boolean;
}

interface Props {
  jobs: VideoItem[];
  running: RunningProgress[];
  finished: FinishedRow[];
  overallText: string;
  overallPct: number;
  summary: Summary | null;
  stopping: boolean;
  onStop: () => void;
  onExport: () => Promise<string | null>;
  onStartOver: () => void;
}

function statusText(row: FinishedRow): string {
  if (row.status === "ok") return row.deleted ? t("st_ok_deleted") : t("st_ok");
  const base = tCode("st_", row.status);
  const why = tCode("code_", row.code);
  return why ? `${base}: ${why}` : base;
}

export default function RunStep(p: Props) {
  const [exportMsg, setExportMsg] = useState<string | null>(null);
  const s = p.summary;
  const savedPct = s && s.in_bytes > 0 ? 100 - (100 * s.out_bytes) / s.in_bytes : 0;

  return (
    <main className="page">
      <div className="page-body">
        {s ? (
          <section className="hero">
            <h1>{s.disk_lost || s.stopped ? t("doneStopped") : t("doneTitle")}</h1>
            {s.disk_lost && <p className="banner error">{t("doneDiskLost")}</p>}
            <div className="stats">
              <div className="stat accent">
                <span>{t("dSaved")}</span>
                <strong>{s.in_bytes > 0 ? `−${fmtNum(savedPct)} %` : "—"}</strong>
                <small>{s.in_bytes > 0 ? `${fmtSize(s.in_bytes)} → ${fmtSize(s.out_bytes)}` : ""}</small>
              </div>
              <div className="stat">
                <span>{t("dFreed")}</span>
                <strong>{fmtSize(s.freed_bytes)}</strong>
              </div>
              <div className="stat">
                <span>{t("dTime")}</span>
                <strong>{fmtEta(s.elapsed_sec)}</strong>
              </div>
            </div>
            <p className="muted">
              {t("dCounts", { ok: s.ok, kept: s.not_smaller, err: s.errors, skip: s.skipped, canc: s.cancelled })}
            </p>
            <div className="actions">
              <button onClick={async () => setExportMsg(await p.onExport())}>{t("exportLog")}</button>
              <button className="primary" onClick={p.onStartOver}>
                {t("startOver")}
              </button>
              {exportMsg && <span className="muted">{exportMsg}</span>}
            </div>
          </section>
        ) : (
          <section>
            <div className="run-head">
              <div>
                <h1>{t("runTitle")}</h1>
                <p className="muted">{p.overallText}</p>
              </div>
              <button className="danger-btn" disabled={p.stopping} onClick={p.onStop}>
                {p.stopping ? t("stopping") : t("stop")}
              </button>
            </div>
            <div className="bar large">
              <div className="fill" style={{ width: `${p.overallPct}%` }} />
            </div>
            <ul className="jobs">
              {p.running.map((r) => (
                <li key={r.id} className="card job">
                  <span className="job-name" title={p.jobs[r.id]?.path}>
                    {p.jobs[r.id]?.name}
                  </span>
                  <div className={`bar ${r.saving ? "busy" : ""}`}>
                    <div className="fill" style={{ width: r.saving ? undefined : `${r.pct}%` }} />
                  </div>
                  <span className="job-state">
                    {r.saving
                      ? t("saving")
                      : `${r.pct} % · ${t("speed", { x: fmtNum(r.speed, 2) })} · ${fmtEta(r.eta_sec)}`}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}

        {p.finished.length > 0 && (
          <section className="finished">
            <h2>
              {t("finishedList")} ({p.finished.length}/{p.jobs.length})
            </h2>
            <ul className="card">
              {p.finished.map((row) => (
                <li key={row.id} className={`st-${row.status}`}>
                  <span className="job-name" title={p.jobs[row.id]?.path}>
                    {p.jobs[row.id]?.name}
                  </span>
                  <span className="job-size">
                    {row.status === "ok" || row.status === "not_smaller"
                      ? `${fmtSize(row.inBytes)} → ${fmtSize(row.outBytes)}`
                      : ""}
                  </span>
                  <span className="job-state" title={row.detail}>
                    <i className="pill">{statusText(row)}</i>
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </main>
  );
}
