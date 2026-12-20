import { useState } from "react";
import type { VideoItem } from "./api";
import { fmtEta, fmtNum, fmtSize, t } from "./i18n";

interface Props {
  selected: VideoItem[];
  del: Set<string>;
  onBack: () => void;
  onStart: () => void;
}

export default function ConfirmStep({ selected, del, onBack, onStart }: Props) {
  const [agreed, setAgreed] = useState(false);
  const toDelete = selected.filter((i) => del.has(i.path));
  const size = selected.reduce((s, i) => s + i.size, 0);
  const est = selected.reduce((s, i) => s + i.est_size, 0);
  const duration = selected.reduce((s, i) => s + i.duration, 0);
  const freed = toDelete.reduce((s, i) => s + Math.max(0, i.size - i.est_size), 0);
  const keep = selected.length - toDelete.length;

  return (
    <main className="confirm">
      <h1>{t("confirmTitle")}</h1>
      <dl className="facts">
        <dt>{t("cVideos")}</dt>
        <dd>{fmtNum(selected.length)}</dd>
        <dt>{t("cDuration")}</dt>
        <dd>{fmtEta(duration)}</dd>
        <dt>{t("cSize")}</dt>
        <dd>{fmtSize(size)}</dd>
        <dt>{t("cEst")}</dt>
        <dd>≈ {fmtSize(est)}</dd>
        <dt>{t("cFreed")}</dt>
        <dd>≈ {fmtSize(freed)}</dd>
        {keep > 0 && (
          <>
            <dt>{t("cKeep")}</dt>
            <dd>
              {fmtNum(keep)} <span className="muted">({t("cKeepNote")})</span>
            </dd>
          </>
        )}
      </dl>

      {toDelete.length > 0 && (
        <section className="danger-panel">
          <h2>{t("deleteTitle", { n: fmtNum(toDelete.length) })}</h2>
          <p>{t("deleteText")}</p>
          <label>
            <input type="checkbox" checked={agreed} onChange={(e) => setAgreed(e.target.checked)} /> {t("deleteAgree")}
          </label>
        </section>
      )}

      <footer className="footer">
        <button onClick={onBack}>{t("back")}</button>
        <span className="spacer" />
        <button className="primary" disabled={toDelete.length > 0 && !agreed} onClick={onStart}>
          {t("startButton")}
        </button>
      </footer>
    </main>
  );
}
