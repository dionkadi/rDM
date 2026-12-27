// Preview data for `npm run dev` (no Tauri runtime). Kept out of the
// production paths: only App and the add action branch into this module
// when the backend probe fails.
import type { Download, HistoryEntry } from "./types";
import { downloads } from "./stores/downloads";
import { filenameFromUrl } from "./utils/formatters";

function mkDownload(
  o: Partial<Download> & {
    id: string;
    filename: string;
    url: string;
    totalSize: number;
    downloaded: number;
    status: Download["status"];
  },
): Download {
  return {
    savePath: "",
    contentType: null,
    category: null,
    chunks: [],
    speedLimit: null,
    proxy: null,
    checksum: null,
    error: null,
    createdAt: new Date().toISOString(),
    finishedAt: null,
    canResume: true,
    priority: 1,
    sortKey: 0,
    ...o,
  } as Download;
}

export function makeDemoDownload(
  url: string,
  category: string | null,
  speedLimit: number | null = null,
  filename?: string | null,
  checksum?: { algorithm: string; expected: string } | null,
): Download {
  const total = Math.round((0.2 + Math.random() * 3.8) * 1e9);
  return mkDownload({
    id: "demo-" + Date.now().toString(36) + Math.random().toString(36).slice(2, 5),
    filename: filename || filenameFromUrl(url),
    url,
    totalSize: total,
    downloaded: 0,
    status: "downloading",
    category,
    speedLimit,
    checksum: checksum ?? null,
  });
}

export function seedDemo(): Download[] {
  const base = "https://cdn.example.com/";
  const now = Date.now();
  return [
    mkDownload({
      id: "d1",
      filename: "ubuntu-24.04.2-desktop-amd64.iso",
      url: base + "ubuntu-24.04.2-desktop-amd64.iso",
      savePath: "/home/demo/Downloads/ubuntu-24.04.2-desktop-amd64.iso",
      totalSize: 4.7e9,
      downloaded: 2.9e9,
      status: "downloading",
      chunks: [
        { index: 0, start: 0, end: 1_174_999_999, downloaded: 1_174_999_999 },
        { index: 1, start: 1_175_000_000, end: 2_349_999_999, downloaded: 2_349_999_999 },
        { index: 2, start: 2_350_000_000, end: 3_524_999_999, downloaded: 1_960_000_000 },
        { index: 3, start: 3_525_000_000, end: 4_699_999_999, downloaded: 610_000_000 },
      ],
    }),
    mkDownload({
      id: "d2",
      filename: "keynote-2026-4k.mp4",
      url: base + "keynote-2026-4k.m3u8",
      savePath: "/home/demo/Downloads/keynote-2026-4k.mp4",
      totalSize: 1.6e9,
      downloaded: 9.8e8,
      status: "downloading",
      media: "hls",
      segmentProgress: { total: 240, done: 147, active: 3 },
    }),
    mkDownload({
      id: "d3",
      filename: "design-systems-handbook.pdf",
      url: base + "design-systems-handbook.pdf",
      savePath: "/home/demo/Downloads/design-systems-handbook.pdf",
      totalSize: 18.4e6,
      downloaded: 18.4e6,
      status: "completed",
      finishedAt: new Date(now - 1000 * 60 * 18).toISOString(),
    }),
    mkDownload({
      id: "d4",
      filename: "node-v22.14.0-linux-x64.tar.xz",
      url: base + "node-v22.14.0-linux-x64.tar.xz",
      savePath: "/home/demo/Downloads/node-v22.14.0-linux-x64.tar.xz",
      totalSize: 29.7e6,
      downloaded: 29.7e6,
      status: "completed",
      finishedAt: new Date(now - 1000 * 60 * 54).toISOString(),
    }),
    mkDownload({
      id: "d5",
      filename: "field-recordings-flac.zip",
      url: base + "field-recordings-flac.zip",
      savePath: "/home/demo/Downloads/field-recordings-flac.zip",
      totalSize: 612e6,
      downloaded: 124e6,
      status: "paused",
    }),
    mkDownload({
      id: "d6",
      filename: "blender-4.4.1-linux-x64.tar.xz",
      url: base + "blender-4.4.1-linux-x64.tar.xz",
      savePath: "/home/demo/Downloads/blender-4.4.1-linux-x64.tar.xz",
      totalSize: 357e6,
      downloaded: 0,
      status: "queued",
    }),
    mkDownload({
      id: "d7",
      filename: "windows-11-driver-pack.iso",
      url: base + "windows-11-driver-pack.iso",
      savePath: "/home/demo/Downloads/windows-11-driver-pack.iso",
      totalSize: 5.4e9,
      downloaded: 1.1e9,
      status: "error",
      error: "Connection reset by peer",
    }),
  ];
}

/** Preview-mode history: the same archive shape the engine returns. */
export function seedHistory(): HistoryEntry[] {
  const now = Date.now();
  const at = (minutesAgo: number) => new Date(now - minutesAgo * 60_000).toISOString();
  return [
    {
      id: 4,
      downloadId: "demo-h1",
      url: "https://cdn.example.com/ubuntu-24.04.2-desktop-amd64.iso",
      filename: "ubuntu-24.04.2-desktop-amd64.iso",
      size: 5_800_000_000,
      finishedAt: at(42),
      category: null,
      checksumOk: true,
    },
    {
      id: 3,
      downloadId: "demo-h2",
      url: "https://cdn.example.com/design-assets.zip",
      filename: "design-assets.zip",
      size: 184_000_000,
      finishedAt: at(210),
      category: null,
      checksumOk: null,
    },
    {
      id: 2,
      downloadId: "demo-h3",
      url: "https://cdn.example.com/podcast-episode-12.mp3",
      filename: "podcast-episode-12.mp3",
      size: 48_200_000,
      finishedAt: at(1_460),
      category: "audio",
      checksumOk: null,
    },
    {
      id: 1,
      downloadId: "demo-h4",
      url: "https://cdn.example.com/report-2026.pdf",
      filename: "report-2026.pdf",
      size: 2_300_000,
      finishedAt: at(2_820),
      category: "document",
      checksumOk: false,
    },
  ];
}

export function startDemoSimulation(): () => void {
  const timer = setInterval(() => {
    downloads.update((list) =>
      list.map((d) => {
        if (d.status !== "downloading" && d.status !== "connecting") return d;
        const bytesPerTick = (1.4 + Math.random() * 5.6) * 1024 * 1024;
        let next = d.downloaded + bytesPerTick;
        let status: Download["status"] = d.status;
        if (d.totalSize && next >= d.totalSize) {
          next = d.totalSize;
          status = "completed";
        }
        const nextRow: Download = { ...d, downloaded: next, status };
        if (nextRow.segmentProgress && nextRow.totalSize) {
          const sp = nextRow.segmentProgress;
          const done = Math.min(sp.total, Math.floor((next / nextRow.totalSize) * sp.total));
          nextRow.segmentProgress = { ...sp, done, active: done >= sp.total ? 0 : sp.active };
        }
        if (status === "completed") {
          nextRow.finishedAt = new Date().toISOString();
          nextRow.segmentProgress = nextRow.segmentProgress
            ? { ...nextRow.segmentProgress, done: nextRow.segmentProgress.total, active: 0 }
            : null;
        }
        return nextRow;
      }),
    );
  }, 700);
  return () => clearInterval(timer);
}
