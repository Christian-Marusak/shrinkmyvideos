import { useEffect, useMemo, useRef, useState } from "react";
import type { ScanReport, VideoItem } from "./api";
import { fmtClock, fmtDate, fmtNum, fmtSize, t, tCode, type Key } from "./i18n";

const ROW = 30;

type SortKey = "name" | "dir" | "size" | "est_size" | "duration" | "res" | "codec" | "bits" | "mbps" | "modified_ms" | "note";

const COLUMNS: { key: SortKey; label: Key; num?: boolean }[] = [
  { key: "name", label: "colName" },
  { key: "dir", label: "colDir" },
  { key: "size", label: "colSize", num: true },
  { key: "est_size", label: "colEst", num: true },
  { key: "duration", label: "colDuration", num: true },
  { key: "res", label: "colRes" },
  { key: "codec", label: "colCodec" },
  { key: "bits", label: "colBits" },
  { key: "mbps", label: "colMbps", num: true },
  { key: "modified_ms", label: "colDate" },
  { key: "note", label: "colNote" },
];

function sortValue(item: VideoItem, key: SortKey): string | number {
  switch (key) {
    case "res":
      return item.width * item.height;
    case "bits":
      return item.ten_bit ? 10 : 8;
    case "note":
      return item.note ?? item.warning ?? "";
    default:
      return item[key];
  }
}

function noteText(item: VideoItem): string {
  return [tCode("note_", item.note), tCode("warn_", item.warning)].filter(Boolean).join(" · ");
}

interface Props {
  report: ScanReport;
  checked: Set<string>;
  del: Set<string>;
  setChecked: (s: Set<string>) => void;
  setDel: (s: Set<string>) => void;
  selected: VideoItem[];
  onBack: () => void;
  onNext: () => void;
}

