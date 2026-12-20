import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  api,
  type CmdError,
  type InitInfo,
  type QueueEvent,
  type RunningProgress,
  type ScanProgress,
  type ScanReport,
  type Summary,
  type VideoItem,
} from "./api";
import { fmtEta, fmtSize, t, tCode, type Key } from "./i18n";
import ListStep from "./ListStep";
import ConfirmStep from "./ConfirmStep";
import RunStep, { type FinishedRow } from "./RunStep";

type Step = "pick" | "scanning" | "list" | "confirm" | "run";

const RECENT_KEY = "zmensovac.recent";

function loadRecent(): string[] {
  try {
    const list = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(list) ? list.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function errorText(e: unknown): string {
  const err = e as Partial<CmdError>;
  if (err && typeof err.code === "string") {
    if (err.code === "no_space") {
      const [vol, need, free] = (err.detail ?? "").split("|");
      return t("err_no_space", { vol, need: fmtSize(Number(need)), free: fmtSize(Number(free)) });
    }
    const key = `err_${err.code}`;
    const known = ["err_busy", "err_folder_missing", "err_nothing_selected"];
    if (known.includes(key)) return t(key as Key, { detail: err.detail ?? "" });
    return t("err_generic", { detail: [err.code, err.detail].filter(Boolean).join(": ") });
  }
  return t("err_generic", { detail: String(e) });
}

export default function App() {
  const [init, setInit] = useState<InitInfo | null>(null);
  const [initFailed, setInitFailed] = useState(false);
  const [step, setStep] = useState<Step>("pick");
  const [error, setError] = useState<string | null>(null);
  const [recent, setRecent] = useState<string[]>(loadRecent);
  const [dragging, setDragging] = useState(false);

  const [scanProgress, setScanProgress] = useState<ScanProgress | null>(null);
  const [report, setReport] = useState<ScanReport | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [del, setDel] = useState<Set<string>>(new Set());

  const [jobs, setJobs] = useState<VideoItem[]>([]);
  const [running, setRunning] = useState<RunningProgress[]>([]);
  const [overall, setOverall] = useState({ pct: 0, eta: -1, elapsed: 0, finished: 0 });
  const [finished, setFinished] = useState<FinishedRow[]>([]);
  const [summary, setSummary] = useState<Summary | null>(null);
  const [stopping, setStopping] = useState(false);

  const stepRef = useRef(step);
  stepRef.current = step;

  useEffect(() => {
    api
      .init()
      .then(setInit)
      .catch(() => setInitFailed(true));
  }, []);

  const startScan = useCallback(async (roots: string[]) => {
    if (roots.length === 0) return;
    setError(null);
    setScanProgress(null);
    setStep("scanning");
    try {
      const result = await api.scan(roots);
      if (result.cancelled) {
        setStep("pick");
        return;
      }
      const merged = [...roots, ...loadRecent().filter((r) => !roots.includes(r))].slice(0, 6);
      localStorage.setItem(RECENT_KEY, JSON.stringify(merged));
      setRecent(merged);
      setReport(result);
      setChecked(new Set(result.items.filter((i) => i.checked).map((i) => i.path)));
      setDel(new Set());
      setStep("list");
    } catch (e) {
      setError(errorText(e));
      setStep("pick");
    }
  }, []);

  // priebeh hľadania a kódovania
  useEffect(() => {
    const subs = [
      api.onScanProgress(setScanProgress),
      api.onQueueEvent((e: QueueEvent) => {
        if (e.type === "progress") {
          setRunning(e.running);
          setOverall({ pct: e.overall_pct, eta: e.eta_sec, elapsed: e.elapsed_sec, finished: e.finished });
        } else if (e.type === "job_finished") {
          setRunning((list) => list.filter((r) => r.id !== e.id));
          setFinished((list) => [
            { id: e.id, status: e.status, code: e.code, detail: e.detail, inBytes: e.in_bytes, outBytes: e.out_bytes, deleted: e.deleted },
            ...list,
          ]);
        } else if (e.type === "finished") {
          setRunning([]);
          setSummary(e.summary);
          setStopping(false);
        }
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((off) => off()));
    };
  }, []);

  // pretiahnutie priečinka do okna
  useEffect(() => {
    const sub = getCurrentWebview().onDragDropEvent((event) => {
      if (stepRef.current !== "pick") return;
      const p = event.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        void startScan(p.paths);
      }
    });
    return () => {
      sub.then((off) => off());
    };
  }, [startScan]);

  const pickFolder = async () => {
    const picked = await open({ directory: true, multiple: true });
    if (!picked) return;
    void startScan(Array.isArray(picked) ? picked : [picked]);
  };

  const selected = useMemo(
    () => (report ? report.items.filter((i) => i.offer && checked.has(i.path)) : []),
    [report, checked],
  );

  const startEncoding = async () => {
    setError(null);
    try {
      await api.start(
        selected.map((i) => ({ path: i.path, delete_original: del.has(i.path), duration: i.duration, size: i.size })),
      );
      setJobs(selected);
      setRunning([]);
      setFinished([]);
      setSummary(null);
      setOverall({ pct: 0, eta: -1, elapsed: 0, finished: 0 });
      setStopping(false);
      setStep("run");
    } catch (e) {
      setError(errorText(e));
    }
  };

  const exportLog = async (): Promise<string | null> => {
    const path = await save({ defaultPath: "zmensovac-zaznam.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!path) return null;
    try {
      const rows = await api.exportLog(path, t("logHeader"));
      return t("exported", { n: rows });
    } catch (e) {
      return errorText(e);
    }
  };

  return (
    <div className="app">
      <header className="topbar">
        <strong>{t("appName")}</strong>
        <span className="muted">
          {init
            ? `${t("encoder")}: ${tCode("enc_", init.encoder.kind)} · ${t("parallel", { n: init.parallel })} · ${t("quality", { n: init.quality })}`
            : initFailed
              ? t("ffmpegMissing")
              : t("starting")}
        </span>
      </header>

      {error && (
        <div className="banner error" role="alert">
          {error}
          <button className="link" onClick={() => setError(null)}>
            ×
          </button>
        </div>
      )}

      {step === "pick" && (
        <main className={`pick ${dragging ? "dragging" : ""}`}>
          <h1>{dragging ? t("dropHere") : t("pickTitle")}</h1>
          <button className="primary big" disabled={!init} onClick={pickFolder}>
            {t("pickButton")}
          </button>
          <p className="muted">{t("pickHint")}</p>
          {recent.length > 0 && (
            <section className="recent">
              <h2>{t("recent")}</h2>
              {recent.map((r) => (
                <button key={r} className="link" disabled={!init} onClick={() => void startScan([r])}>
                  {r}
                </button>
              ))}
            </section>
          )}
        </main>
      )}

      {step === "scanning" && (
        <main className="pick">
          <h1>
            {scanProgress?.phase === "analyze"
              ? t("analyzing", { done: scanProgress.done, total: scanProgress.total })
              : t("searching", { n: scanProgress?.done ?? 0 })}
          </h1>
          <progress
            className="wide"
            value={scanProgress?.phase === "analyze" && scanProgress.total > 0 ? scanProgress.done / scanProgress.total : undefined}
          />
          <button onClick={() => void api.cancelScan()}>{t("cancel")}</button>
        </main>
      )}

      {step === "list" && report && (
        <ListStep
          report={report}
          checked={checked}
          del={del}
          setChecked={setChecked}
          setDel={setDel}
          selected={selected}
          onBack={() => setStep("pick")}
          onNext={() => setStep("confirm")}
        />
      )}

      {step === "confirm" && init && (
        <ConfirmStep selected={selected} del={del} onBack={() => setStep("list")} onStart={startEncoding} />
      )}

      {step === "run" && (
        <RunStep
          jobs={jobs}
          running={running}
          finished={finished}
          overallText={t("runOverall", {
            pct: overall.pct.toFixed(1),
            done: overall.finished,
            total: jobs.length,
            elapsed: fmtEta(overall.elapsed),
            eta: fmtEta(overall.eta),
          })}
          overallPct={overall.pct}
          summary={summary}
          stopping={stopping}
          onStop={() => {
            setStopping(true);
            void api.stop();
          }}
          onExport={exportLog}
          onStartOver={() => setStep("pick")}
        />
      )}
    </div>
  );
}
