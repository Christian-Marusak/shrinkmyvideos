import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type EncoderKind = "hevc_videotoolbox" | "hevc_nvenc" | "hevc_amf" | "hevc_qsv" | "libx265";

export interface EncoderOption {
  kind: EncoderKind;
  gpu: boolean;
  /** how many videos this encoder handles at once on this computer */
  parallel: number;
}

export interface InitInfo {
  /** encoders that work on this computer, recommended first */
  encoders: EncoderOption[];
  quality: number;
}

export interface VideoItem {
  path: string;
  rel: string;
  name: string;
  dir: string;
  size: number;
  modified_ms: number;
  duration: number;
  width: number;
  height: number;
  codec: string;
  pix_fmt: string;
  ten_bit: boolean;
  mbps: number;
  est_size: number;
  note: string | null;
  warning: string | null;
  offer: boolean;
  checked: boolean;
}

export interface RecoveryAction {
  kind: "restored_original" | "deleted_partial" | "leftover_original" | "failed";
  path: string;
}

export interface ScanReport {
  items: VideoItem[];
  recovery: RecoveryAction[];
  stats: { from_cache: number; probed: number };
  cancelled: boolean;
}

export interface ScanProgress {
  phase: "search" | "analyze";
  done: number;
  total: number;
}

export interface RunningProgress {
  id: number;
  pct: number;
  speed: number;
  eta_sec: number;
  saving: boolean;
}

export interface Summary {
  total: number;
  ok: number;
  not_smaller: number;
  errors: number;
  skipped: number;
  cancelled: number;
  in_bytes: number;
  out_bytes: number;
  freed_bytes: number;
  elapsed_sec: number;
  stopped: boolean;
  disk_lost: boolean;
}

export type JobStatus = "ok" | "not_smaller" | "error" | "skipped" | "cancelled";

export type QueueEvent =
  | { type: "job_started"; id: number; path: string }
  | {
      type: "progress";
      overall_pct: number;
      eta_sec: number;
      elapsed_sec: number;
      finished: number;
      total: number;
      running: RunningProgress[];
    }
  | {
      type: "job_finished";
      id: number;
      path: string;
      output: string;
      status: JobStatus;
      code: string;
      detail: string;
      in_bytes: number;
      out_bytes: number;
      deleted: boolean;
    }
  | { type: "finished"; summary: Summary };

export interface CmdError {
  code: string;
  detail: string;
}

export interface JobReq {
  path: string;
  delete_original: boolean;
  duration: number;
  size: number;
}

export const api = {
  init: () => invoke<InitInfo>("init"),
  scan: (roots: string[]) => invoke<ScanReport>("scan", { roots }),
  cancelScan: () => invoke<void>("cancel_scan"),
  start: (jobs: JobReq[], encoder: EncoderKind) => invoke<void>("start", { jobs, encoder }),
  stop: () => invoke<void>("stop"),
  exportLog: (path: string, header: string) => invoke<number>("export_log", { path, header }),
  onScanProgress: (fn: (p: ScanProgress) => void): Promise<UnlistenFn> =>
    listen<ScanProgress>("scan-progress", (e) => fn(e.payload)),
  onQueueEvent: (fn: (e: QueueEvent) => void): Promise<UnlistenFn> =>
    listen<QueueEvent>("queue-event", (e) => fn(e.payload)),
};