export default function ListStep({ report, checked, del, setChecked, setDel, selected, onBack, onNext }: Props) {
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState<{ key: SortKey; asc: boolean }>({ key: "size", asc: false });
  const [scrollTop, setScrollTop] = useState(0);
  const [viewH, setViewH] = useState(400);
  const body = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = body.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setViewH(el.clientHeight));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const rows = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    const list = needle
      ? report.items.filter((i) => i.rel.toLowerCase().includes(needle) || i.codec.toLowerCase().includes(needle))
      : [...report.items];
    const dir = sort.asc ? 1 : -1;
    list.sort((a, b) => {
      const x = sortValue(a, sort.key);
      const y = sortValue(b, sort.key);
      if (typeof x === "number" && typeof y === "number") return (x - y) * dir;
      return String(x).localeCompare(String(y)) * dir;
    });
    return list;
  }, [report.items, filter, sort]);

  const totalSize = useMemo(() => report.items.reduce((s, i) => s + i.size, 0), [report.items]);
  const selSize = selected.reduce((s, i) => s + i.size, 0);
  const selEst = selected.reduce((s, i) => s + i.est_size, 0);
  const offered = rows.filter((i) => i.offer);

  const toggle = (set: Set<string>, path: string, on: boolean) => {
    const next = new Set(set);
    if (on) next.add(path);
    else next.delete(path);
    return next;
  };

  // what happens to the originals: derived from the per-video ticks, so the switch and the column never disagree
  const delCount = selected.filter((i) => del.has(i.path)).length;
  const mode: "keep" | "replace" | "mixed" =
    delCount === 0 ? "keep" : delCount === selected.length ? "replace" : "mixed";

  const setAll = (on: boolean) => {
    const next = new Set(checked);
    const nextDel = new Set(del);
    for (const i of offered) {
      if (on) {
        next.add(i.path);
        // in "replace" mode newly selected videos follow the switch
        if (mode === "replace") nextDel.add(i.path);
      } else next.delete(i.path);
    }
    setChecked(next);
    if (on && mode === "replace") setDel(nextDel);
  };

  const setOne = (path: string, on: boolean) => {
    setChecked(toggle(checked, path, on));
    if (on && mode === "replace") setDel(toggle(del, path, true));
  };

  const setMode = (replace: boolean) => {
    const next = new Set(del);
    for (const i of selected) {
      if (replace) next.add(i.path);
      else next.delete(i.path);
    }
    setDel(next);
  };

  const first = Math.max(0, Math.floor(scrollTop / ROW) - 8);
  const last = Math.min(rows.length, Math.ceil((scrollTop + viewH) / ROW) + 8);
  const anyOffer = report.items.some((i) => i.offer);

  return (
    <main className="list">
      <div className="stats in-list">
        <div className="stat">
          <span>{t("statFound")}</span>
          <strong>{fmtNum(report.items.length)}</strong>
        </div>
        <div className="stat">
          <span>{t("statSize")}</span>
          <strong>{fmtSize(totalSize)}</strong>
        </div>
        <div className="stat">
          <span>{t("statSelected")}</span>
          <strong>{fmtNum(selected.length)}</strong>
          <small>{fmtSize(selSize)}</small>
        </div>
        <div className="stat">
          <span>{t("statAfter")}</span>
          <strong>≈ {fmtSize(selEst)}</strong>
        </div>
        <div className="stat accent">
          <span>{t("statSaving")}</span>
          <strong>{selSize > 0 ? `−${fmtNum(100 - (100 * selEst) / selSize)} %` : "—"}</strong>
          <small>{selSize > 0 ? `≈ ${fmtSize(selSize - selEst)}` : ""}</small>
        </div>
      </div>

      <div className="toolbar">
        <div className="muted">
          {report.items.length === 0 ? t("nothingFound") : !anyOffer ? t("nothingToOffer") : ""}
        </div>
        <input
          type="search"
          placeholder={t("filter")}
          value={filter}
          onChange={(e) => {
            setFilter(e.target.value);
            body.current?.scrollTo({ top: 0 });
          }}
        />
      </div>

      {report.recovery.length > 0 && (
        <details className="banner" open={report.recovery.some((a) => a.kind === "leftover_original" || a.kind === "failed")}>
          <summary>
            {t("rec_title")} ({report.recovery.length})
          </summary>
          <ul>
            {report.recovery.map((a) => (
              <li key={a.kind + a.path}>
                {tCode("rec_", a.kind)}: <code>{a.path}</code>
              </li>
            ))}
          </ul>
        </details>
      )}

      <div className="actions">
        <button onClick={() => setAll(true)} disabled={offered.length === 0}>
          {t("selectAll")}
        </button>
        <button onClick={() => setAll(false)} disabled={selected.length === 0}>
          {t("selectNone")}
        </button>
        <span className="spacer" />
        <span className={`mode-hint ${mode === "keep" ? "" : "danger"}`}>
          {mode === "keep"
            ? t("modeKeepHint")
            : mode === "replace"
              ? t("modeReplaceHint")
              : t("modeMixedHint", { n: fmtNum(delCount) })}
        </span>
        <div className="segmented" role="group" aria-label={t("modeLabel")}>
          <span className="seg-label">{t("modeLabel")}</span>
          <button
            className={mode === "keep" ? "on" : ""}
            aria-pressed={mode === "keep"}
            disabled={selected.length === 0}
            onClick={() => setMode(false)}
          >
            {t("modeKeep")}
          </button>
          <button
            className={mode === "replace" ? "on danger" : ""}
            aria-pressed={mode === "replace"}
            disabled={selected.length === 0}
            onClick={() => setMode(true)}
          >
            {t("modeReplace")}
          </button>
        </div>
      </div>

      <div className="table">
        <div className="row head">
          <span />
          {COLUMNS.map((c) => (
            <button
              key={c.key}
              className={`cell th ${c.num ? "num" : ""}`}
              onClick={() => setSort((s) => ({ key: c.key, asc: s.key === c.key ? !s.asc : !c.num }))}
            >
              {t(c.label)}
              {sort.key === c.key ? (sort.asc ? " ▲" : " ▼") : ""}
            </button>
          ))}
          <span className="cell th">{t("colDelete")}</span>
        </div>
        <div className="tbody" ref={body} onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}>
          <div style={{ height: rows.length * ROW, position: "relative" }}>
            {rows.slice(first, last).map((item, k) => {
              const isChecked = item.offer && checked.has(item.path);
              return (
                <div
                  key={item.path}
                  className={`row ${item.offer ? "" : "off"} ${item.warning ? "warn" : ""}`}
                  style={{ position: "absolute", top: (first + k) * ROW, height: ROW }}
                >
                  <span className="cell">
                    <input
                      type="checkbox"
                      disabled={!item.offer}
                      checked={isChecked}
                      onChange={(e) => setOne(item.path, e.target.checked)}
                      aria-label={item.name}
                    />
                  </span>
                  <span className="cell" title={item.path}>
                    {item.name}
                  </span>
                  <span className="cell muted" title={item.dir}>
                    {item.dir}
                  </span>
                  <span className="cell num">{fmtSize(item.size)}</span>
                  <span className="cell num">{item.offer ? fmtSize(item.est_size) : ""}</span>
                  <span className="cell num">{item.duration > 0 ? fmtClock(item.duration) : ""}</span>
                  <span className="cell">{item.width > 0 ? `${item.width}×${item.height}` : ""}</span>
                  <span className="cell">{item.codec}</span>
                  <span className="cell">{item.codec ? (item.ten_bit ? "10" : "8") : ""}</span>
                  <span className="cell num">{item.mbps > 0 ? fmtNum(item.mbps) : ""}</span>
                  <span className="cell">{fmtDate(item.modified_ms)}</span>
                  <span className="cell note" title={noteText(item)}>
                    {noteText(item) && <i className="pill">{noteText(item)}</i>}
                  </span>
                  <span className="cell">
                    {isChecked && (
                      <input
                        type="checkbox"
                        className="danger"
                        checked={del.has(item.path)}
                        onChange={(e) => setDel(toggle(del, item.path, e.target.checked))}
                        aria-label={`${t("colDelete")}: ${item.name}`}
                      />
                    )}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      </div>

      <footer className="footer">
        <button onClick={onBack}>{t("back")}</button>
        <span className="spacer" />
        <button className="primary" disabled={selected.length === 0} onClick={onNext}>
          {t("next")}
        </button>
      </footer>
    </main>
  );
}
