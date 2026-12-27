import type { DownloadStatus } from "../types";

export const STATUS_LABELS: Record<DownloadStatus, string> = {
  downloading: "Downloading",
  connecting: "Connecting",
  paused: "Paused",
  completed: "Completed",
  error: "Failed",
  canceled: "Canceled",
  queued: "Queued",
  scheduled: "Scheduled",
};

export type StatusTone = "active" | "success" | "warning" | "danger" | "info" | "neutral";

export function statusTone(status: DownloadStatus): StatusTone {
  switch (status) {
    case "downloading":
    case "connecting":
      return "active";
    case "completed":
      return "success";
    case "queued":
    case "scheduled":
      return "warning";
    case "error":
      return "danger";
    case "paused":
    case "canceled":
      return "neutral";
    default:
      return "info";
  }
}

export function isActiveStatus(status: DownloadStatus): boolean {
  return status === "downloading" || status === "connecting";
}

export function isWaitingStatus(status: DownloadStatus): boolean {
  return status === "queued" || status === "scheduled";
}

export function canPause(status: DownloadStatus): boolean {
  return isActiveStatus(status) || isWaitingStatus(status);
}

export function canResume(status: DownloadStatus): boolean {
  return status === "paused" || status === "error" || status === "canceled";
}
