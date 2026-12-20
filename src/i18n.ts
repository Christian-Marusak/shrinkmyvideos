const sk = {
  appName: "ShrinkMyVideos",
  tagline: "Zmenši svoj archív videí. Bezpečne.",
  stepPick: "Výber",
  stepList: "Zoznam",
  stepConfirm: "Potvrdenie",
  stepRun: "Priebeh",
  recommended: "odporúčané",
  safeNote: "Originál sa zmaže až po kontrole nového videa – a iba ak o to požiadaš.",
  statFound: "Nájdené videá",
  statSize: "Veľkosť spolu",
  statSelected: "Vybrané",
  statAfter: "Odhad po",
  statSaving: "Odhad úspory",
  starting: "Hľadám grafickú kartu…",
  ffmpegMissing: "Nenašiel sa ffmpeg. Aplikácia bez neho nevie pracovať.",
  noEncoder: "Na tomto počítači nefunguje žiadny enkóder H.265.",
  encoder: "Enkóder",
  enc_hevc_nvenc: "NVIDIA NVENC",
  enc_hevc_amf: "AMD AMF",
  enc_hevc_qsv: "Intel Quick Sync",
  enc_hevc_videotoolbox: "Apple VideoToolbox",
  enc_libx265: "Procesor (x265) – pomalé",
  parallel: "{n} videá naraz",
  quality: "kvalita {n}",

  pickTitle: "Vyber priečinok s videami",
  pickHint: "Alebo sem pretiahni priečinok či celý disk. Videá neopúšťajú počítač.",
  pickButton: "Vybrať priečinok",
  recent: "Naposledy použité",
  dropHere: "Pusti priečinok sem",

  searching: "Hľadám videá… nájdených {n}",
  analyzing: "Analyzujem videá… {done} z {total}",
  cancel: "Zrušiť",
  back: "Späť",
  next: "Pokračovať",

  listSummary: "{count} videí, {size}",
  listSelected: "Vybraných {count}: {size} → odhadom {est}",
  filter: "Filter (názov, priečinok, kodek)",
  selectAll: "Vybrať všetko",
  selectNone: "Zrušiť výber",
  modeLabel: "Originály",
  modeKeep: "Ponechať",
  modeReplace: "Nahradiť",
  modeKeepHint: "Nové video sa uloží vedľa originálu ako názov_HEVC. Nič sa nezmaže.",
  modeReplaceHint: "Nové video dostane názov originálu. Originál sa po kontrole natrvalo zmaže.",
  modeMixedHint: "Zmiešané: originál sa zmaže len pri videách zaškrtnutých v poslednom stĺpci ({n}).",
  colName: "Názov",
  colDir: "Priečinok",
  colSize: "Veľkosť",
  colEst: "Odhad po",
  colDuration: "Dĺžka",
  colRes: "Rozlíšenie",
  colCodec: "Kodek",
  colBits: "Bity",
  colMbps: "Mb/s",
  colDate: "Dátum",
  colNote: "Poznámka",
  colDelete: "Zmazať originál",
  nothingFound: "V tomto priečinku sa nenašli žiadne videá.",
  nothingToOffer: "Žiadne z videí netreba prekódovať.",

  note_unreadable: "nečitateľné",
  note_already_hevc: "už je v HEVC",
  note_already_av1: "už je v AV1",
  note_has_hevc_copy: "už má kópiu _HEVC",
  note_low_bitrate: "pravdepodobne sa nezmenší",
  warn_prores: "ProRes – môže ísť o materiál na strih",
  warn_ten_bit_422: "10-bit 4:2:2 – môže ísť o materiál na strih (V-Log)",

  rec_title: "Upratanie po prerušenom behu",
  rec_restored_original: "Vrátený originál",
  rec_deleted_partial: "Zmazaný nedokončený súbor",
  rec_leftover_original: "Ostal odložený originál – skontroluj nové video a súbor zmaž ručne",
  rec_failed: "Nepodarilo sa upratať",

  confirmTitle: "Súhrn pred štartom",
  cVideos: "Videá",
  cDuration: "Spolu dĺžka",
  cSize: "Veľkosť",
  cEst: "Odhad po prekódovaní",
  cFreed: "Uvoľní sa odhadom",
  cKeep: "Originál ostane pri",
  cKeepNote: "nové videá budú vedľa ako názov_HEVC",
  deleteTitle: "Originály sa natrvalo zmažú: {n}",
  deleteText:
    "Originál sa zmaže až po úspešnej kontrole nového videa. Mazanie ide mimo Koša a nedá sa vrátiť.",
  deleteAgree: "Rozumiem, originály sa natrvalo zmažú",
  startButton: "Spustiť prekódovanie",

  runTitle: "Prekódovanie",
  runOverall: "{pct} % · hotových {done} z {total} · uplynulo {elapsed} · zostáva {eta}",
  saving: "Ukladám…",
  speed: "{x}×",
  stop: "Zastaviť",
  stopping: "Zastavujem…",
  etaCounting: "počítam…",
  finishedList: "Hotové",

  st_ok: "hotovo",
  st_ok_deleted: "hotovo, originál zmazaný",
  st_not_smaller: "ponechaný originál – nezmenšil by sa",
  st_error: "chyba – originál ostal",
  st_skipped: "preskočené",
  st_cancelled: "zrušené",
  code_ffmpeg_failed: "ffmpeg skončil chybou (možno poškodený originál)",
  code_verify_failed: "kontrola nového videa zlyhala (dĺžka alebo kodek nesedí)",
  code_source_missing: "originál počas kódovania zmizol",
  code_target_exists: "cieľový súbor už existuje",
  code_swap_failed: "výmena súborov zlyhala",
  code_unreadable: "video sa nedá prečítať",
  code_missing: "súbor už neexistuje",
  code_already_hevc: "už je v HEVC",

  doneTitle: "Hotovo",
  doneStopped: "Zastavené",
  doneDiskLost: "Disk sa odpojil – kódovanie sa zastavilo. Originály ostali bez zmeny.",
  dSaved: "Úspora",
  dFreed: "Uvoľnené miesto",
  dTime: "Čas",
  dCounts: "prekódovaných {ok} · ponechaných {kept} · chýb {err} · preskočených {skip} · zrušených {canc}",
  exportLog: "Exportovať záznam",
  exported: "Záznam uložený ({n} riadkov)",
  startOver: "Vybrať iný priečinok",
  logHeader: "Stav;Originál;Nové video;Pôvodná veľkosť (MB);Nová veľkosť (MB);Úspora %;Originál zmazaný;Poznámka",

  err_busy: "Práve prebieha iná operácia.",
  err_folder_missing: "Priečinok neexistuje: {detail}",
  err_no_space: "Na disku {vol} nie je dosť miesta na dočasné súbory: treba {need}, voľných je {free}.",
  err_nothing_selected: "Nie je vybrané žiadne video.",
  err_encoder_unavailable: "Tento enkóder na počítači nefunguje: {detail}",
  err_generic: "Chyba: {detail}",
};

