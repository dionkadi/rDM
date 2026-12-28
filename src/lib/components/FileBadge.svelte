<script lang="ts">
  import Icon from "./Icon.svelte";
  import { extOf } from "../utils/formatters";

  export let filename: string = "";
  export let url: string = "";
  export let size: number = 44;

  type Kind = "video" | "audio" | "archive" | "document" | "image" | "binary" | "other";

  const VIDEO = ["mp4", "mkv", "webm", "mov", "avi", "flv", "m3u8", "ts", "m4v"];
  const AUDIO = ["mp3", "wav", "flac", "ogg", "aac", "m4a", "opus"];
  const ARCHIVE = ["zip", "rar", "7z", "gz", "tar", "tgz", "bz2", "xz", "zst"];
  const DOCUMENT = ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "epub"];
  const IMAGE = ["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "heic", "avif"];
  const BINARY = ["exe", "msi", "appimage", "deb", "rpm", "apk", "iso", "img", "dmg"];

  function kindFor(ext: string): Kind {
    if (VIDEO.includes(ext)) return "video";
    if (AUDIO.includes(ext)) return "audio";
    if (ARCHIVE.includes(ext)) return "archive";
    if (DOCUMENT.includes(ext)) return "document";
    if (IMAGE.includes(ext)) return "image";
    if (BINARY.includes(ext)) return "binary";
    return "other";
  }

  const ICONS: Record<Kind, string> = {
    video: "film",
    audio: "music",
    archive: "archive",
    document: "file-text",
    image: "image",
    binary: "package",
    other: "file",
  };

  const HUES: Record<Kind, string> = {
    video: "var(--cat-video)",
    audio: "var(--cat-audio)",
    archive: "var(--cat-archive)",
    document: "var(--cat-document)",
    image: "var(--cat-image)",
    binary: "var(--cat-binary)",
    other: "var(--cat-other)",
  };

  $: ext = extOf(filename || url);
  $: kind = kindFor(ext);
  $: hue = HUES[kind];
  $: icon = ICONS[kind];
</script>

<span
  class="badge"
  style:--hue={hue}
  style:--size={`${size}px`}
  title={ext ? `.${ext}` : undefined}
  aria-hidden="true"
>
  <span class="glow"></span>
  <span class="glyph"><Icon name={icon} size={Math.round(size * 0.46)} stroke={1.7} /></span>
</span>

<style>
  .badge {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: var(--size);
    height: var(--size);
    border-radius: calc(var(--size) * 0.31);
    border: 1px solid var(--glass-border);
    background: var(--glass-sheen), var(--control-bg);
    color: var(--hue);
    overflow: hidden;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.32),
      inset 0 -1px 0 rgba(0, 0, 0, 0.16),
      0 8px 20px -14px rgba(0, 0, 0, 0.5);
  }

  .glow {
    position: absolute;
    inset: -35%;
    background: radial-gradient(circle at 34% 24%, var(--hue), transparent 64%);
    opacity: 0.36;
    pointer-events: none;
  }

  .badge::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: linear-gradient(
      145deg,
      rgba(255, 255, 255, 0.34) 0%,
      transparent 36%,
      transparent 68%,
      rgba(255, 255, 255, 0.08) 100%
    );
    pointer-events: none;
  }

  .glyph {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
  }
</style>