type Dict = typeof sk;
export type Key = keyof Dict;

const en: Dict = {
  appName: "ShrinkMyVideos",
  tagline: "Shrink your video archive. Safely.",
  stepPick: "Choose",
  stepList: "Videos",
  stepConfirm: "Confirm",
  stepRun: "Progress",
  recommended: "recommended",
  safeNote: "An original is deleted only after the new video is verified – and only if you ask for it.",
  statFound: "Videos found",
  statSize: "Total size",
  statSelected: "Selected",
  statAfter: "Est. after",
  statSaving: "Est. saving",
  starting: "Looking for a graphics card…",
  ffmpegMissing: "ffmpeg was not found. The app cannot work without it.",
  noEncoder: "No H.265 encoder works on this computer.",
  encoder: "Encoder",
  enc_hevc_nvenc: "NVIDIA NVENC",
  enc_hevc_amf: "AMD AMF",
  enc_hevc_qsv: "Intel Quick Sync",
  enc_hevc_videotoolbox: "Apple VideoToolbox",
  enc_libx265: "Processor (x265) – slow",
  parallel: "{n} videos at once",
  quality: "quality {n}",

  pickTitle: "Choose a folder with videos",
  pickHint: "Or drop a folder or a whole drive here. Videos never leave your computer.",
  pickButton: "Choose folder",
  recent: "Recently used",
  dropHere: "Drop the folder here",

  searching: "Looking for videos… {n} found",
  analyzing: "Analysing videos… {done} of {total}",
  cancel: "Cancel",
  back: "Back",
  next: "Continue",

  listSummary: "{count} videos, {size}",
  listSelected: "{count} selected: {size} → about {est}",
  filter: "Filter (name, folder, codec)",
  selectAll: "Select all",
  selectNone: "Clear selection",
  modeLabel: "Originals",
  modeKeep: "Keep",
  modeReplace: "Replace",
  modeKeepHint: "The new video is saved next to the original as name_HEVC. Nothing is deleted.",
  modeReplaceHint: "The new video takes the original's name. The original is permanently deleted after the check.",
  modeMixedHint: "Mixed: the original is deleted only for videos ticked in the last column ({n}).",
  colName: "Name",
  colDir: "Folder",
  colSize: "Size",
  colEst: "Est. after",
  colDuration: "Length",
  colRes: "Resolution",
  colCodec: "Codec",
  colBits: "Bits",
  colMbps: "Mb/s",
  colDate: "Date",
  colNote: "Note",
  colDelete: "Delete original",
  nothingFound: "No videos were found in this folder.",
  nothingToOffer: "None of the videos need re-encoding.",

  note_unreadable: "unreadable",
  note_already_hevc: "already HEVC",
  note_already_av1: "already AV1",
  note_has_hevc_copy: "already has an _HEVC copy",
  note_low_bitrate: "probably will not shrink",
  warn_prores: "ProRes – may be editing material",
  warn_ten_bit_422: "10-bit 4:2:2 – may be editing material (V-Log)",

  rec_title: "Clean-up after an interrupted run",
  rec_restored_original: "Original restored",
  rec_deleted_partial: "Unfinished file deleted",
  rec_leftover_original: "A set-aside original remains – check the new video and delete the file yourself",
  rec_failed: "Could not clean up",

  confirmTitle: "Summary before start",
  cVideos: "Videos",
  cDuration: "Total length",
  cSize: "Size",
  cEst: "Estimate after encoding",
  cFreed: "Estimated space freed",
  cKeep: "Original stays for",
  cKeepNote: "new videos will sit next to them as name_HEVC",
  deleteTitle: "Originals will be permanently deleted: {n}",
  deleteText:
    "An original is deleted only after the new video passes its check. Deletion bypasses the Recycle Bin (Trash on a Mac) and cannot be undone.",
  deleteAgree: "I understand, the originals will be permanently deleted",
  startButton: "Start encoding",

  runTitle: "Encoding",
  runOverall: "{pct} % · {done} of {total} done · elapsed {elapsed} · remaining {eta}",
  saving: "Saving…",
  speed: "{x}×",
  stop: "Stop",
  stopping: "Stopping…",
  etaCounting: "calculating…",
  finishedList: "Finished",

  st_ok: "done",
  st_ok_deleted: "done, original deleted",
  st_not_smaller: "original kept – it would not shrink",
  st_error: "error – original kept",
  st_skipped: "skipped",
  st_cancelled: "cancelled",
  code_ffmpeg_failed: "ffmpeg failed (the original may be damaged)",
  code_verify_failed: "the new video failed its check (length or codec mismatch)",
  code_source_missing: "the original disappeared during encoding",
  code_target_exists: "the target file already exists",
  code_swap_failed: "swapping the files failed",
  code_unreadable: "the video cannot be read",
  code_missing: "the file no longer exists",
  code_already_hevc: "already HEVC",

  doneTitle: "Done",
  doneStopped: "Stopped",
  doneDiskLost: "The drive was disconnected – encoding stopped. Originals are unchanged.",
  dSaved: "Saved",
  dFreed: "Space freed",
  dTime: "Time",
  dCounts: "{ok} encoded · {kept} kept · {err} errors · {skip} skipped · {canc} cancelled",
  exportLog: "Export log",
  exported: "Log saved ({n} rows)",
  startOver: "Choose another folder",
  logHeader: "Status;Original;New video;Original size (MB);New size (MB);Saved %;Original deleted;Note",

  err_busy: "Another operation is in progress.",
  err_folder_missing: "Folder does not exist: {detail}",
  err_no_space: "Drive {vol} does not have enough space for temporary files: {need} needed, {free} free.",
  err_nothing_selected: "No video is selected.",
  err_encoder_unavailable: "This encoder does not work on this computer: {detail}",
  err_generic: "Error: {detail}",
};

/** Language follows the system: Slovak (and Czech) → SK, otherwise EN. */
export const lang: "sk" | "en" = /^(sk|cs)/i.test(navigator.language) ? "sk" : "en";
const dict: Dict = lang === "sk" ? sk : en;

export function t(key: Key, vars?: Record<string, string | number>): string {
  let text: string = dict[key];
  if (vars) for (const [k, v] of Object.entries(vars)) text = text.replace(`{${k}}`, String(v));
  return text;
}

/** Translates a code from the core (note, status, error); an unknown code is shown as it came. */
export function tCode(prefix: string, code: string | null | undefined): string {
  if (!code) return "";
  const key = `${prefix}${code}`;
  return key in dict ? dict[key as Key] : code;
}

const num = (digits: number) =>
  new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits });

export function fmtSize(bytes: number): string {
  const GB = 1024 ** 3;
  if (bytes >= 1024 * GB) return `${num(2).format(bytes / (1024 * GB))} TB`;
  if (bytes >= GB) return `${num(1).format(bytes / GB)} GB`;
  return `${num(0).format(bytes / 1024 ** 2)} MB`;
}

export function fmtNum(value: number, digits = 0): string {
  return num(digits).format(value);
}

/** Video length: 1:05 or 1:02:03 */
export function fmtClock(sec: number): string {
  const s = Math.round(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s % 60)}` : `${m}:${pad(s % 60)}`;
}

/** Remaining time in words: 2 h 5 min */
export function fmtEta(sec: number): string {
  if (sec < 0) return t("etaCounting");
  const s = Math.round(sec);
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d > 0) return `${d} d ${h} h`;
  if (h > 0) return `${h} h ${m} min`;
  if (m > 0) return `${m} min ${s % 60} s`;
  return `${s} s`;
}

export function fmtDate(ms: number): string {
  return new Intl.DateTimeFormat(lang, { dateStyle: "medium" }).format(new Date(ms));
}
