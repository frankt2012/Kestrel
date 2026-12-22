import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Bounds,
  DownloadEntry,
  DownloadsPayload,
  GovernorStatus,
  IconMode,
  NotificationPolicy,
  Service,
  ServiceInput,
  ServiceUrlEvent,
  Settings,
  Snapshot,
  UaPreset,
  UnreadPayload,
  UpdateInfo,
  UpdateProgress,
} from "./types";
import {
  FERDIUM_TEMPLATES,
  POPULAR_TEMPLATE_IDS,
  type Template,
} from "./ferdiumTemplates";

/* -------------------------------------------------------------------------- */
/* Small helpers                                                              */
/* -------------------------------------------------------------------------- */

const $ = <T extends HTMLElement = HTMLElement>(selector: string): T => {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`Missing element: ${selector}`);
  return el;
};

const byId = <T extends HTMLElement = HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Missing element: #${id}`);
  return el as T;
};

const nextFrame = (): Promise<void> =>
  new Promise((resolve) => requestAnimationFrame(() => resolve()));

const esc = (value: string): string =>
  value.replace(
    /[&<>"']/g,
    (char) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char] ??
      char,
  );

const hostOf = (url: string): string => {
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
};

const initialOf = (name: string): string =>
  Array.from(name.trim())[0]?.toUpperCase() ?? "?";

/* -------------------------------------------------------------------------- */
/* Platform                                                                   */
/* -------------------------------------------------------------------------- */

let currentPlatform = "macos";
let isWindows = false;
let platformPrepared = false;

const modPrefix = (): string => (isWindows ? "Ctrl+" : "⌘");
const altName = (): string => (isWindows ? "Alt" : "Option");
const revealLabel = (): string => (isWindows ? "Show in Explorer" : "Show in Finder");
const webviewBrand = (): string => (isWindows ? "WebView2" : "WebKit");

const replaceShortcutTokens = (value: string): string =>
  value
    .replace(/⌘/g, "Ctrl+")
    .replace(/⇧/g, "Shift+")
    .replace(/Option\+/g, "Alt+");

function walkShortcutTokens(root: Node): void {
  if (root.nodeType === Node.TEXT_NODE) {
    const text = root.nodeValue ?? "";
    const next = replaceShortcutTokens(text);
    if (next !== text) root.nodeValue = next;
    return;
  }
  if (root.nodeType !== Node.ELEMENT_NODE) return;
  const element = root as Element;
  if (element.tagName === "SCRIPT" || element.tagName === "STYLE" || element.tagName === "TEXTAREA") {
    return;
  }
  for (const attr of ["title", "aria-label", "placeholder"]) {
    const value = element.getAttribute(attr);
    if (!value) continue;
    const next = replaceShortcutTokens(value);
    if (next !== value) element.setAttribute(attr, next);
  }
  for (const child of Array.from(element.childNodes)) walkShortcutTokens(child);
}

function applyWindowsCopy(): void {
  walkShortcutTokens(document.body);
  for (const element of Array.from(document.querySelectorAll<HTMLElement>("[data-win-text]"))) {
    const text = element.dataset.winText;
    if (text !== undefined) element.textContent = text;
  }
  for (const element of Array.from(
    document.querySelectorAll<HTMLElement>("[data-win-placeholder]"),
  )) {
    const placeholder = element.dataset.winPlaceholder;
    if (placeholder !== undefined) element.setAttribute("placeholder", placeholder);
  }
  const googleButton = document.getElementById("google-use-safari");
  if (googleButton) googleButton.textContent = "Use Chrome (Windows)";
  const noticeFixButton = document.getElementById("notice-fix");
  if (noticeFixButton) noticeFixButton.textContent = "Switch to Chrome (Windows)";
  const bluePreset = ACCENT_PRESETS.find((preset) => preset.id === "blue");
  if (bluePreset) bluePreset.name = "Blue";
  document.documentElement.classList.add("platform-windows");
  document.documentElement.classList.remove("platform-macos");
}

function applyPlatform(platform: string): void {
  if (platformPrepared && platform === currentPlatform) return;
  currentPlatform = platform;
  isWindows = platform === "windows";
  platformPrepared = true;
  if (isWindows) {
    applyWindowsCopy();
  } else {
    document.documentElement.classList.remove("platform-windows");
    document.documentElement.classList.toggle("platform-macos", platform === "macos");
  }
}

const hueOf = (seed: string): number => {
  let hash = 0;
  for (const char of seed) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return hash % 360;
};

const errorMessage = (error: unknown): string => {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
};

const minutesToTime = (minutes: number): string => {
  const safe = Math.min(1439, Math.max(0, Math.round(minutes)));
  return `${String(Math.floor(safe / 60)).padStart(2, "0")}:${String(safe % 60).padStart(2, "0")}`;
};

const timeToMinutes = (value: string, fallback: number): number => {
  const match = /^(\d{1,2}):(\d{2})$/.exec(value);
  if (!match) return fallback;
  const hours = Number(match[1]);
  const minutes = Number(match[2]);
  if (hours > 23 || minutes > 59) return fallback;
  return hours * 60 + minutes;
};

/* -------------------------------------------------------------------------- */
/* Icons and templates                                                        */
/* -------------------------------------------------------------------------- */

const ICONS = {
  edit: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>`,
  trash: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M19 6l-1 14H6L5 6"/><path d="M10 11v6M14 11v6"/></svg>`,
  sleep: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20.4 14.4A8 8 0 0 1 9.6 3.6 8 8 0 1 0 20.4 14.4Z"/></svg>`,
  wake: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1"/><circle cx="12" cy="12" r="4"/></svg>`,
  muted: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H3v6h3l5 4V5Z"/><path d="m16 9 5 6M21 9l-5 6"/></svg>`,
  grip: `<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="9" cy="6" r="1.5"/><circle cx="15" cy="6" r="1.5"/><circle cx="9" cy="12" r="1.5"/><circle cx="15" cy="12" r="1.5"/><circle cx="9" cy="18" r="1.5"/><circle cx="15" cy="18" r="1.5"/></svg>`,
  workspace: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>`,
  crash: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z"/><path d="M12 9v4M12 17h.01"/></svg>`,
  reload: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>`,
};

const QUICK_ICONS = {
  dnd: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20.4 14.4A8 8 0 0 1 9.6 3.6 8 8 0 1 0 20.4 14.4Z"/></svg>`,
  hibernate: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M10 9v6M14 9v6"/></svg>`,
  settings: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 8.86a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 8.96 4.6 1.7 1.7 0 0 0 9.99 3.04V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87 1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.09A1.7 1.7 0 0 0 19.4 15Z"/></svg>`,
  workspace: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>`,
  updates: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>`,
  add: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>`,
  sidebar: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/></svg>`,
  memory: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20a8 8 0 1 0-8-8"/><path d="M12 12 8 8"/><path d="M4 12H2"/></svg>`,
  downloads: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M4 19h16"/></svg>`,
};

interface AccentPreset {
  id: string;
  name: string;
  accent: string;
  strong: string;
  hover: string;
  rgb: string;
}

const ACCENT_PRESETS: AccentPreset[] = [
  { id: "blue", name: "macOS Blue", accent: "#0a84ff", strong: "#409cff", hover: "#66b1ff", rgb: "10, 132, 255" },
  { id: "sky", name: "Light Blue", accent: "#5ac8fa", strong: "#7ad8ff", hover: "#93e2ff", rgb: "90, 200, 250" },
  { id: "teal", name: "Teal", accent: "#64d2ff", strong: "#8ce0ff", hover: "#a6e8ff", rgb: "100, 210, 255" },
  { id: "mint", name: "Mint", accent: "#63e6be", strong: "#8af0d0", hover: "#a6f5de", rgb: "99, 230, 190" },
  { id: "green", name: "Green", accent: "#30d158", strong: "#5be37a", hover: "#7aea94", rgb: "48, 209, 88" },
  { id: "amber", name: "Amber", accent: "#ffb340", strong: "#ffc76b", hover: "#ffd28a", rgb: "255, 179, 64" },
  { id: "rose", name: "Rose", accent: "#ff6482", strong: "#ff8aa1", hover: "#ffa6b8", rgb: "255, 100, 130" },
  { id: "violet", name: "Violet", accent: "#7d8cff", strong: "#9aa5ff", hover: "#b0baff", rgb: "125, 140, 255" },
];

/* -------------------------------------------------------------------------- */
/* State                                                                      */
/* -------------------------------------------------------------------------- */

let state: Snapshot = {
  services: [],
  workspaces: [],
  activeWorkspaceId: null,
  ui: { sidebarWidth: 260, sidebarCollapsed: true, recentServiceIds: [] },
  settings: {
    autoHibernate: true,
    idleSeconds: 1800,
    fullBleed: false,
    hibernateOnStartup: true,
    suspendInBackground: false,
    showDockBadge: true,
    launchAtLogin: false,
    globalDnd: false,
    accentPreset: "blue",
    maxLoadedInactive: 2,
    memoryGuardEnabled: true,
    hibernateActiveUnderPressure: false,
    periodicIntervalSeconds: 600,
    periodicWindowSeconds: 45,
    periodicJitterSeconds: 120,
    dndEnabled: false,
    dndStartMinutes: 1320,
    dndEndMinutes: 420,
  },
  activeServiceId: null,
  activeUrl: null,
  sleepingServiceIds: [],
  loadedServiceIds: [],
  crashedServiceIds: [],
  unread: {},
  icons: {},
  error: null,
  platform: "macos",
};

let editingId: string | null = null;
let pendingDeleteId: string | null = null;
let pendingWorkspaceDeleteId: string | null = null;
let pendingWorkspaceRenameId: string | null = null;
let settingsAccentBefore: string | null = null;
let settingsAccentSelected: string | null = null;
let pendingUpdate: UpdateInfo | null = null;
let pendingGoogleFixId: string | null = null;
let menuServiceId: string | null = null;
let iconServiceId: string | null = null;
let selectedIconMode: IconMode = "auto";
let pendingIconFile: { base64: string; name: string; preview: string } | null = null;
let memoryPollTimer: number | undefined;
let booted = false;
let quickSwitchItems: string[] = [];
let quickSwitchSelected = 0;
let downloads: DownloadEntry[] = [];
const unseenDownloadIds = new Set<string>();
let lastBoundsKey = "";
let boundsFrame = 0;
let loadingId: string | null = null;
let loadingTimer: number | undefined;
let copiedTimer: number | undefined;
let dragId: string | null = null;
let dropTargetId: string | null = null;
let dropAfter = false;
let dragCandidate: HTMLElement | null = null;
let dragStartX = 0;
let dragStartY = 0;
let dragOffsetX = 0;
let dragOffsetY = 0;
let dragLastClientY = 0;
let dragGhost: HTMLElement | null = null;
let dragScrollFrame = 0;
let suppressServiceClickUntil = 0;
let dragOverlayHidden = false;

interface WorkspaceDragState {
  kind: "workspace" | "service";
  id: string;
  fromWorkspaceId: string;
  source: HTMLElement;
  startX: number;
  startY: number;
  offsetX: number;
  offsetY: number;
  ghost: HTMLElement | null;
  targetId: string | null;
  after: boolean;
}

let workspaceDrag: WorkspaceDragState | null = null;

/* -------------------------------------------------------------------------- */
/* DOM references                                                             */
/* -------------------------------------------------------------------------- */

const app = byId("app");
const topbar = $(".topbar");
const content = byId("content");
const serviceList = byId("service-list");
const serviceDialog = byId<HTMLDialogElement>("service-dialog");
const serviceForm = byId<HTMLFormElement>("service-form");
const serviceDialogTitle = byId("service-dialog-title");
const serviceDialogSubtitle = byId("service-dialog-subtitle");
const serviceName = byId<HTMLInputElement>("service-name");
const serviceUrl = byId<HTMLInputElement>("service-url");
const googleHelp = byId("google-help");
const googleUseSafari = byId<HTMLButtonElement>("google-use-safari");
const serviceHibernate = byId<HTMLInputElement>("service-hibernate");
const serviceKeepLoaded = byId<HTMLInputElement>("service-keep-loaded");
const servicePolicy = byId<HTMLSelectElement>("service-policy");
const servicePolicyHelp = byId("service-policy-help");
const serviceWorkspace = byId<HTMLSelectElement>("service-workspace");
const serviceHideToolbar = byId<HTMLInputElement>("service-hide-toolbar");
const serviceOpenLinks = byId<HTMLInputElement>("service-open-links");
const serviceMuted = byId<HTMLInputElement>("service-muted");
const serviceShowDotBadge = byId<HTMLInputElement>("service-show-dot-badge");
const serviceBadgeSelector = byId<HTMLInputElement>("service-badge-selector");
const serviceBadgeScript = byId<HTMLTextAreaElement>("service-badge-script");
const serviceCssEnabled = byId<HTMLInputElement>("service-css-enabled");
const serviceCss = byId<HTMLTextAreaElement>("service-css");
const serviceJsEnabled = byId<HTMLInputElement>("service-js-enabled");
const serviceJs = byId<HTMLTextAreaElement>("service-js");
const codeDetails = byId<HTMLDetailsElement>("code-details");
const controlsDetails = byId<HTMLDetailsElement>("controls-details");
const serviceZoom = byId<HTMLSelectElement>("service-zoom");
const serviceSpellcheck = byId<HTMLInputElement>("service-spellcheck");
const serviceProxy = byId<HTMLInputElement>("service-proxy");
const serviceClearData = byId<HTMLButtonElement>("service-clear-data");
const badgeDetails = byId<HTMLDetailsElement>("badge-details");
const serviceLastUrl = byId("service-last-url");
const customUaWrap = byId("custom-ua-wrap");
const customUa = byId<HTMLTextAreaElement>("custom-ua");
const templateWrap = byId("template-wrap");
const templateList = byId("template-list");
const emptyTemplates = byId("empty-templates");
const templateSearch = byId<HTMLInputElement>("template-search");
const templateCount = byId("template-count");
const templateUrlHelp = byId("template-url-help");
const formError = byId("form-error");
const serviceSave = byId<HTMLButtonElement>("service-save");
const confirmDialog = byId<HTMLDialogElement>("confirm-dialog");
const confirmText = byId("confirm-text");
const confirmTitle = byId("confirm-title");
const confirmSubtitle = byId("confirm-subtitle");
const confirmRemove = byId<HTMLButtonElement>("confirm-remove");
const workspaceRenameDialog = byId<HTMLDialogElement>("workspace-rename-dialog");
const workspaceRenameName = byId<HTMLInputElement>("workspace-rename-name");
const workspaceRenameSave = byId<HTMLButtonElement>("workspace-rename-save");
const errorDialog = byId<HTMLDialogElement>("error-dialog");
const errorTitle = byId("error-title");
const errorSubtitle = byId("error-subtitle");
const errorText = byId("error-text");
const noticeExternal = byId<HTMLButtonElement>("notice-external");
const noticeFix = byId<HTMLButtonElement>("notice-fix");
const urlPill = byId("url-pill");
const urlCopyButton = byId<HTMLButtonElement>("url-copy");
const urlText = byId("url-text");
const copyButton = byId<HTMLButtonElement>("copy-url");
const bootOverlay = byId("boot");

const sleepingState = byId("sleeping-state");
const sleepingTitle = byId("sleeping-title");
const sleepingText = byId("sleeping-text");
const wakeActive = byId<HTMLButtonElement>("wake-active");
const crashState = byId("crash-state");
const crashTitle = byId("crash-title");
const crashText = byId("crash-text");
const reloadCrashed = byId<HTMLButtonElement>("reload-crashed");
const openCrashedBrowser = byId<HTMLButtonElement>("open-crashed-browser");

const serviceMenu = byId("service-menu");
const menuSleepLabel = byId("menu-sleep-label");
const menuMuteLabel = byId("menu-mute-label");
const menuToolbarLabel = byId("menu-toolbar-label");
const serviceMenuWorkspaces = byId("service-menu-workspaces");
const serviceMenuWorkspaceList = byId("service-menu-workspace-list");

const openSettings = byId<HTMLButtonElement>("open-settings");
const openMemory = byId<HTMLButtonElement>("open-memory");
const openWorkspaces = byId<HTMLButtonElement>("open-workspaces");
const workspaceCurrent = byId("workspace-current");
const workspacesDialog = byId<HTMLDialogElement>("workspaces-dialog");
const workspaceList = byId("workspace-list");
const workspaceNameInput = byId<HTMLInputElement>("workspace-name");
const workspaceCreate = byId<HTMLButtonElement>("workspace-create");
const downloadsDialog = byId<HTMLDialogElement>("downloads-dialog");
const downloadList = byId("download-list");
const downloadBadge = byId("download-badge");
const openDownloads = byId<HTMLButtonElement>("open-downloads");
const openDownloadsFolder = byId<HTMLButtonElement>("open-downloads-folder");
const settingsDialog = byId<HTMLDialogElement>("settings-dialog");
const settingsForm = byId<HTMLFormElement>("settings-form");
const accentPresets = byId("accent-presets");
const accentName = byId("accent-name");
const settingAutoHibernate = byId<HTMLInputElement>("setting-auto-hibernate");
const settingIdleSeconds = byId<HTMLSelectElement>("setting-idle-seconds");
const settingHibernateStartup = byId<HTMLInputElement>("setting-hibernate-startup");
const settingFullBleed = byId<HTMLInputElement>("setting-full-bleed");
const settingMaxLoaded = byId<HTMLInputElement>("setting-max-loaded");
const settingMemoryGuard = byId<HTMLInputElement>("setting-memory-guard");
const settingActivePressure = byId<HTMLInputElement>("setting-active-pressure");
const settingSuspendBackground = byId<HTMLInputElement>("setting-suspend-background");
const settingPeriodicMinutes = byId<HTMLInputElement>("setting-periodic-minutes");
const settingPeriodicWindow = byId<HTMLInputElement>("setting-periodic-window");
const settingDockBadge = byId<HTMLInputElement>("setting-dock-badge");
const settingDndEnabled = byId<HTMLInputElement>("setting-dnd-enabled");
const settingDndStart = byId<HTMLInputElement>("setting-dnd-start");
const settingDndEnd = byId<HTMLInputElement>("setting-dnd-end");
const settingLaunchLogin = byId<HTMLInputElement>("setting-launch-login");
const settingGlobalDnd = byId<HTMLInputElement>("setting-global-dnd");
const exportConfigButton = byId<HTMLButtonElement>("export-config");
const importConfigButton = byId<HTMLButtonElement>("import-config");
const copyDiagnosticsButton = byId<HTMLButtonElement>("copy-diagnostics");
const openConfigFolderButton = byId<HTMLButtonElement>("open-config-folder");
const configTransferStatus = byId("config-transfer-status");
const diagnosticsStatus = byId("diagnostics-status");
const updateDialog = byId<HTMLDialogElement>("update-dialog");
const updateSummary = byId("update-summary");
const updateNotes = byId("update-notes");
const updateStatus = byId("update-status");
const installUpdateButton = byId<HTMLButtonElement>("install-update");
const checkUpdatesButton = byId<HTMLButtonElement>("check-updates");
const updateCheckStatus = byId("update-check-status");
const appVersion = byId("app-version");
const settingsSave = byId<HTMLButtonElement>("settings-save");
const hibernateInactiveButton = byId<HTMLButtonElement>("hibernate-inactive-now");
const hibernateStatus = byId("hibernate-status");

const iconDialog = byId<HTMLDialogElement>("icon-dialog");
const iconForm = byId<HTMLFormElement>("icon-form");
const iconPreview = byId("icon-preview");
const iconServiceName = byId("icon-service-name");
const iconModeLabel = byId("icon-mode-label");
const iconModeGrid = byId("icon-mode-grid");
const iconUrlWrap = byId("icon-url-wrap");
const iconUrl = byId<HTMLInputElement>("icon-url");
const iconFileWrap = byId("icon-file-wrap");
const iconFileInput = byId<HTMLInputElement>("icon-file");
const iconFileButton = byId<HTMLButtonElement>("icon-file-button");
const iconFileName = byId("icon-file-name");
const iconError = byId("icon-error");
const iconSave = byId<HTMLButtonElement>("icon-save");

const memoryDialog = byId<HTMLDialogElement>("memory-dialog");
const memoryAvailable = byId("memory-available");
const memoryAvailableDetail = byId("memory-available-detail");
const memoryLevel = byId("memory-level");
const memoryLevelDetail = byId("memory-level-detail");
const memoryLoaded = byId("memory-loaded");
const memorySleeping = byId("memory-sleeping");
const memoryLastAction = byId("memory-last-action");
const memoryList = byId("memory-list");
const memorySleepInactive = byId<HTMLButtonElement>("memory-sleep-inactive");

const quickSwitchDialog = byId<HTMLDialogElement>("quick-switch");
const quickSwitchInput = byId<HTMLInputElement>("quick-switch-input");
const quickSwitchList = byId("quick-switch-list");

const DIALOGS = [
  serviceDialog,
  confirmDialog,
  errorDialog,
  settingsDialog,
  iconDialog,
  workspacesDialog,
  workspaceRenameDialog,
  downloadsDialog,
  updateDialog,
  memoryDialog,
  quickSwitchDialog,
];

/**
 * Google refuses account sign-in from embedded WKWebViews by policy, and a
 * User-Agent override cannot reliably defeat that. We surface it clearly
 * instead of letting users type credentials into a page Google will reject.
 */
const GOOGLE_ACCOUNT_HOSTS = [
  "mail.google.com",
  "drive.google.com",
  "docs.google.com",
  "calendar.google.com",
  "photos.google.com",
  "accounts.google.com",
  "myaccount.google.com",
];

const googleNoticeShown = new Set<string>();

/* -------------------------------------------------------------------------- */
/* Rendering                                                                  */
/* -------------------------------------------------------------------------- */

const SIDEBAR_RAIL_WIDTH = 56;
const FULL_BLEED_RAIL_WIDTH = 92;

function syncToolbar(): void {
  const active = state.services.find(
    (service) => service.id === state.activeServiceId,
  );
  app.classList.toggle("toolbar-hidden", active?.hideToolbar ?? false);
}

function syncFullBleed(): void {
  app.classList.toggle("full-bleed", state.settings.fullBleed);
}

function syncTopDragStrip(): void {
  // Full-bleed + hidden top bar lets the native service view fill the window
  // to the top edge; a native transparent strip handles window dragging there.
  void invoke("set_drag_strip", { active: immersionActive() }).catch((error) => {
    console.warn("Could not update the top drag strip", error);
  });
}

function immersionActive(): boolean {
  const active = state.services.find(
    (service) => service.id === state.activeServiceId,
  );
  return state.settings.fullBleed && Boolean(active?.hideToolbar);
}

function syncSidebarWidth(): void {
  const railWidth = immersionActive()
    ? FULL_BLEED_RAIL_WIDTH
    : SIDEBAR_RAIL_WIDTH;
  const width = state.ui.sidebarCollapsed
    ? railWidth
    : state.ui.sidebarWidth;
  app.classList.toggle("sidebar-collapsed", state.ui.sidebarCollapsed);
  app.style.setProperty("--sidebar-w", `${width}px`);

  const footToggle = document.getElementById("sidebar-foot-toggle");
  if (footToggle) {
    const label = state.ui.sidebarCollapsed
      ? "Expand sidebar"
      : "Collapse sidebar";
    footToggle.title = label;
    footToggle.setAttribute("aria-label", label);
    const text = footToggle.querySelector("span");
    if (text) text.textContent = state.ui.sidebarCollapsed ? "Expand" : "Collapse";
  }
}

function isSleeping(id: string | null | undefined): boolean {
  return Boolean(id) && state.sleepingServiceIds.includes(id as string);
}

function isCrashed(id: string | null | undefined): boolean {
  return Boolean(id) && state.crashedServiceIds.includes(id as string);
}

function isLoaded(id: string | null | undefined): boolean {
  return Boolean(id) && state.loadedServiceIds.includes(id as string);
}

function visibleServices(): Service[] {
  const workspace = state.activeWorkspaceId;
  return workspace
    ? state.services.filter((service) => service.workspaceId === workspace)
    : state.services;
}

function unreadBadgeMarkup(serviceId: string): string {
  // The active service is being viewed; do not badge its own icon. Other
  // services and the Dock still surface unread state.
  if (serviceId === state.activeServiceId) return "";
  const unread = state.unread[serviceId];
  if (!unread || (!unread.count && !unread.dot)) return "";
  if (unread.count === 0 && unread.dot) {
    const service = state.services.find((item) => item.id === serviceId);
    if (!service?.showDotBadge) return "";
  }
  if (unread.count > 0) {
    const label = unread.count > 99 ? "99+" : String(unread.count);
    return `<span class="unread-badge" title="${label} unread">${label}</span>`;
  }
  return `<span class="unread-badge dot" title="Unread activity"></span>`;
}

function renderSidebar(): void {
  const focusedId = (
    document.activeElement as HTMLElement | null
  )?.closest<HTMLElement>(".service-item")?.dataset.id;
  const scrollTop = serviceList.scrollTop;

  const services = visibleServices();
  serviceList.innerHTML = services
    .map((service, index) => {
      const active = service.id === state.activeServiceId;
      const crashed = isCrashed(service.id);
      const sleeping = !crashed && isSleeping(service.id);
      const loaded = isLoaded(service.id);
      const icon = state.icons[service.id];
      const iconMarkup = icon
        ? `<img src="${esc(icon)}" alt="" draggable="false" />`
        : esc(initialOf(service.name));
      const muted = service.muted
        ? `<span class="muted-flag" title="Muted">${ICONS.muted}</span>`
        : "";
      const pinned = service.keepLoaded
        ? `<span class="pin-flag" title="Pinned — never auto-hibernates">PIN</span>`
        : "";
      const policyMark =
        service.notificationPolicy === "live"
          ? `<span class="policy-dot live" title="Live policy — stays connected while hidden"></span>`
          : service.notificationPolicy === "periodic"
            ? `<span class="policy-dot periodic" title="Periodic policy — wakes briefly to check"></span>`
            : "";
      const hostMarkup = crashed
        ? `<span class="crash-mark">${ICONS.crash}</span>Needs reload`
        : sleeping
          ? `<span class="sleep-mark">${ICONS.sleep}</span>Sleeping`
          : `${policyMark}${esc(hostOf(service.url))}`;
      const sleepAction = crashed
        ? `<button class="mini-btn" type="button" data-action="reload" data-id="${esc(service.id)}" title="Reload ${esc(service.name)}" aria-label="Reload ${esc(service.name)}">${ICONS.reload}</button>`
        : sleeping
          ? `<button class="mini-btn" type="button" data-action="wake" data-id="${esc(service.id)}" title="Wake ${esc(service.name)}" aria-label="Wake ${esc(service.name)}">${ICONS.wake}</button>`
          : loaded
            ? `<button class="mini-btn" type="button" data-action="sleep" data-id="${esc(service.id)}" title="Hibernate ${esc(service.name)}" aria-label="Hibernate ${esc(service.name)}">${ICONS.sleep}</button>`
            : "";
      const title = crashed
        ? "Stopped unexpectedly — click to reload · drag to reorder · right-click for more"
        : sleeping
          ? "Sleeping — click to wake · drag to reorder · right-click for more"
          : `Drag to reorder · ${altName()}+↑/↓ · right-click for more`;

      return `
        <div
          class="service-item${active ? " active" : ""}${sleeping ? " sleeping" : ""}${crashed ? " crashed" : ""}"
          role="listitem"
          tabindex="0"
          aria-current="${active ? "true" : "false"}"
          data-id="${esc(service.id)}"
          title="${title}"
        >
          <span class="service-icon-wrap">
            <span class="service-icon${icon ? " has-icon" : ""}" style="--h:${hueOf(service.id)}">${iconMarkup}</span>
            ${unreadBadgeMarkup(service.id)}
          </span>
          <span class="service-meta">
            <span class="service-name-row">
              <span class="service-name">${esc(service.name)}</span>
              ${pinned}
              ${muted}
            </span>
            <span class="service-host">${hostMarkup}</span>
          </span>
          <span class="service-tail">
            <span class="idx">${index < 9 ? `${modPrefix()}${index + 1}` : ""}</span>
            <span class="row-actions">
              ${sleepAction}
              <button class="mini-btn" type="button" data-action="edit" data-id="${esc(service.id)}" title="Edit ${esc(service.name)}" aria-label="Edit ${esc(service.name)}">${ICONS.edit}</button>
              <button class="mini-btn" type="button" data-action="delete" data-id="${esc(service.id)}" title="Remove ${esc(service.name)}" aria-label="Remove ${esc(service.name)}">${ICONS.trash}</button>
            </span>
          </span>
        </div>`;
    })
    .join("");

  byId("service-count").textContent = String(services.length);
  byId("sidebar-empty").classList.toggle("hidden", services.length > 0);
  serviceList.scrollTop = scrollTop;

  if (focusedId) {
    requestAnimationFrame(() => {
      serviceList
        .querySelector<HTMLElement>(`.service-item[data-id="${CSS.escape(focusedId)}"]`)
        ?.focus();
    });
  }
}

function renderContentState(): void {
  const active = state.services.find((service) => service.id === state.activeServiceId);
  const crashed = isCrashed(state.activeServiceId);
  const sleeping = !crashed && isSleeping(state.activeServiceId);
  const noServices = visibleServices().length === 0;

  byId("empty-state").classList.toggle("hidden", !noServices);
  sleepingState.classList.toggle("hidden", !sleeping);
  crashState.classList.toggle("hidden", !crashed);

  if (crashState.classList.contains("hidden") && !crashed) {
    crashTitle.textContent = "Service needs a reload";
  }
  if (crashed && active) {
    crashTitle.textContent = `${active.name} needs a reload`;
    crashText.textContent =
      `This service's ${webviewBrand()} process stopped unexpectedly. Your sign-in, cookies, and profile are kept — reload to continue.`;
  }
  reloadCrashed.disabled = !crashed;

  if (sleeping && active) {
    sleepingTitle.textContent = `${active.name} is sleeping`;
    sleepingText.textContent =
      `Kestrel unloaded this ${webviewBrand()} view to free memory. Wake it to reload the service — its cookies and profile are kept.`;
    wakeActive.disabled = false;
  } else {
    wakeActive.disabled = true;
  }
}

function renderTopbar(): void {
  const active = state.services.find((service) => service.id === state.activeServiceId);
  const crashed = isCrashed(state.activeServiceId);
  const sleeping = !crashed && isSleeping(state.activeServiceId);
  const url = state.activeUrl ?? active?.url ?? "";

  urlText.textContent = url || "No service selected";
  urlText.title = url;
  document.title = active ? `${active.name} — Kestrel` : "Kestrel";

  const navDisabled = !active || sleeping || crashed;
  for (const selector of ["#nav-back", "#nav-forward", "#nav-home"]) {
    ($(selector) as HTMLButtonElement).disabled = navDisabled;
  }
  byId<HTMLButtonElement>("nav-reload").disabled = !active || sleeping;

  urlPill.classList.toggle("disabled", !active);
  for (const selector of ["#url-copy", "#copy-url", "#open-external"]) {
    ($(selector) as HTMLButtonElement).disabled = !active;
  }

  renderContentState();
  updateLoading();
}

function updateLoading(): void {
  const visible = Boolean(loadingId) && loadingId === state.activeServiceId;
  topbar.classList.toggle("loading", visible);
}

function markLoading(id: string | null): void {
  const changed = loadingId !== id;
  loadingId = id;
  updateLoading();

  // Do not let repeated "load started" events (redirect chains) keep the
  // spinner alive forever; the timer is per loading session, not per event.
  if (!changed) return;
  window.clearTimeout(loadingTimer);
  if (id) {
    loadingTimer = window.setTimeout(() => {
      if (loadingId === id) {
        loadingId = null;
        updateLoading();
      }
    }, 12000);
  }
}

function accentPreset(id: string | null | undefined): AccentPreset {
  return ACCENT_PRESETS.find((preset) => preset.id === id) ?? ACCENT_PRESETS[0];
}

function applyAccent(id: string | null | undefined): void {
  const preset = accentPreset(id);
  const root = document.documentElement;
  root.style.setProperty("--accent", preset.accent);
  root.style.setProperty("--accent-strong", preset.strong);
  root.style.setProperty("--accent-hover", preset.hover);
  root.style.setProperty("--accent-rgb", preset.rgb);
  root.style.setProperty("--accent-soft", `rgba(${preset.rgb}, 0.14)`);
}

function renderAccentPresets(selected: string): void {
  accentName.textContent = accentPreset(selected).name;
  accentPresets.innerHTML = ACCENT_PRESETS.map(
    (preset) => `<button
      type="button"
      class="accent-swatch"
      data-accent="${esc(preset.id)}"
      style="--swatch:${preset.accent}"
      role="radio"
      aria-checked="${preset.id === selected ? "true" : "false"}"
      aria-label="${esc(preset.name)}"
      title="${esc(preset.name)}"
    ><span class="accent-swatch-check" aria-hidden="true">✓</span></button>`,
  ).join("");
}

function showUpdateDialog(info: UpdateInfo): void {
  pendingUpdate = info;
  updateSummary.textContent = `Kestrel ${info.version} is available. You are running ${info.currentVersion}.`;
  const notes = info.body?.trim() ?? "";
  updateNotes.textContent = notes;
  updateNotes.classList.toggle("hidden", !notes);
  updateStatus.textContent = "";
  installUpdateButton.disabled = false;
  installUpdateButton.textContent = "Install update";
  updateDialog.showModal();
  syncOverlay();
}

async function checkForUpdates(
  manual = false,
  announceUpToDate = false,
): Promise<void> {
  if (manual) updateCheckStatus.textContent = "Checking for updates…";
  try {
    const info = await invoke<UpdateInfo | null>("check_for_update");
    if (info) {
      pendingUpdate = info;
      if (manual) updateCheckStatus.textContent = `Version ${info.version} is available.`;
      if (manual || !DIALOGS.some((dialog) => dialog.open && dialog !== updateDialog)) {
        showUpdateDialog(info);
      }
    } else {
      pendingUpdate = null;
      if (manual) updateCheckStatus.textContent = "Kestrel is up to date.";
      if (manual && announceUpToDate) {
        const version = appVersion.textContent?.trim();
        const label = version && version !== "—" ? `Kestrel ${version}` : "Kestrel";
        showNotice("You're up to date", `${label} is the latest version.`);
      }
    }
  } catch (error) {
    if (manual) {
      updateCheckStatus.textContent = "";
      showError(errorMessage(error));
    } else {
      console.warn("Could not check for updates", error);
    }
  }
}

async function installUpdate(): Promise<void> {
  if (!pendingUpdate) return;
  installUpdateButton.disabled = true;
  installUpdateButton.textContent = "Downloading…";
  updateStatus.textContent = "Preparing update…";
  try {
    await invoke("install_update");
  } catch (error) {
    installUpdateButton.disabled = false;
    installUpdateButton.textContent = "Install update";
    updateStatus.textContent = "";
    showError(errorMessage(error));
  }
}

function applySnapshot(snapshot: Snapshot): void {
  applyPlatform(snapshot.platform || "macos");
  state = { ...snapshot, error: null };
  if (isCrashed(state.activeServiceId) || isSleeping(state.activeServiceId)) {
    markLoading(null);
  }
  if (!settingsDialog.open) {
    applyAccent(state.settings.accentPreset);
  }

  syncFullBleed();
  syncSidebarWidth();
  renderWorkspaceUi();
  syncToolbar();
  syncTopDragStrip();
  renderSidebar();
  renderTopbar();
  if (quickSwitchDialog.open) renderQuickSwitch();

  if (menuServiceId && !state.services.some((service) => service.id === menuServiceId)) {
    closeServiceMenu(true);
  }
  if (iconDialog.open) renderIconPreview();

  if (snapshot.error) showError(snapshot.error);
  scheduleBounds();
}

/* -------------------------------------------------------------------------- */
/* Bounds + window chrome                                                     */
/* -------------------------------------------------------------------------- */

function currentBounds(): Bounds {
  const rect = content.getBoundingClientRect();
  // Pass the fractional rect through; rounding here can leave a 1px seam or
  // overlap between the shell pane and the native child WebView on Retina.
  return {
    x: Math.max(0, rect.left),
    y: Math.max(0, rect.top),
    width: Math.max(1, rect.width),
    height: Math.max(1, rect.height),
  };
}

const boundsKey = (bounds: Bounds): string =>
  `${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;

function scheduleBounds(): void {
  if (!booted || boundsFrame) return;

  boundsFrame = requestAnimationFrame(() => {
    boundsFrame = 0;
    const bounds = currentBounds();
    const key = boundsKey(bounds);
    if (key === lastBoundsKey) return;
    lastBoundsKey = key;
    void invoke("set_bounds", { bounds }).catch((error) => {
      console.warn("Could not update webview bounds", error);
    });
  });
}

async function toggleSidebar(): Promise<void> {
  state.ui.sidebarCollapsed = !state.ui.sidebarCollapsed;
  syncSidebarWidth();
  scheduleBounds();

  try {
    await invoke("set_sidebar", {
      width: Math.round(state.ui.sidebarWidth),
      collapsed: state.ui.sidebarCollapsed,
    });
  } catch (error) {
    showError(errorMessage(error));
  }
  // The CSS width transition can outlive the first ResizeObserver callback.
  window.setTimeout(scheduleBounds, 200);
}

/* -------------------------------------------------------------------------- */
/* Dialogs + webview overlay                                                  */
/* -------------------------------------------------------------------------- */

function syncOverlay(): void {
  const hidden =
    DIALOGS.some((dialog) => dialog.open) ||
    !serviceMenu.classList.contains("hidden");
  void invoke("set_overlay_hidden", { hidden }).catch((error) => {
    console.warn("Could not toggle webview overlay", error);
  });
}

function showError(message: string): void {
  const text = message.trim();
  if (!text) return;
  errorTitle.textContent = "Something went wrong";
  errorSubtitle.textContent = "The rest of Kestrel keeps running.";
  errorText.textContent = text;
  noticeExternal.classList.add("hidden");
  noticeFix.classList.add("hidden");
  if (!errorDialog.open) errorDialog.showModal();
  syncOverlay();
}

function showNotice(
  title: string,
  message: string,
  offerExternal = false,
  offerFix = false,
): void {
  const text = message.trim();
  if (!text) return;
  errorTitle.textContent = title;
  errorSubtitle.textContent = offerFix
    ? "Fix it here, without leaving Kestrel."
    : offerExternal
      ? "This is Google's embedded-browser policy."
      : "A note from Kestrel.";
  errorText.textContent = text;
  noticeExternal.classList.toggle("hidden", !offerExternal);
  noticeFix.classList.toggle("hidden", !offerFix);
  if (!errorDialog.open) errorDialog.showModal();
  syncOverlay();
}

function isGoogleAccountUrl(raw: string): boolean {
  try {
    const candidate = raw.includes("://") ? raw : `https://${raw}`;
    const host = new URL(candidate).hostname.toLowerCase();
    return GOOGLE_ACCOUNT_HOSTS.some(
      (known) => host === known || host.endsWith(`.${known}`),
    );
  } catch {
    return false;
  }
}

function updateGoogleHelp(): void {
  const google = isGoogleAccountUrl(serviceUrl.value);
  googleHelp.classList.toggle("hidden", !google);

  // Default WebKit is guaranteed to fail Google's account check; move it to
  // Safari as soon as we recognize a Google account host. Explicit Chrome or
  // Custom choices are left alone (the warning and one-click fix handle them).
  if (google && selectedPreset() === "default") {
    setPreset(isWindows ? "chrome" : "safari");
  }
}

function maybeGoogleAccountNotice(id: string, url: string): void {
  if (googleNoticeShown.has(id)) return;

  const service = state.services.find((item) => item.id === id);
  if (!service) return;
  // The recommended preset (or a custom agent the user deliberately chose)
  // is not the combination Google rejects.
  const recommended = isWindows ? "chrome" : "safari";
  if (
    service.uaPreset === "custom" ||
    service.uaPreset === recommended ||
    (isWindows && service.uaPreset === "safari")
  ) {
    return;
  }

  let host = "";
  try {
    host = new URL(url).hostname.toLowerCase();
  } catch {
    return;
  }
  if (host !== "accounts.google.com") return;

  googleNoticeShown.add(id);
  pendingGoogleFixId = id;
  showNotice(
    isWindows ? "Use Chrome for Google sign-in" : "Use Safari for Google sign-in",
    isWindows
      ? "Google can reject embedded browser sign-in. Switch this service to the Chrome (Windows) preset, which removes the Edge WebView2 token; its cookies and profile are kept."
      : "Google rejects the Chrome and Default WKWebView User-Agents for account sign-in — that's the “browser or app may not be secure” page. Safari is accepted by Google's browser check. Switch this service to the Safari macOS preset; its cookies and profile are kept.",
    true,
    true,
  );
}

async function switchActiveServiceToSafari(): Promise<void> {
  const id = pendingGoogleFixId ?? state.activeServiceId;
  const service = state.services.find((item) => item.id === id);
  if (!service) return;

  noticeFix.disabled = true;
  noticeFix.textContent = "Switching…";
  try {
    const input: ServiceInput = {
      id: service.id,
      workspaceId: service.workspaceId,
      name: service.name,
      url: service.url,
      uaPreset: isWindows ? "chrome" : "safari",
      customUserAgent: "",
      hibernateEnabled: service.hibernateEnabled,
      keepLoaded: service.keepLoaded,
      notificationPolicy: service.notificationPolicy,
      hideToolbar: service.hideToolbar,
      openLinksExternally: service.openLinksExternally,
      muted: service.muted,
      showDotBadge: service.showDotBadge,
      badgeSelector: service.badgeSelector,
      badgeScript: service.badgeScript,
      customCss: service.customCss,
      customCssEnabled: service.customCssEnabled,
      customJs: service.customJs,
      customJsEnabled: service.customJsEnabled,
      zoomLevel: service.zoomLevel,
      spellcheckEnabled: service.spellcheckEnabled,
      proxyUrl: service.proxyUrl,
    };
    const snapshot = await invoke<Snapshot>("save_service", { input });
    pendingGoogleFixId = null;
    errorDialog.close();
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  } finally {
    noticeFix.disabled = false;
    noticeFix.textContent = isWindows ? "Switch to Chrome (Windows)" : "Switch to Safari macOS";
  }
}

function setFormError(message: string | null): void {
  if (!message) {
    formError.textContent = "";
    formError.classList.add("hidden");
    return;
  }
  formError.textContent = message;
  formError.classList.remove("hidden");
}

function selectedPreset(): UaPreset {
  const checked = serviceForm.querySelector<HTMLInputElement>(
    'input[name="uaPreset"]:checked',
  );
  return (checked?.value ?? "default") as UaPreset;
}

function setPreset(preset: UaPreset): void {
  serviceForm
    .querySelectorAll<HTMLInputElement>('input[name="uaPreset"]')
    .forEach((input) => {
      input.checked = input.value === preset;
    });
  toggleCustomUa();
}

function toggleCustomUa(): void {
  customUaWrap.classList.toggle("hidden", selectedPreset() !== "custom");
}

const POLICY_HELP: Record<NotificationPolicy, string> = {
  manual:
    "Sleeps when inactive and checks nothing until you open it. Badges freeze while asleep.",
  periodic:
    "Sleeps, then wakes briefly on a staggered interval to refresh badges/notifications. Notifications are delayed by up to the interval.",
  live:
    "Keeps WebKit running while hidden so the page can receive WebSocket messages and update badges. Uses the most memory; pin it if it should never idle-hibernate.",
};

function selectedNotificationPolicy(): NotificationPolicy {
  return (servicePolicy.value || "manual") as NotificationPolicy;
}

function updatePolicyHelp(): void {
  const policy = selectedNotificationPolicy();
  const notes = [POLICY_HELP[policy].replace(/WebKit/g, webviewBrand())];
  if (serviceKeepLoaded.checked) {
    notes.push("Pinned: never auto-hibernates except under critical memory pressure.");
  }
  if (!serviceHibernate.checked) {
    notes.push("Automatic hibernation is off for this service.");
  }
  servicePolicyHelp.textContent = notes.join(" ");
}

function openServiceDialog(service?: Service, template?: Template): void {
  editingId = service?.id ?? null;
  serviceForm.reset();
  setFormError(null);

  serviceName.value = service?.name ?? template?.name ?? "";
  serviceWorkspace.innerHTML = state.workspaces
    .map(
      (workspace) =>
        `<option value="${esc(workspace.id)}">${esc(workspace.name)}</option>`,
    )
    .join("");
  serviceWorkspace.value =
    service?.workspaceId ??
    state.activeWorkspaceId ??
    state.workspaces[0]?.id ??
    "";
  serviceUrl.value = service?.url ?? template?.url ?? "";
  serviceUrl.placeholder = template?.urlHint || "https://web.whatsapp.com";
  templateUrlHelp.classList.toggle(
    "hidden",
    !template || Boolean(template.url),
  );
  templateUrlHelp.textContent = template && !template.url
    ? "This Ferdium recipe needs your team or server URL."
    : "";
  if (!service) {
    templateSearch.value = "";
    renderTemplateList();
  }
  customUa.value = service?.customUserAgent ?? "";
  setPreset(service?.uaPreset ?? template?.uaPreset ?? "default");
  serviceHibernate.checked = service?.hibernateEnabled ?? true;
  serviceKeepLoaded.checked = service?.keepLoaded ?? false;
  servicePolicy.value = service?.notificationPolicy ?? "manual";
  serviceHideToolbar.checked = service?.hideToolbar ?? false;
  serviceOpenLinks.checked = service?.openLinksExternally ?? true;
  serviceMuted.checked = service?.muted ?? false;
  serviceShowDotBadge.checked = service?.showDotBadge ?? false;
  serviceBadgeSelector.value = service?.badgeSelector ?? "";
  serviceBadgeScript.value = service?.badgeScript ?? "";
  serviceCssEnabled.checked = service?.customCssEnabled ?? false;
  serviceCss.value = service?.customCss ?? "";
  serviceJsEnabled.checked = service?.customJsEnabled ?? false;
  serviceJs.value = service?.customJs ?? "";
  serviceZoom.value = String(Math.round((service?.zoomLevel ?? 1) * 100));
  if (serviceZoom.value === "") serviceZoom.value = "100";
  serviceSpellcheck.checked = service?.spellcheckEnabled ?? true;
  serviceProxy.value = service?.proxyUrl ?? "";
  codeDetails.open = Boolean(service?.customCss || service?.customJs);
  controlsDetails.open =
    (service?.zoomLevel ?? 1) !== 1 ||
    service?.spellcheckEnabled === false ||
    Boolean(service?.proxyUrl);
  serviceClearData.classList.toggle("hidden", !service);
  badgeDetails.open = Boolean(service?.badgeSelector || service?.badgeScript);
  updateGoogleHelp();
  updatePolicyHelp();

  serviceLastUrl.classList.toggle("hidden", !service?.lastUrl);
  serviceLastUrl.textContent = service?.lastUrl
    ? `Will resume at: ${service.lastUrl}`
    : "";

  serviceDialogTitle.textContent = service ? "Edit service" : "Add service";
  serviceDialogSubtitle.textContent = service
    ? "Changes to the URL, User-Agent, or notification policy reload the view. Cookies are kept."
    : "A name, a URL, how it should identify itself, and how it may sleep.";
  serviceSave.textContent = service ? "Save changes" : "Add service";
  templateWrap.classList.toggle("hidden", Boolean(service));

  serviceDialog.showModal();
  syncOverlay();
  requestAnimationFrame(() => {
    if (template && !template.url) serviceUrl.focus();
    else serviceName.focus();
  });
}

function applyTemplate(template: Template): void {
  serviceName.value = template.name;
  serviceUrl.value = template.url;
  serviceUrl.placeholder = template.urlHint || "https://web.whatsapp.com";
  templateUrlHelp.classList.toggle("hidden", Boolean(template.url));
  templateUrlHelp.textContent = template.url
    ? ""
    : "This Ferdium recipe needs your team or server URL.";
  setPreset(template.uaPreset);
  updateGoogleHelp();
  setFormError(null);
  serviceDialog
    .querySelector<HTMLElement>(".dialog-body")
    ?.scrollTo({ top: 0 });
  requestAnimationFrame(() =>
    template.url ? serviceName.focus() : serviceUrl.focus(),
  );
}

function askDelete(id: string): void {
  const service = state.services.find((item) => item.id === id);
  if (!service) return;

  pendingDeleteId = id;
  pendingWorkspaceDeleteId = null;
  confirmTitle.textContent = "Remove service?";
  confirmSubtitle.textContent =
    `Its ${webviewBrand()} profile stays on disk until you delete it manually.`;
  confirmRemove.textContent = "Remove";
  confirmText.textContent = `Remove “${service.name}” from Kestrel? Its ${webviewBrand()} profile (cookies and local storage) stays on disk until you delete it manually.`;
  confirmDialog.showModal();
  syncOverlay();
}

/* -------------------------------------------------------------------------- */
/* Service context menu                                                       */
/* -------------------------------------------------------------------------- */

function openServiceMenu(event: MouseEvent, id: string): void {
  const service = state.services.find((item) => item.id === id);
  if (!service) return;

  menuServiceId = id;
  menuSleepLabel.textContent = isSleeping(id) ? "Wake service" : "Hibernate service";
  menuMuteLabel.textContent = service.muted ? "Unmute notifications" : "Mute notifications";
  menuToolbarLabel.textContent = service.hideToolbar
    ? "Show navigation bar"
    : "Hide navigation bar";

  const sleepButton = serviceMenu.querySelector<HTMLButtonElement>(
    '[data-menu-action="toggle-sleep"]',
  );
  if (sleepButton) sleepButton.disabled = !isSleeping(id) && !isLoaded(id);

  const refreshButton = serviceMenu.querySelector<HTMLButtonElement>(
    '[data-menu-action="refresh-icon"]',
  );
  if (refreshButton) refreshButton.disabled = service.iconMode === "file";

  const visible = visibleServices();
  const index = visible.findIndex((item) => item.id === id);
  const moveUpButton = serviceMenu.querySelector<HTMLButtonElement>(
    '[data-menu-action="move-up"]',
  );
  if (moveUpButton) moveUpButton.disabled = index <= 0;
  const moveDownButton = serviceMenu.querySelector<HTMLButtonElement>(
    '[data-menu-action="move-down"]',
  );
  if (moveDownButton) moveDownButton.disabled = index < 0 || index >= visible.length - 1;

  const otherWorkspaces = state.workspaces.filter(
    (workspace) => workspace.id !== service.workspaceId,
  );
  if (otherWorkspaces.length > 0) {
    serviceMenuWorkspaces.classList.remove("hidden");
    serviceMenuWorkspaceList.innerHTML = otherWorkspaces
      .map(
        (workspace) => `<button type="button" class="menu-item" data-menu-action="move-workspace" data-workspace-id="${esc(
          workspace.id,
        )}" role="menuitem">
          <svg class="menu-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="3" y="3" width="7" height="7" rx="1.5" />
            <rect x="14" y="3" width="7" height="7" rx="1.5" />
            <rect x="3" y="14" width="7" height="7" rx="1.5" />
            <rect x="14" y="14" width="7" height="7" rx="1.5" />
          </svg>
          <span>${esc(workspace.name)}</span>
        </button>`,
      )
      .join("");
  } else {
    serviceMenuWorkspaces.classList.add("hidden");
    serviceMenuWorkspaceList.innerHTML = "";
  }

  serviceMenu.classList.remove("hidden");
  serviceMenu.style.left = "0px";
  serviceMenu.style.top = "0px";
  const rect = serviceMenu.getBoundingClientRect();
  const left = Math.min(Math.max(8, event.clientX), window.innerWidth - rect.width - 8);
  const top = Math.min(Math.max(8, event.clientY), window.innerHeight - rect.height - 8);
  serviceMenu.style.left = `${left}px`;
  serviceMenu.style.top = `${top}px`;
  syncOverlay();
}

function closeServiceMenu(restoreOverlay = true): void {
  if (serviceMenu.classList.contains("hidden")) return;
  serviceMenu.classList.add("hidden");
  menuServiceId = null;
  if (restoreOverlay) syncOverlay();
}

/* -------------------------------------------------------------------------- */
/* Settings                                                                   */
/* -------------------------------------------------------------------------- */

function syncSettingsControls(): void {
  settingIdleSeconds.disabled = !settingAutoHibernate.checked;
  settingActivePressure.disabled = !settingMemoryGuard.checked;
  settingDndStart.disabled = !settingDndEnabled.checked;
  settingDndEnd.disabled = !settingDndEnabled.checked;
}

function openSettingsDialog(): void {
  closeServiceMenu(false);
  const settings = state.settings;
  settingAutoHibernate.checked = settings.autoHibernate;
  settingIdleSeconds.value = String(settings.idleSeconds);
  settingHibernateStartup.checked = settings.hibernateOnStartup;
  settingFullBleed.checked = settings.fullBleed;
  settingMaxLoaded.value = String(settings.maxLoadedInactive);
  settingMemoryGuard.checked = settings.memoryGuardEnabled;
  settingActivePressure.checked = settings.hibernateActiveUnderPressure;
  settingSuspendBackground.checked = settings.suspendInBackground;
  settingPeriodicMinutes.value = String(
    Math.max(1, Math.round(settings.periodicIntervalSeconds / 60)),
  );
  settingPeriodicWindow.value = String(settings.periodicWindowSeconds);
  settingDockBadge.checked = settings.showDockBadge;
  settingLaunchLogin.checked = settings.launchAtLogin;
  settingGlobalDnd.checked = settings.globalDnd;
  settingDndEnabled.checked = settings.dndEnabled;
  settingDndStart.value = minutesToTime(settings.dndStartMinutes);
  settingDndEnd.value = minutesToTime(settings.dndEndMinutes);
  settingsAccentBefore = settings.accentPreset;
  settingsAccentSelected = settings.accentPreset;
  applyAccent(settingsAccentSelected);
  renderAccentPresets(settingsAccentSelected);
  syncSettingsControls();
  hibernateStatus.textContent = "";
  configTransferStatus.textContent = "";
  diagnosticsStatus.textContent = "";
  settingsDialog.showModal();
  syncOverlay();
}

async function saveSettings(): Promise<void> {
  const periodicMinutes = Math.min(
    60,
    Math.max(1, Number(settingPeriodicMinutes.value) || 10),
  );
  const settings: Settings = {
    autoHibernate: settingAutoHibernate.checked,
    idleSeconds: Math.min(
      3600,
      Math.max(10, Number(settingIdleSeconds.value) || 1800),
    ),
    hibernateOnStartup: settingHibernateStartup.checked,
    fullBleed: settingFullBleed.checked,
    suspendInBackground: settingSuspendBackground.checked,
    showDockBadge: settingDockBadge.checked,
    launchAtLogin: settingLaunchLogin.checked,
    globalDnd: settingGlobalDnd.checked,
    accentPreset: settingsAccentSelected ?? state.settings.accentPreset,
    maxLoadedInactive: Math.min(
      8,
      Math.max(0, Number(settingMaxLoaded.value) || 0),
    ),
    memoryGuardEnabled: settingMemoryGuard.checked,
    hibernateActiveUnderPressure: settingActivePressure.checked,
    periodicIntervalSeconds: periodicMinutes * 60,
    periodicWindowSeconds: Math.min(
      120,
      Math.max(10, Number(settingPeriodicWindow.value) || 45),
    ),
    periodicJitterSeconds: state.settings.periodicJitterSeconds,
    dndEnabled: settingDndEnabled.checked,
    dndStartMinutes: timeToMinutes(settingDndStart.value, 1320),
    dndEndMinutes: timeToMinutes(settingDndEnd.value, 420),
  };

  settingsSave.disabled = true;
  settingsSave.textContent = "Saving…";
  try {
    const snapshot = await invoke<Snapshot>("save_settings", { settings });
    settingsAccentBefore = null;
    settingsAccentSelected = null;
    settingsDialog.close();
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  } finally {
    settingsSave.disabled = false;
    settingsSave.textContent = "Save settings";
  }
}

async function hibernateInactiveNow(): Promise<void> {
  const before = state.loadedServiceIds.length;
  hibernateInactiveButton.disabled = true;
  hibernateStatus.textContent = "Hibernating…";
  try {
    const snapshot = await invoke<Snapshot>("hibernate_inactive");
    applySnapshot(snapshot);
    const count = Math.max(0, before - snapshot.loadedServiceIds.length);
    hibernateStatus.textContent =
      count > 0
        ? `Hibernated ${count} inactive service${count === 1 ? "" : "s"}.`
        : "No inactive services are loaded.";
  } catch (error) {
    hibernateStatus.textContent = errorMessage(error);
  } finally {
    hibernateInactiveButton.disabled = false;
  }
}

/* -------------------------------------------------------------------------- */
/* Memory governor view                                                       */
/* -------------------------------------------------------------------------- */

function openMemoryDialog(): void {
  closeServiceMenu(false);
  memoryDialog.showModal();
  syncOverlay();
  void refreshGovernorStatus();
  window.clearInterval(memoryPollTimer);
  memoryPollTimer = window.setInterval(() => {
    void refreshGovernorStatus();
  }, 2000);
}

function stopMemoryPolling(): void {
  window.clearInterval(memoryPollTimer);
  memoryPollTimer = undefined;
}

async function refreshGovernorStatus(): Promise<void> {
  if (!memoryDialog.open) return;
  try {
    const status = await invoke<GovernorStatus>("get_governor_status");
    renderGovernorStatus(status);
  } catch (error) {
    console.warn("Could not refresh governor status", error);
  }
}

function renderGovernorStatus(status: GovernorStatus): void {
  const memory = status.memory;
  memoryAvailable.textContent = `${memory.availablePercent.toFixed(1)}%`;
  memoryAvailableDetail.textContent = `${memory.availableMb} MB of ${memory.totalMb} MB`;
  memoryLevel.textContent = memory.level;
  memoryLevel.className = `memory-level ${memory.level}`;
  memoryLevelDetail.textContent = status.settings.memoryGuardEnabled
    ? "guard enabled"
    : "guard disabled";
  memoryLoaded.textContent = String(status.loadedServiceIds.length);
  memorySleeping.textContent = String(status.sleepingServiceIds.length);
  memoryLastAction.textContent = memory.lastAction
    ? memory.lastAction
    : "No memory-pressure eviction has run in this session.";

  const lruRank = new Map<string, number>();
  status.lruOrder.forEach((id, index) => lruRank.set(id, index + 1));

  memoryList.innerHTML = state.services
    .map((service) => {
      const loaded = status.loadedServiceIds.includes(service.id);
      const sleeping = status.sleepingServiceIds.includes(service.id);
      const checking = status.periodicActive === service.id;
      const media = status.mediaPlaying[service.id] === true;

      let stateLabel = "idle";
      let stateClass = "idle";
      if (isCrashed(service.id)) {
        stateLabel = "needs reload";
        stateClass = "crashed";
      } else if (checking) {
        stateLabel = "checking";
        stateClass = "checking";
      } else if (loaded) {
        stateLabel = `awake · LRU ${lruRank.get(service.id) ?? "?"}`;
        stateClass = "awake";
      } else if (sleeping) {
        stateLabel = status.sleepingReasons[service.id] ?? "sleeping";
        stateClass = "sleeping";
      }

      const policy = service.notificationPolicy;
      const pinned = service.keepLoaded ? "<small>PIN</small>" : "";
      return `
        <div class="memory-row">
          <span class="memory-name">${esc(service.name)}${pinned}</span>
          <span class="memory-state ${stateClass}">${esc(stateLabel)}</span>
          <span class="memory-policy ${policy}">${policy}</span>
          <span class="memory-media${media ? " yes" : ""}">${media ? "playing" : "—"}</span>
        </div>`;
    })
    .join("");
}

async function sleepInactiveFromMemory(): Promise<void> {
  memorySleepInactive.disabled = true;
  try {
    const snapshot = await invoke<Snapshot>("hibernate_inactive");
    applySnapshot(snapshot);
    await refreshGovernorStatus();
  } catch (error) {
    showError(errorMessage(error));
  } finally {
    memorySleepInactive.disabled = false;
  }
}

/* -------------------------------------------------------------------------- */
/* Icon editor                                                                */
/* -------------------------------------------------------------------------- */

function iconModeName(mode: IconMode): string {
  if (mode === "url") return "Custom image URL";
  if (mode === "file") return "Local file";
  return "Automatic favicon";
}

function setIconMode(mode: IconMode): void {
  selectedIconMode = mode;
  iconModeGrid.querySelectorAll<HTMLElement>("[data-icon-mode]").forEach((button) => {
    button.classList.toggle("active", button.dataset.iconMode === mode);
  });
  iconUrlWrap.classList.toggle("hidden", mode !== "url");
  iconFileWrap.classList.toggle("hidden", mode !== "file");
  iconModeLabel.textContent = iconModeName(mode);
}

function renderIconPreview(): void {
  if (!iconServiceId) return;
  const service = state.services.find((item) => item.id === iconServiceId);
  if (!service) return;

  const source = pendingIconFile?.preview ?? state.icons[service.id];
  iconPreview.style.setProperty("--h", String(hueOf(service.id)));
  iconPreview.classList.toggle("has-icon", Boolean(source));

  if (source) {
    iconPreview.textContent = "";
    const image = document.createElement("img");
    image.src = source;
    image.alt = "";
    iconPreview.append(image);
  } else {
    iconPreview.textContent = initialOf(service.name);
  }
}

function openIconDialog(service: Service): void {
  closeServiceMenu(false);
  iconServiceId = service.id;
  pendingIconFile = null;
  iconServiceName.textContent = service.name;
  iconUrl.value = service.iconMode === "url" ? service.iconValue : "";
  iconFileInput.value = "";
  iconFileName.textContent =
    service.iconMode === "file"
      ? service.iconValue || "Current cached icon"
      : "";
  iconError.textContent = "";
  iconError.classList.add("hidden");
  setIconMode(service.iconMode);
  renderIconPreview();
  iconDialog.showModal();
  syncOverlay();
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
  }
  return btoa(binary);
}

async function chooseIconFile(): Promise<void> {
  const file = iconFileInput.files?.[0];
  if (!file) return;

  if (!/\.(png|svg|icns)$/i.test(file.name)) {
    iconError.textContent = "Choose a PNG, SVG, or ICNS file.";
    iconError.classList.remove("hidden");
    return;
  }
  if (file.size > 4 * 1024 * 1024) {
    iconError.textContent = "That icon is larger than 4 MB.";
    iconError.classList.remove("hidden");
    return;
  }

  const bytes = new Uint8Array(await file.arrayBuffer());
  if (pendingIconFile) URL.revokeObjectURL(pendingIconFile.preview);
  pendingIconFile = {
    base64: bytesToBase64(bytes),
    name: file.name,
    preview: URL.createObjectURL(file),
  };

  iconError.classList.add("hidden");
  iconFileName.textContent = file.name;
  setIconMode("file");
  renderIconPreview();
}

async function saveIcon(): Promise<void> {
  if (!iconServiceId) return;
  const id = iconServiceId;

  iconSave.disabled = true;
  iconSave.textContent = "Saving…";
  iconError.classList.add("hidden");

  try {
    let snapshot: Snapshot;

    if (selectedIconMode === "auto") {
      snapshot = await invoke<Snapshot>("set_icon_auto", { id });
    } else if (selectedIconMode === "url") {
      const url = iconUrl.value.trim();
      if (!url) throw new Error("Enter an image URL.");
      snapshot = await invoke<Snapshot>("set_icon_url", { id, url });
    } else {
      if (!pendingIconFile) throw new Error("Choose a PNG, SVG, or ICNS file.");
      snapshot = await invoke<Snapshot>("set_icon_from_bytes", {
        id,
        data: pendingIconFile.base64,
        filename: pendingIconFile.name,
      });
    }

    applySnapshot(snapshot);
    iconDialog.close();
    if (pendingIconFile) URL.revokeObjectURL(pendingIconFile.preview);
    pendingIconFile = null;
  } catch (error) {
    iconError.textContent = errorMessage(error);
    iconError.classList.remove("hidden");
  } finally {
    iconSave.disabled = false;
    iconSave.textContent = "Save icon";
  }
}

/* -------------------------------------------------------------------------- */
/* Service actions                                                            */
/* -------------------------------------------------------------------------- */

async function activateService(id: string): Promise<void> {
  if (id === state.activeServiceId && !isSleeping(id) && !isCrashed(id)) return;

  try {
    const snapshot = await invoke<Snapshot>("activate_service", { id });
    applySnapshot(snapshot);
  } catch (error) {
    markLoading(null);
    showError(errorMessage(error));
  }
}

async function hibernateService(id: string): Promise<void> {
  try {
    const snapshot = await invoke<Snapshot>("hibernate_service", { id });
    if (id === state.activeServiceId) markLoading(null);
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function toggleMute(id: string): Promise<void> {
  const service = state.services.find((item) => item.id === id);
  if (!service) return;
  try {
    const snapshot = await invoke<Snapshot>("set_service_muted", {
      id,
      muted: !service.muted,
    });
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function refreshIcon(id: string): Promise<void> {
  try {
    const snapshot = await invoke<Snapshot>("refresh_service_icon", { id });
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function toggleToolbarFor(id: string): Promise<void> {
  const service = state.services.find((item) => item.id === id);
  if (!service) return;
  const input: ServiceInput = {
    id: service.id,
    workspaceId: service.workspaceId,
    name: service.name,
    url: service.url,
    uaPreset: service.uaPreset,
    customUserAgent: service.customUserAgent,
    hibernateEnabled: service.hibernateEnabled,
    keepLoaded: service.keepLoaded,
    notificationPolicy: service.notificationPolicy,
    hideToolbar: !service.hideToolbar,
    openLinksExternally: service.openLinksExternally,
    muted: service.muted,
    showDotBadge: service.showDotBadge,
    badgeSelector: service.badgeSelector,
    badgeScript: service.badgeScript,
    customCss: service.customCss,
    customCssEnabled: service.customCssEnabled,
    customJs: service.customJs,
    customJsEnabled: service.customJsEnabled,
    zoomLevel: service.zoomLevel,
    spellcheckEnabled: service.spellcheckEnabled,
    proxyUrl: service.proxyUrl,
  };
  try {
    const snapshot = await invoke<Snapshot>("save_service", { input });
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function saveService(): Promise<void> {
  const name = serviceName.value.trim();
  const url = serviceUrl.value.trim();
  const preset = selectedPreset();
  const custom = customUa.value.trim();

  if (!name) {
    setFormError("Give the service a name.");
    serviceName.focus();
    return;
  }
  if (!url) {
    setFormError("Enter the service URL.");
    serviceUrl.focus();
    return;
  }
  if (preset === "custom" && !custom) {
    setFormError("Paste a User-Agent string or choose a preset.");
    customUa.focus();
    return;
  }

  const input: ServiceInput = {
    id: editingId,
    workspaceId: serviceWorkspace.value,
    name,
    url,
    uaPreset: preset,
    customUserAgent: custom,
    hibernateEnabled: serviceHibernate.checked,
    keepLoaded: serviceKeepLoaded.checked,
    notificationPolicy: selectedNotificationPolicy(),
    hideToolbar: serviceHideToolbar.checked,
    openLinksExternally: serviceOpenLinks.checked,
    muted: serviceMuted.checked,
    showDotBadge: serviceShowDotBadge.checked,
    badgeSelector: serviceBadgeSelector.value.trim(),
    badgeScript: serviceBadgeScript.value.trim(),
    customCss: serviceCss.value,
    customCssEnabled: serviceCssEnabled.checked,
    customJs: serviceJs.value,
    customJsEnabled: serviceJsEnabled.checked,
    zoomLevel: Number(serviceZoom.value) / 100,
    spellcheckEnabled: serviceSpellcheck.checked,
    proxyUrl: serviceProxy.value.trim(),
  };

  serviceSave.disabled = true;
  serviceSave.textContent = "Saving…";
  setFormError(null);

  try {
    const snapshot = await invoke<Snapshot>("save_service", { input });
    serviceDialog.close();
    applySnapshot(snapshot);
  } catch (error) {
    setFormError(errorMessage(error));
  } finally {
    serviceSave.disabled = false;
    serviceSave.textContent = editingId ? "Save changes" : "Add service";
  }
}

async function removeService(): Promise<void> {
  if (pendingWorkspaceDeleteId) {
    const id = pendingWorkspaceDeleteId;
    confirmRemove.disabled = true;
    confirmRemove.textContent = "Deleting…";
    try {
      const snapshot = await invoke<Snapshot>("delete_workspace", { id });
      pendingWorkspaceDeleteId = null;
      confirmDialog.close();
      applySnapshot(snapshot);
      renderWorkspaceUi();
    } catch (error) {
      confirmDialog.close();
      showError(errorMessage(error));
    } finally {
      confirmRemove.disabled = false;
      confirmRemove.textContent = "Remove";
    }
    return;
  }

  if (!pendingDeleteId) return;
  const id = pendingDeleteId;

  confirmRemove.disabled = true;
  confirmRemove.textContent = "Removing…";
  try {
    const snapshot = await invoke<Snapshot>("delete_service", { id });
    pendingDeleteId = null;
    confirmDialog.close();
    applySnapshot(snapshot);
  } catch (error) {
    confirmDialog.close();
    showError(errorMessage(error));
  } finally {
    confirmRemove.disabled = false;
    confirmRemove.textContent = "Remove";
  }
}

function askDeleteWorkspace(id: string): void {
  const workspace = state.workspaces.find((item) => item.id === id);
  if (!workspace) return;
  pendingDeleteId = null;
  pendingWorkspaceDeleteId = id;
  confirmTitle.textContent = "Delete workspace?";
  confirmSubtitle.textContent = "Its services move to another workspace.";
  confirmRemove.textContent = "Delete";
  confirmText.textContent = `Delete “${workspace.name}”? Its services move to another workspace; nothing is deleted except the workspace label and grouping.`;
  confirmDialog.showModal();
  syncOverlay();
}

async function reorderIds(ids: string[], focusId?: string): Promise<void> {
  try {
    const snapshot = await invoke<Snapshot>("reorder_services", { ids });
    applySnapshot(snapshot);
    if (focusId) {
      requestAnimationFrame(() => {
        serviceList
          .querySelector<HTMLElement>(`.service-item[data-id="${CSS.escape(focusId)}"]`)
          ?.focus();
      });
    }
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function reorder(sourceId: string, targetId: string, after: boolean): Promise<void> {
  const ids = visibleServices().map((service) => service.id).filter((id) => id !== sourceId);
  const targetIndex = ids.indexOf(targetId);
  if (targetIndex < 0) return;
  ids.splice(after ? targetIndex + 1 : targetIndex, 0, sourceId);
  await reorderIds(ids, sourceId);
}

function moveServiceBy(sourceId: string, delta: number): void {
  const services = visibleServices();
  const index = services.findIndex((service) => service.id === sourceId);
  const target = index + delta;
  if (index < 0 || target < 0 || target >= services.length) return;
  const ids = services.map((service) => service.id);
  const [moved] = ids.splice(index, 1);
  ids.splice(target, 0, moved);
  void reorderIds(ids, sourceId);
}

async function moveServiceToWorkspace(
  serviceId: string,
  workspaceId: string,
): Promise<void> {
  try {
    const snapshot = await invoke<Snapshot>("move_service_to_workspace", {
      id: serviceId,
      workspaceId,
    });
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function reorderWorkspaces(ids: string[], focusId?: string): Promise<void> {
  try {
    const snapshot = await invoke<Snapshot>("reorder_workspaces", { ids });
    applySnapshot(snapshot);
    if (focusId) {
      requestAnimationFrame(() => {
        workspaceList
          .querySelector<HTMLElement>(
            `[data-workspace-grip][data-id="${CSS.escape(focusId)}"]`,
          )
          ?.focus();
      });
    }
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function nav(command: string): Promise<void> {
  try {
    const result = await invoke<Snapshot | undefined>(command);
    if (result && Array.isArray(result.services)) applySnapshot(result);
  } catch (error) {
    showError(errorMessage(error));
  }
}

function flashCopied(): void {
  copyButton.classList.add("copied");
  copyButton.title = "Copied";
  window.clearTimeout(copiedTimer);
  copiedTimer = window.setTimeout(() => {
    copyButton.classList.remove("copied");
    copyButton.title = "Copy URL";
  }, 1400);
}

async function copyUrl(): Promise<void> {
  try {
    await invoke<string>("copy_active_url");
    flashCopied();
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function openExternal(): Promise<void> {
  try {
    await invoke("open_active_external");
  } catch (error) {
    showError(errorMessage(error));
  }
}

/* -------------------------------------------------------------------------- */
/* Drag to reorder                                                            */
/* -------------------------------------------------------------------------- */

function clearDropMarkers(): void {
  serviceList
    .querySelectorAll(".drop-above, .drop-below")
    .forEach((el) => el.classList.remove("drop-above", "drop-below"));
}

function updateDragGhost(clientX: number, clientY: number): void {
  if (!dragGhost) return;
  dragGhost.style.transform = `translate3d(${clientX - dragOffsetX}px, ${
    clientY - dragOffsetY
  }px, 0)`;
}

function updateDropTarget(clientY: number): void {
  clearDropMarkers();
  dropTargetId = null;
  dropAfter = false;

  const items = Array.from(
    serviceList.querySelectorAll<HTMLElement>(".service-item"),
  ).filter((item) => item.dataset.id && item.dataset.id !== dragId);
  if (items.length === 0) return;

  const before = items.find((item) => {
    const rect = item.getBoundingClientRect();
    return clientY < rect.top + rect.height / 2;
  });
  if (before?.dataset.id) {
    dropTargetId = before.dataset.id;
    dropAfter = false;
    before.classList.add("drop-above");
    return;
  }

  const last = items[items.length - 1];
  if (last?.dataset.id) {
    dropTargetId = last.dataset.id;
    dropAfter = true;
    last.classList.add("drop-below");
  }
}

function autoScrollDuringDrag(): void {
  dragScrollFrame = 0;
  if (!dragId) return;
  const rect = serviceList.getBoundingClientRect();
  const edge = 30;
  let delta = 0;
  if (dragLastClientY < rect.top + edge && serviceList.scrollTop > 0) {
    delta = -Math.ceil((rect.top + edge - dragLastClientY) / 2.5);
  } else if (
    dragLastClientY > rect.bottom - edge &&
    serviceList.scrollTop + serviceList.clientHeight < serviceList.scrollHeight
  ) {
    delta = Math.ceil((dragLastClientY - (rect.bottom - edge)) / 2.5);
  }
  if (delta !== 0) {
    serviceList.scrollTop += Math.max(-12, Math.min(12, delta));
    updateDropTarget(dragLastClientY);
  }
  dragScrollFrame = requestAnimationFrame(autoScrollDuringDrag);
}



function beginServiceDrag(item: HTMLElement, event: MouseEvent): void {
  const id = item.dataset.id;
  if (!id) return;
  dragId = id;
  dragLastClientY = event.clientY;
  item.classList.add("dragging");
  serviceList.classList.add("reordering");
  document.body.classList.add("service-reordering");

  const rect = item.getBoundingClientRect();
  const ghost = item.cloneNode(true) as HTMLElement;
  ghost.classList.remove("active", "dragging", "drop-above", "drop-below");
  ghost.classList.add("drag-ghost");
  ghost.removeAttribute("data-id");
  ghost.removeAttribute("tabindex");
  ghost.removeAttribute("title");
  ghost.setAttribute("aria-hidden", "true");
  ghost.style.width = `${rect.width}px`;
  ghost.style.height = `${rect.height}px`;
  dragGhost = ghost;
  app.append(ghost);
  updateDragGhost(event.clientX, event.clientY);

  dragOverlayHidden = true;
  void invoke("set_overlay_hidden", { hidden: true }).catch(() => undefined);

  updateDropTarget(event.clientY);
  dragScrollFrame = requestAnimationFrame(autoScrollDuringDrag);
}

function resetDrag(): void {
  if (dragScrollFrame) {
    cancelAnimationFrame(dragScrollFrame);
    dragScrollFrame = 0;
  }
  dragCandidate = null;
  dragId = null;
  dropTargetId = null;
  dropAfter = false;
  dragGhost?.remove();
  dragGhost = null;
  serviceList.classList.remove("reordering");
  document.body.classList.remove("service-reordering");
  serviceList.querySelector(".dragging")?.classList.remove("dragging");
  clearDropMarkers();
  if (dragOverlayHidden) {
    dragOverlayHidden = false;
    syncOverlay();
  }
}

function finishDrag(cancelled: boolean): void {
  const wasDragging = Boolean(dragId);
  const sourceId = dragId;
  const targetId = dropTargetId;
  const after = dropAfter;
  resetDrag();
  if (!wasDragging || cancelled) return;
  suppressServiceClickUntil = performance.now() + 350;
  if (sourceId && targetId) void reorder(sourceId, targetId, after);
}

/* -------------------------------------------------------------------------- */
/* Templates                                                                  */
/* -------------------------------------------------------------------------- */

const TEMPLATE_BY_ID = new Map(
  FERDIUM_TEMPLATES.map((template, index) => [template.source, index]),
);
const POPULAR_TEMPLATE_INDEXES = POPULAR_TEMPLATE_IDS.map((id) =>
  TEMPLATE_BY_ID.get(id),
).filter((index): index is number => index !== undefined);

interface TemplateEntry {
  template: Template;
  index: number;
}

function popularTemplateEntries(): TemplateEntry[] {
  return POPULAR_TEMPLATE_INDEXES.map((index) => ({
    template: FERDIUM_TEMPLATES[index],
    index,
  }));
}

function templateMarkup(entries: TemplateEntry[]): string {
  return entries
    .map(({ template, index }) => {
      const missing = template.url ? "" : '<span class="template-needs-url">URL</span>';
      return `
      <button type="button" class="template-card" data-template-index="${index}" title="Add ${esc(
        template.name,
      )}">
        <span class="template-icon">${esc(initialOf(template.name))}</span>
        <span class="template-meta">
          <span class="template-name">${esc(template.name)}${missing}</span>
          <span class="template-host">${esc(
            template.url ? hostOf(template.url) : "Needs team/server URL",
          )}</span>
        </span>
      </button>`;
    })
    .join("");
}

function renderTemplateList(): void {
  const query = templateSearch.value.trim().toLowerCase();
  let entries: TemplateEntry[];

  if (query) {
    entries = FERDIUM_TEMPLATES.map((template, index) => ({ template, index })).filter(
      ({ template }) =>
        `${template.name} ${template.source} ${template.url}`
          .toLowerCase()
          .includes(query),
    );
  } else {
    const popular = popularTemplateEntries();
    const popularSet = new Set(popular.map((entry) => entry.index));
    const rest = FERDIUM_TEMPLATES.map((template, index) => ({ template, index })).filter(
      (entry) => !popularSet.has(entry.index),
    );
    entries = [...popular, ...rest];
  }

  templateList.innerHTML = templateMarkup(entries);
  templateCount.textContent = query
    ? `${entries.length} match${entries.length === 1 ? "" : "es"}`
    : `${FERDIUM_TEMPLATES.length} services`;
}

/* -------------------------------------------------------------------------- */
/* Workspaces                                                                 */
/* -------------------------------------------------------------------------- */

function renderWorkspaceUi(): void {
  const current = state.workspaces.find(
    (workspace) => workspace.id === state.activeWorkspaceId,
  );
  workspaceCurrent.textContent = current?.name ?? "Workspace";

  if (!workspacesDialog.open) return;

  const canDelete = state.workspaces.length > 1;
  workspaceList.innerHTML = state.workspaces
    .map((workspace) => {
      const active = workspace.id === state.activeWorkspaceId;
      const services = state.services.filter(
        (service) => service.workspaceId === workspace.id,
      );
      const chips = services
        .map((service) => {
          const icon = state.icons[service.id];
          const iconMarkup = icon
            ? `<img src="${esc(icon)}" alt="" draggable="false" />`
            : esc(initialOf(service.name));
          const activeService = service.id === state.activeServiceId;
          return `<div class="workspace-chip${activeService ? " active" : ""}" data-workspace-service="${esc(
            service.id,
          )}" title="${esc(service.name)}">
            <span class="workspace-chip-icon${icon ? " has-icon" : ""}" style="--h:${hueOf(
              service.id,
            )}">${iconMarkup}</span>
            <span class="workspace-chip-name">${esc(service.name)}</span>
          </div>`;
        })
        .join("");
      const empty =
        services.length === 0
          ? '<span class="workspace-empty">No services — drag one here</span>'
          : "";
      return `<div class="workspace-card${active ? " active" : ""}" data-workspace-id="${esc(
        workspace.id,
      )}">
        <div class="workspace-card-head">
          <span class="workspace-grip" role="button" tabindex="0" data-workspace-grip data-id="${esc(
            workspace.id,
          )}" title="Drag to reorder workspace · ${altName()}+↑/↓" aria-label="Drag to reorder ${esc(
            workspace.name,
          )}">${ICONS.grip}</span>
          <button type="button" class="workspace-switch" data-workspace-action="switch" data-id="${esc(
            workspace.id,
          )}">
            <span class="workspace-name">${esc(workspace.name)}${
              active ? '<span class="workspace-active">active</span>' : ""
            }</span>
            <span class="workspace-meta">${services.length} service${
              services.length === 1 ? "" : "s"
            }</span>
          </button>
          <span class="workspace-actions">
            <button type="button" class="mini-btn" data-workspace-action="rename" data-id="${esc(
              workspace.id,
            )}" title="Rename workspace">${ICONS.edit}</button>
            <button type="button" class="mini-btn" data-workspace-action="delete" data-id="${esc(
              workspace.id,
            )}" title="${
              canDelete ? "Delete workspace" : "Keep at least one workspace"
            }"${canDelete ? "" : " disabled"}>${ICONS.trash}</button>
          </span>
        </div>
        <div class="workspace-services" data-workspace-drop="${esc(
          workspace.id,
        )}">${chips}${empty}</div>
      </div>`;
    })
    .join("");
}

function clearWorkspaceDropMarkers(): void {
  workspaceList
    .querySelectorAll(".drop-target, .drop-above, .drop-below")
    .forEach((el) =>
      el.classList.remove("drop-target", "drop-above", "drop-below"),
    );
}

function cleanupWorkspaceDrag(): void {
  const drag = workspaceDrag;
  if (drag?.ghost) drag.ghost.remove();
  drag?.source.classList.remove("dragging");
  workspaceDrag = null;
  clearWorkspaceDropMarkers();
  document.body.classList.remove("workspace-reordering");
}

function finishWorkspaceDrag(): void {
  const drag = workspaceDrag;
  if (!drag) return;
  const dragging = Boolean(drag.ghost);
  const kind = drag.kind;
  const id = drag.id;
  const fromWorkspaceId = drag.fromWorkspaceId;
  const targetId = drag.targetId;
  const after = drag.after;
  cleanupWorkspaceDrag();
  if (!dragging || !targetId) return;
  if (kind === "service") {
    if (targetId !== fromWorkspaceId) {
      void moveServiceToWorkspace(id, targetId);
    }
  } else {
    const ids = state.workspaces
      .map((workspace) => workspace.id)
      .filter((workspaceId) => workspaceId !== id);
    const targetIndex = ids.indexOf(targetId);
    if (targetIndex < 0) return;
    ids.splice(after ? targetIndex + 1 : targetIndex, 0, id);
    void reorderWorkspaces(ids);
  }
}

function updateWorkspaceDropTarget(
  drag: WorkspaceDragState,
  clientX: number,
  clientY: number,
): void {
  clearWorkspaceDropMarkers();
  drag.targetId = null;
  drag.after = false;
  const cards = Array.from(
    workspaceList.querySelectorAll<HTMLElement>(".workspace-card"),
  );

  if (drag.kind === "service") {
    const card = cards.find((item) => {
      const rect = item.getBoundingClientRect();
      return (
        clientX >= rect.left &&
        clientX <= rect.right &&
        clientY >= rect.top &&
        clientY <= rect.bottom
      );
    });
    if (
      card?.dataset.workspaceId &&
      card.dataset.workspaceId !== drag.fromWorkspaceId
    ) {
      drag.targetId = card.dataset.workspaceId;
      card.classList.add("drop-target");
    }
  } else {
    const others = cards.filter((card) => card.dataset.workspaceId !== drag.id);
    if (others.length > 0) {
      const before = others.find((card) => {
        const rect = card.getBoundingClientRect();
        return clientY < rect.top + rect.height / 2;
      });
      if (before?.dataset.workspaceId) {
        drag.targetId = before.dataset.workspaceId;
        drag.after = false;
        before.classList.add("drop-above");
      } else {
        const last = others[others.length - 1];
        if (last?.dataset.workspaceId) {
          drag.targetId = last.dataset.workspaceId;
          drag.after = true;
          last.classList.add("drop-below");
        }
      }
    }
  }

  const body = workspacesDialog.querySelector<HTMLElement>(".dialog-body");
  if (body) {
    const rect = body.getBoundingClientRect();
    if (clientY < rect.top + 28) body.scrollTop -= 10;
    else if (clientY > rect.bottom - 28) body.scrollTop += 10;
  }
}

function openWorkspacesDialog(): void {
  closeServiceMenu(false);
  cleanupWorkspaceDrag();
  workspaceNameInput.value = "";
  workspacesDialog.showModal();
  renderWorkspaceUi();
  syncOverlay();
  requestAnimationFrame(() => workspaceNameInput.focus());
}

async function switchWorkspace(id: string): Promise<void> {
  if (id === state.activeWorkspaceId) {
    workspacesDialog.close();
    syncOverlay();
    return;
  }
  try {
    const snapshot = await invoke<Snapshot>("switch_workspace", { id });
    applySnapshot(snapshot);
    workspacesDialog.close();
    syncOverlay();
  } catch (error) {
    showError(errorMessage(error));
  }
}

async function createWorkspace(): Promise<void> {
  const name = workspaceNameInput.value.trim();
  if (!name) {
    workspaceNameInput.focus();
    return;
  }
  workspaceCreate.disabled = true;
  try {
    const snapshot = await invoke<Snapshot>("save_workspace", {
      id: null,
      name,
    });
    applySnapshot(snapshot);
    workspaceNameInput.value = "";
    renderWorkspaceUi();
  } catch (error) {
    showError(errorMessage(error));
  } finally {
    workspaceCreate.disabled = false;
  }
}

function renameWorkspace(id: string): void {
  const workspace = state.workspaces.find((item) => item.id === id);
  if (!workspace) return;
  pendingWorkspaceRenameId = id;
  workspaceRenameName.value = workspace.name;
  workspaceRenameDialog.showModal();
  syncOverlay();
  requestAnimationFrame(() => {
    workspaceRenameName.focus();
    workspaceRenameName.select();
  });
}

async function saveWorkspaceRename(): Promise<void> {
  const id = pendingWorkspaceRenameId;
  if (!id) return;
  const name = workspaceRenameName.value.trim();
  if (!name) {
    workspaceRenameName.focus();
    return;
  }
  workspaceRenameSave.disabled = true;
  try {
    const snapshot = await invoke<Snapshot>("save_workspace", { id, name });
    applySnapshot(snapshot);
    pendingWorkspaceRenameId = null;
    workspaceRenameDialog.close();
    syncOverlay();
    renderWorkspaceUi();
  } catch (error) {
    showError(errorMessage(error));
  } finally {
    workspaceRenameSave.disabled = false;
  }
}

/* -------------------------------------------------------------------------- */
/* Quick switch                                                               */
/* -------------------------------------------------------------------------- */

function fuzzyScore(query: string, text: string): number | null {
  const q = query.toLowerCase().trim();
  if (!q) return 0;
  const target = text.toLowerCase();
  let index = 0;
  let score = 0;
  let streak = 0;
  for (const char of q) {
    const found = target.indexOf(char, index);
    if (found < 0) return null;
    score += 8;
    if (found === index) {
      streak += 1;
      score += streak * 4;
    } else {
      streak = 0;
    }
    score -= Math.min(6, found - index);
    index = found + 1;
  }
  return score - target.length * 0.05;
}

interface QuickAction {
  key: string;
  label: string;
  hint: string;
  keywords: string;
  icon: string;
  status: string;
  run: () => void | Promise<void>;
}

interface QuickSwitchEntry {
  key: string;
  score: number;
  recent: boolean;
  service?: Service;
  action?: QuickAction;
}

function quickActions(): QuickAction[] {
  const actions: QuickAction[] = [];
  actions.push({
    key: "dnd",
    label: state.settings.globalDnd
      ? "Turn off Do Not Disturb"
      : "Turn on Do Not Disturb",
    hint: "Notifications",
    keywords: "dnd focus mute notifications do not disturb",
    icon: QUICK_ICONS.dnd,
    status: state.settings.globalDnd ? "On" : "Off",
    run: async () => {
      const snapshot = await invoke<Snapshot>("set_global_dnd", {
        enabled: !state.settings.globalDnd,
      });
      applySnapshot(snapshot);
    },
  });
  actions.push({
    key: "hibernate-inactive",
    label: "Hibernate inactive services",
    hint: "Memory",
    keywords: "sleep memory free unload inactive services",
    icon: QUICK_ICONS.hibernate,
    status: "Memory",
    run: async () => {
      const snapshot = await invoke<Snapshot>("hibernate_inactive");
      applySnapshot(snapshot);
    },
  });
  for (const workspace of state.workspaces) {
    if (workspace.id === state.activeWorkspaceId) continue;
    actions.push({
      key: `workspace:${workspace.id}`,
      label: `Switch to ${workspace.name}`,
      hint: "Workspace",
      keywords: `workspace switch ${workspace.name}`,
      icon: QUICK_ICONS.workspace,
      status: "Workspace",
      run: async () => {
        const snapshot = await invoke<Snapshot>("switch_workspace", {
          id: workspace.id,
        });
        applySnapshot(snapshot);
      },
    });
  }
  actions.push({
    key: "settings",
    label: "Open Settings",
    hint: "Appearance, memory, notifications",
    keywords: "preferences options configure settings",
    icon: QUICK_ICONS.settings,
    status: "Action",
    run: () => openSettingsDialog(),
  });
  actions.push({
    key: "workspaces",
    label: "Manage Workspaces",
    hint: "Create, rename, and reorder workspaces",
    keywords: "workspaces organize rename delete reorder",
    icon: QUICK_ICONS.workspace,
    status: "Action",
    run: () => openWorkspacesDialog(),
  });
  actions.push({
    key: "add-service",
    label: "Add Service",
    hint: "Pick a preset or enter a URL",
    keywords: "new add create service app",
    icon: QUICK_ICONS.add,
    status: "Action",
    run: () => openServiceDialog(),
  });
  actions.push({
    key: "memory",
    label: "Open Memory Governor",
    hint: "Memory pressure and loaded services",
    keywords: "memory governor status ram",
    icon: QUICK_ICONS.memory,
    status: "Action",
    run: () => openMemoryDialog(),
  });
  actions.push({
    key: "downloads",
    label: "Open Downloads",
    hint: `Recent files and ${revealLabel()}`,
    keywords: `downloads files ${isWindows ? "explorer" : "finder"} transfers`,
    icon: QUICK_ICONS.downloads,
    status: "Action",
    run: () => openDownloadsDialog(),
  });
  actions.push({
    key: "toggle-sidebar",
    label: state.ui.sidebarCollapsed ? "Expand Sidebar" : "Collapse Sidebar",
    hint: "Layout",
    keywords: "sidebar rail expand collapse toggle layout",
    icon: QUICK_ICONS.sidebar,
    status: "Layout",
    run: () => void toggleSidebar(),
  });
  actions.push({
    key: "check-updates",
    label: "Check for Updates",
    hint: "GitHub Releases",
    keywords: "update upgrade version release",
    icon: QUICK_ICONS.updates,
    status: "Action",
    run: () => checkForUpdates(true, true),
  });
  return actions;
}

function quickSwitchEntries(): QuickSwitchEntry[] {
  const query = quickSwitchInput.value.trim();
  const recentIds = state.ui.recentServiceIds ?? [];
  const recentSet = new Set(recentIds);

  const serviceEntries: QuickSwitchEntry[] = visibleServices()
    .map((service) => {
      let score = 0;
      if (query) {
        const name = fuzzyScore(query, service.name);
        const host = fuzzyScore(query, hostOf(service.url));
        score = Math.max(name ?? -Infinity, host ?? -Infinity);
      }
      return {
        key: `svc:${service.id}`,
        service,
        recent: recentSet.has(service.id),
        score,
      };
    })
    .filter((entry) => !query || Number.isFinite(entry.score));

  const actionEntries: QuickSwitchEntry[] = quickActions()
    .map((action) => {
      let score = 0;
      if (query) {
        const label = fuzzyScore(query, action.label);
        const hint = fuzzyScore(query, action.hint);
        const keywords = fuzzyScore(query, action.keywords);
        score = Math.max(
          label ?? -Infinity,
          hint ?? -Infinity,
          keywords ?? -Infinity,
        );
      }
      return {
        key: `act:${action.key}`,
        action,
        recent: false,
        score,
      };
    })
    .filter((entry) => !query || Number.isFinite(entry.score));

  const entryLabel = (entry: QuickSwitchEntry): string =>
    entry.service?.name ?? entry.action?.label ?? "";

  if (query) {
    return [...serviceEntries, ...actionEntries].sort(
      (a, b) =>
        b.score - a.score ||
        Number(b.recent) - Number(a.recent) ||
        entryLabel(a).localeCompare(entryLabel(b)),
    );
  }

  const remaining = new Map(
    serviceEntries.map((entry) => [entry.service!.id, entry]),
  );
  const ordered: QuickSwitchEntry[] = [];
  for (const id of recentIds) {
    const entry = remaining.get(id);
    if (entry) {
      entry.recent = true;
      ordered.push(entry);
      remaining.delete(id);
    }
  }
  for (const entry of serviceEntries) {
    if (remaining.has(entry.service!.id)) ordered.push(entry);
  }
  ordered.push(...actionEntries);
  return ordered;
}

function quickSwitchState(service: Service): { label: string; className: string } {
  if (isCrashed(service.id)) return { label: "Needs reload", className: "crashed" };
  if (service.id === state.activeServiceId) return { label: "Active", className: "active" };
  if (isSleeping(service.id)) return { label: "Sleeping", className: "sleeping" };
  if (isLoaded(service.id)) return { label: "Awake", className: "awake" };
  return { label: "Idle", className: "idle" };
}

function renderQuickSwitch(): void {
  const entries = quickSwitchEntries();
  quickSwitchItems = entries.map((entry) => entry.key);
  if (quickSwitchSelected >= quickSwitchItems.length) {
    quickSwitchSelected = Math.max(0, quickSwitchItems.length - 1);
  }

  if (!entries.length) {
    quickSwitchList.innerHTML = `<div class="quick-switch-empty">Nothing matches “${esc(
      quickSwitchInput.value.trim(),
    )}”.</div>`;
    return;
  }

  quickSwitchList.innerHTML = entries
    .map((entry, index) => {
      const selected = index === quickSwitchSelected;
      if (entry.action) {
        const action = entry.action;
        return `<button type="button" class="quick-switch-row quick-switch-action${
          selected ? " selected" : ""
        }" data-quick-key="${esc(entry.key)}" role="option" aria-selected="${selected}">
          <span class="qs-icon qs-action-icon">${action.icon}</span>
          <span class="qs-main">
            <span class="qs-name">${esc(action.label)}</span>
            <span class="qs-host">${esc(action.hint)}</span>
          </span>
          <span class="qs-side"><span class="qs-action-kind">${esc(
            action.status,
          )}</span></span>
        </button>`;
      }

      const service = entry.service!;
      const icon = state.icons[service.id];
      const iconMarkup = icon
        ? `<img src="${esc(icon)}" alt="" />`
        : esc(initialOf(service.name));
      const unread = state.unread[service.id];
      const unreadMarkup =
        unread && (unread.count > 0 || (unread.dot && service.showDotBadge))
          ? `<span class="qs-unread">${
              unread.count > 0 ? (unread.count > 99 ? "99+" : String(unread.count)) : "•"
            }</span>`
          : "";
      const status = quickSwitchState(service);
      return `<button type="button" class="quick-switch-row${
        selected ? " selected" : ""
      }" data-quick-key="${esc(entry.key)}" role="option" aria-selected="${selected}">
        <span class="qs-icon${icon ? " has-icon" : ""}" style="--h:${hueOf(service.id)}">${iconMarkup}</span>
        <span class="qs-main">
          <span class="qs-name">${esc(service.name)}${
            entry.recent ? '<span class="qs-recent">recent</span>' : ""
          }</span>
          <span class="qs-host">${esc(hostOf(service.url))}</span>
        </span>
        <span class="qs-side">
          ${unreadMarkup}
          <span class="qs-state ${status.className}">${status.label}</span>
          <span class="qs-policy ${service.notificationPolicy}">${service.notificationPolicy}</span>
        </span>
      </button>`;
    })
    .join("");

  quickSwitchList
    .querySelector<HTMLElement>(".quick-switch-row.selected")
    ?.scrollIntoView({ block: "nearest" });
}

function openQuickSwitch(): void {
  if (quickSwitchDialog.open) {
    quickSwitchInput.focus();
    quickSwitchInput.select();
    return;
  }
  if (DIALOGS.some((dialog) => dialog.open && dialog !== quickSwitchDialog)) return;

  closeServiceMenu(false);
  quickSwitchInput.value = "";
  quickSwitchSelected = 0;
  renderQuickSwitch();
  quickSwitchDialog.showModal();
  syncOverlay();
  requestAnimationFrame(() => quickSwitchInput.focus());
}

function closeQuickSwitch(): void {
  if (quickSwitchDialog.open) quickSwitchDialog.close();
  syncOverlay();
}

function toggleQuickSwitch(): void {
  if (quickSwitchDialog.open) {
    quickSwitchInput.focus();
    quickSwitchInput.select();
    return;
  }
  openQuickSwitch();
}

async function chooseQuickSwitch(selection: string): Promise<void> {
  closeQuickSwitch();
  if (selection.startsWith("act:")) {
    const key = selection.slice(4);
    const action = quickActions().find((item) => item.key === key);
    if (!action) return;
    try {
      await action.run();
    } catch (error) {
      showError(errorMessage(error));
    }
    return;
  }
  if (!selection.startsWith("svc:")) return;
  const id = selection.slice(4);
  try {
    const snapshot = await invoke<Snapshot>("activate_service", { id });
    applySnapshot(snapshot);
  } catch (error) {
    showError(errorMessage(error));
  }
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${
    units[unit]
  }`;
}

function updateDownloadBadge(): void {
  const active = downloads.filter((item) => item.status === "downloading").length;
  const total = active + unseenDownloadIds.size;
  downloadBadge.textContent = total > 0 ? String(total) : "";
  downloadBadge.classList.toggle("hidden", total === 0);
  downloadBadge.classList.toggle("pulsing", active > 0);
}

function renderDownloads(): void {
  updateDownloadBadge();
  if (!downloadsDialog.open) return;

  if (downloads.length === 0) {
    downloadList.innerHTML =
      '<div class="download-empty">Downloads will appear here.</div>';
    return;
  }

  downloadList.innerHTML = downloads
    .map((item) => {
      const statusText =
        item.status === "downloading"
          ? "Downloading…"
          : item.status === "completed"
            ? "Completed"
            : "Failed";
      const metaParts = [item.host, statusText];
      if (item.status !== "failed" && item.bytes > 0) {
        metaParts.push(formatBytes(item.bytes));
      }
      const progress =
        item.status === "downloading"
          ? '<span class="download-progress"><span></span></span>'
          : "";
      const action =
        item.status === "completed"
          ? `<button type="button" class="download-action" data-download-reveal="${esc(
              item.id,
            )}">${revealLabel()}</button>`
          : "";
      return `<div class="download-row ${item.status}">
        <span class="download-icon">${QUICK_ICONS.downloads}</span>
        <span class="download-main">
          <span class="download-name" title="${esc(item.filename)}">${esc(
            item.filename,
          )}</span>
          <span class="download-meta${
            item.status === "failed" ? " failed" : ""
          }">${esc(metaParts.filter(Boolean).join(" · "))}</span>
          ${progress}
        </span>
        ${action}
      </div>`;
    })
    .join("");
}

function handleDownloadsChanged(next: DownloadEntry[]): void {
  const previous = new Map(downloads.map((item) => [item.id, item.status]));
  for (const item of next) {
    if (
      item.status !== "downloading" &&
      previous.get(item.id) === "downloading" &&
      !downloadsDialog.open
    ) {
      unseenDownloadIds.add(item.id);
    }
  }
  downloads = next;
  renderDownloads();
}

async function refreshDownloads(): Promise<void> {
  try {
    downloads = await invoke<DownloadEntry[]>("get_downloads");
    renderDownloads();
  } catch (error) {
    console.warn("Could not load downloads", error);
  }
}

function openDownloadsDialog(): void {
  closeServiceMenu(false);
  unseenDownloadIds.clear();
  downloadsDialog.showModal();
  renderDownloads();
  syncOverlay();
  void refreshDownloads();
}

/* -------------------------------------------------------------------------- */
/* Events                                                                     */
/* -------------------------------------------------------------------------- */

function wireEvents(): void {
  byId("sidebar-foot-toggle").addEventListener("click", () => void toggleSidebar());
  byId("add-service").addEventListener("click", () => openServiceDialog());
  templateSearch.addEventListener("input", renderTemplateList);

  openWorkspaces.addEventListener("click", () => openWorkspacesDialog());
  workspaceCreate.addEventListener("click", () => void createWorkspace());
  byId<HTMLFormElement>("workspace-rename-form").addEventListener(
    "submit",
    (event) => {
      event.preventDefault();
      void saveWorkspaceRename();
    },
  );
  workspaceNameInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      void createWorkspace();
    }
  });
  workspaceList.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-workspace-action]",
    );
    if (!button?.dataset.id) return;
    if (button.dataset.workspaceAction === "switch") {
      void switchWorkspace(button.dataset.id);
    } else if (button.dataset.workspaceAction === "rename") {
      renameWorkspace(button.dataset.id);
    } else if (button.dataset.workspaceAction === "delete") {
      askDeleteWorkspace(button.dataset.id);
    }
  });

  workspaceList.addEventListener("mousedown", (event) => {
    if (event.button !== 0 || !workspacesDialog.open) return;
    const target = event.target as HTMLElement;

    const grip = target.closest<HTMLElement>("[data-workspace-grip]");
    if (grip?.dataset.id) {
      const card = grip.closest<HTMLElement>(".workspace-card");
      if (!card) return;
      event.preventDefault();
      cleanupWorkspaceDrag();
      const rect = card.getBoundingClientRect();
      workspaceDrag = {
        kind: "workspace",
        id: grip.dataset.id,
        fromWorkspaceId: grip.dataset.id,
        source: card,
        startX: event.clientX,
        startY: event.clientY,
        offsetX: event.clientX - rect.left,
        offsetY: event.clientY - rect.top,
        ghost: null,
        targetId: null,
        after: false,
      };
      return;
    }

    const chip = target.closest<HTMLElement>(".workspace-chip");
    if (chip?.dataset.workspaceService) {
      const card = chip.closest<HTMLElement>(".workspace-card");
      const workspaceId = card?.dataset.workspaceId;
      if (!workspaceId) return;
      event.preventDefault();
      cleanupWorkspaceDrag();
      const rect = chip.getBoundingClientRect();
      workspaceDrag = {
        kind: "service",
        id: chip.dataset.workspaceService,
        fromWorkspaceId: workspaceId,
        source: chip,
        startX: event.clientX,
        startY: event.clientY,
        offsetX: event.clientX - rect.left,
        offsetY: event.clientY - rect.top,
        ghost: null,
        targetId: null,
        after: false,
      };
    }
  });

  window.addEventListener(
    "mousemove",
    (event) => {
      const drag = workspaceDrag;
      if (!drag) return;
      if (drag.ghost && (event.buttons & 1) === 0) {
        finishWorkspaceDrag();
        return;
      }
      if (!drag.ghost) {
        if (
          Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < 6
        ) {
          return;
        }
        const rect = drag.source.getBoundingClientRect();
        const ghost = drag.source.cloneNode(true) as HTMLElement;
        ghost.classList.remove("dragging", "drop-target", "drop-above", "drop-below");
        ghost.classList.add("workspace-drag-ghost");
        ghost.setAttribute("aria-hidden", "true");
        ghost.style.width = `${rect.width}px`;
        if (drag.kind === "service") ghost.style.height = `${rect.height}px`;
        workspacesDialog.append(ghost);
        drag.ghost = ghost;
        drag.source.classList.add("dragging");
        document.body.classList.add("workspace-reordering");
      }
      event.preventDefault();
      drag.ghost.style.transform = `translate3d(${event.clientX - drag.offsetX}px, ${
        event.clientY - drag.offsetY
      }px, 0)`;
      updateWorkspaceDropTarget(drag, event.clientX, event.clientY);
    },
    { passive: false },
  );

  window.addEventListener("mouseup", () => finishWorkspaceDrag());

  window.addEventListener("blur", () => {
    if (workspaceDrag) cleanupWorkspaceDrag();
  });
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && workspaceDrag) {
      event.preventDefault();
      cleanupWorkspaceDrag();
    }
  });
  workspacesDialog.addEventListener("close", () => {
    cleanupWorkspaceDrag();
  });

  workspaceList.addEventListener("keydown", (event) => {
    if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) {
      return;
    }
    const grip = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-workspace-grip]",
    );
    if (!grip?.dataset.id) return;
    event.preventDefault();
    const ids = state.workspaces.map((workspace) => workspace.id);
    const index = ids.indexOf(grip.dataset.id);
    const swap = event.key === "ArrowUp" ? index - 1 : index + 1;
    if (index < 0 || swap < 0 || swap >= ids.length) return;
    [ids[index], ids[swap]] = [ids[swap], ids[index]];
    void reorderWorkspaces(ids, grip.dataset.id);
  });

  quickSwitchInput.addEventListener("input", () => {
    quickSwitchSelected = 0;
    renderQuickSwitch();
  });
  quickSwitchInput.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (quickSwitchItems.length) {
        quickSwitchSelected = (quickSwitchSelected + 1) % quickSwitchItems.length;
        renderQuickSwitch();
      }
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (quickSwitchItems.length) {
        quickSwitchSelected =
          (quickSwitchSelected - 1 + quickSwitchItems.length) % quickSwitchItems.length;
        renderQuickSwitch();
      }
    } else if (event.key === "Enter") {
      event.preventDefault();
      const id = quickSwitchItems[quickSwitchSelected];
      if (id) void chooseQuickSwitch(id);
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeQuickSwitch();
    }
  });
  quickSwitchList.addEventListener("click", (event) => {
    const row = (event.target as HTMLElement).closest<HTMLElement>("[data-quick-key]");
    if (row?.dataset.quickKey) void chooseQuickSwitch(row.dataset.quickKey);
  });
  byId("sidebar-empty-add").addEventListener("click", () => openServiceDialog());

  byId("nav-back").addEventListener("click", () => void nav("go_back"));
  byId("nav-forward").addEventListener("click", () => void nav("go_forward"));
  byId("nav-reload").addEventListener("click", () => void nav("reload_service"));
  byId("nav-home").addEventListener("click", () => void nav("go_home"));
  byId("open-external").addEventListener("click", () => void openExternal());

  urlCopyButton.addEventListener("click", () => void copyUrl());
  copyButton.addEventListener("click", () => void copyUrl());

  serviceList.addEventListener("click", (event) => {
    const target = event.target as HTMLElement;
    const action = target.closest<HTMLElement>("[data-action]");
    if (action) {
      event.stopPropagation();
      const id = action.dataset.id;
      if (action.dataset.action === "edit" && id) {
        const service = state.services.find((item) => item.id === id);
        if (service) openServiceDialog(service);
      } else if (action.dataset.action === "delete" && id) {
        askDelete(id);
      } else if (action.dataset.action === "sleep" && id) {
        void hibernateService(id);
      } else if (action.dataset.action === "reload" && id) {
        void activateService(id);
      } else if (action.dataset.action === "wake" && id) {
        void activateService(id);
      }
      return;
    }

    const item = target.closest<HTMLElement>(".service-item");
    if (item?.dataset.id) void activateService(item.dataset.id);
  });

  serviceList.addEventListener("contextmenu", (event) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>(".service-item");
    if (!item?.dataset.id) return;
    event.preventDefault();
    openServiceMenu(event, item.dataset.id);
  });

  serviceMenu.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-menu-action]",
    );
    const id = menuServiceId;
    if (!button || !id) return;

    const action = button.dataset.menuAction;
    const service = state.services.find((item) => item.id === id);

    if (action === "edit") {
      closeServiceMenu(false);
      if (service) openServiceDialog(service);
      return;
    }
    if (action === "icon") {
      closeServiceMenu(false);
      if (service) openIconDialog(service);
      return;
    }
    if (action === "delete") {
      closeServiceMenu(false);
      askDelete(id);
      return;
    }
    if (action === "move-workspace") {
      const targetWorkspace = button.dataset.workspaceId;
      closeServiceMenu(true);
      if (targetWorkspace) void moveServiceToWorkspace(id, targetWorkspace);
      return;
    }
    if (action === "move-up" || action === "move-down") {
      closeServiceMenu(true);
      moveServiceBy(id, action === "move-up" ? -1 : 1);
      return;
    }

    closeServiceMenu(true);
    if (action === "toggle-sleep") {
      if (isSleeping(id)) void activateService(id);
      else void hibernateService(id);
    } else if (action === "toggle-mute") {
      void toggleMute(id);
    } else if (action === "toggle-toolbar") {
      void toggleToolbarFor(id);
    } else if (action === "refresh-icon") {
      void refreshIcon(id);
    }
  });

  wakeActive.addEventListener("click", () => {
    if (state.activeServiceId) void activateService(state.activeServiceId);
  });

  reloadCrashed.addEventListener("click", () => void nav("reload_service"));
  openCrashedBrowser.addEventListener("click", () => void openExternal());

  serviceList.addEventListener("keydown", (event) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>(".service-item");
    if (!item?.dataset.id) return;
    const id = item.dataset.id;

    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void activateService(id);
      return;
    }

    if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      const services = visibleServices();
      const index = services.findIndex((service) => service.id === id);
      const swapIndex = event.key === "ArrowUp" ? index - 1 : index + 1;
      if (index < 0 || swapIndex < 0 || swapIndex >= services.length) return;
      const ids = services.map((service) => service.id);
      [ids[index], ids[swapIndex]] = [ids[swapIndex], ids[index]];
      void reorderIds(ids, id);
    }
  });

  document.addEventListener("mousedown", (event) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (!target) return;
    if (
      target.closest(
        "button, a, input, textarea, select, label, summary, [contenteditable='true']",
      )
    ) {
      return;
    }
    if (target.closest(".service-item")) return;
    const tabbable = target.closest<HTMLElement>("[tabindex]");
    if (tabbable && tabbable.getAttribute("tabindex") !== "-1") return;
    if (!target.closest("[data-drag-region]")) return;
    event.preventDefault();
    void invoke("begin_window_drag", { doubleClick: event.detail === 2 }).catch((error) => {
      console.warn("Could not start window drag", error);
    });
  });

  serviceList.addEventListener("mousedown", (event) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement;
    if (target.closest("button, a, input, textarea, select, [data-action]")) return;
    const item = target.closest<HTMLElement>(".service-item");
    if (!item?.dataset.id || !serviceList.contains(item)) return;
    if (!serviceMenu.classList.contains("hidden")) closeServiceMenu(false);

    dragCandidate = item;
    dragStartX = event.clientX;
    dragStartY = event.clientY;
    dragLastClientY = event.clientY;
    const rect = item.getBoundingClientRect();
    dragOffsetX = event.clientX - rect.left;
    dragOffsetY = event.clientY - rect.top;
  });

  window.addEventListener(
    "mousemove",
    (event) => {
      if (!dragCandidate && !dragId) return;
      if (dragId && (event.buttons & 1) === 0) {
        finishDrag(false);
        return;
      }
      if (!dragId) {
        if (!dragCandidate) return;
        if (Math.hypot(event.clientX - dragStartX, event.clientY - dragStartY) < 6) {
          return;
        }
        const candidate = dragCandidate;
        dragCandidate = null;
        beginServiceDrag(candidate, event);
      }
      event.preventDefault();
      dragLastClientY = event.clientY;
      updateDragGhost(event.clientX, event.clientY);
      updateDropTarget(event.clientY);
    },
    { passive: false },
  );

  window.addEventListener("mouseup", () => finishDrag(false));
  window.addEventListener("blur", () => {
    if (dragId || dragCandidate) finishDrag(true);
  });
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && (dragId || dragCandidate)) {
      event.preventDefault();
      finishDrag(true);
    }
  });

  // Swallow the click synthesized after a reorder drag.
  serviceList.addEventListener(
    "click",
    (event) => {
      if (performance.now() >= suppressServiceClickUntil) return;
      event.preventDefault();
      event.stopPropagation();
    },
    true,
  );

  const resizer = byId("sidebar-resizer");
  let resizing = false;

  const startResize = (event: PointerEvent): void => {
    if (state.ui.sidebarCollapsed) return;
    resizing = true;
    resizer.setPointerCapture(event.pointerId);
    document.body.classList.add("resizing");
    // The native service view paints above the shell and would swallow
    // pointer moves as soon as the cursor crosses into the content area.
    // Hide it for the duration of the drag, then restore via syncOverlay().
    void invoke("set_overlay_hidden", { hidden: true }).catch(() => undefined);
    event.preventDefault();
  };

  const onResizeMove = (event: PointerEvent): void => {
    if (!resizing) return;
    const left = byId("sidebar").getBoundingClientRect().left;
    const width = Math.min(360, Math.max(220, event.clientX - left));
    state.ui.sidebarWidth = width;
    app.style.setProperty("--sidebar-w", `${width}px`);
    scheduleBounds();
  };

  const endResize = async (): Promise<void> => {
    if (!resizing) return;
    resizing = false;
    document.body.classList.remove("resizing");

    const bounds = currentBounds();
    lastBoundsKey = boundsKey(bounds);
    try {
      await invoke("set_bounds", { bounds });
      await invoke("set_sidebar", {
        width: Math.round(state.ui.sidebarWidth),
        collapsed: false,
      });
    } catch (error) {
      showError(errorMessage(error));
    }
    syncOverlay();
  };

  resizer.addEventListener("pointerdown", startResize);
  window.addEventListener("pointermove", onResizeMove);
  window.addEventListener("pointerup", () => void endResize());
  window.addEventListener("pointercancel", () => void endResize());
  window.addEventListener("blur", () => {
    if (resizing) void endResize();
    closeServiceMenu();
  });
  resizer.addEventListener("dblclick", () => {
    state.ui.sidebarWidth = 260;
    app.style.setProperty("--sidebar-w", "260px");
    scheduleBounds();
    void invoke("set_sidebar", { width: 260, collapsed: false }).catch(() => undefined);
  });

  serviceForm.addEventListener("submit", (event) => {
    event.preventDefault();
    void saveService();
  });

  serviceForm
    .querySelectorAll<HTMLInputElement>('input[name="uaPreset"]')
    .forEach((input) => input.addEventListener("change", toggleCustomUa));

  serviceUrl.addEventListener("input", updateGoogleHelp);

  googleUseSafari.addEventListener("click", () => {
    setPreset(isWindows ? "chrome" : "safari");
    updateGoogleHelp();
  });

  confirmRemove.addEventListener("click", () => void removeService());

  noticeFix.addEventListener("click", () => void switchActiveServiceToSafari());

  noticeExternal.addEventListener("click", () => {
    void (async () => {
      try {
        await invoke("open_active_external");
        errorDialog.close();
      } catch (error) {
        showError(errorMessage(error));
      }
    })();
  });

  openSettings.addEventListener("click", () => openSettingsDialog());
  exportConfigButton.addEventListener("click", () => {
    configTransferStatus.textContent = "";
    void invoke<string | null>("export_config")
      .then((path) => {
        configTransferStatus.textContent = path
          ? `Exported to ${path}`
          : "Export cancelled.";
      })
      .catch((error: unknown) => showError(errorMessage(error)));
  });
  importConfigButton.addEventListener("click", () => {
    configTransferStatus.textContent = "";
    void invoke<string | null>("import_config")
      .then((path) => {
        if (!path) configTransferStatus.textContent = "Import cancelled.";
      })
      .catch((error: unknown) => showError(errorMessage(error)));
  });
  copyDiagnosticsButton.addEventListener("click", () => {
    diagnosticsStatus.textContent = "";
    void invoke<string>("copy_diagnostics")
      .then(() => {
        diagnosticsStatus.textContent = "Diagnostics copied to the clipboard.";
      })
      .catch((error: unknown) => showError(errorMessage(error)));
  });
  openConfigFolderButton.addEventListener("click", () => {
    diagnosticsStatus.textContent = "";
    void invoke("open_config_folder")
      .then(() => {
        diagnosticsStatus.textContent = "Opened the configuration folder.";
      })
      .catch((error: unknown) => showError(errorMessage(error)));
  });
  checkUpdatesButton.addEventListener("click", () => void checkForUpdates(true));
  installUpdateButton.addEventListener("click", () => void installUpdate());
  accentPresets.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-accent]",
    );
    const id = button?.dataset.accent;
    if (!id) return;
    settingsAccentSelected = id;
    applyAccent(id);
    renderAccentPresets(id);
  });
  settingsDialog.addEventListener("close", () => {
    if (settingsAccentBefore) applyAccent(settingsAccentBefore);
    settingsAccentBefore = null;
    settingsAccentSelected = null;
  });
  openMemory.addEventListener("click", () => openMemoryDialog());
  openDownloads.addEventListener("click", () => openDownloadsDialog());
  openDownloadsFolder.addEventListener("click", () => {
    void invoke("open_downloads_folder").catch((error: unknown) =>
      showError(errorMessage(error)),
    );
  });
  downloadList.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-download-reveal]",
    );
    const id = button?.dataset.downloadReveal;
    if (!id) return;
    void invoke("reveal_download", { id }).catch((error: unknown) =>
      showError(errorMessage(error)),
    );
  });
  settingAutoHibernate.addEventListener("change", syncSettingsControls);
  settingMemoryGuard.addEventListener("change", syncSettingsControls);
  settingDndEnabled.addEventListener("change", syncSettingsControls);
  settingsForm.addEventListener("submit", (event) => {
    event.preventDefault();
    void saveSettings();
  });
  hibernateInactiveButton.addEventListener("click", () => void hibernateInactiveNow());
  memorySleepInactive.addEventListener("click", () => void sleepInactiveFromMemory());
  memoryDialog.addEventListener("close", stopMemoryPolling);

  serviceHibernate.addEventListener("change", updatePolicyHelp);
  serviceKeepLoaded.addEventListener("change", updatePolicyHelp);
  servicePolicy.addEventListener("change", updatePolicyHelp);

  iconForm.addEventListener("submit", (event) => {
    event.preventDefault();
    void saveIcon();
  });
  iconModeGrid.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-icon-mode]",
    );
    if (!button?.dataset.iconMode) return;
    setIconMode(button.dataset.iconMode as IconMode);
  });
  iconFileButton.addEventListener("click", () => iconFileInput.click());
  iconFileInput.addEventListener("change", () => void chooseIconFile());
  iconDialog.addEventListener("close", () => {
    if (pendingIconFile) URL.revokeObjectURL(pendingIconFile.preview);
    pendingIconFile = null;
    syncOverlay();
  });

  emptyTemplates.addEventListener("click", (event) => {
    const card = (event.target as HTMLElement).closest<HTMLElement>("[data-template-index]");
    if (!card) return;
    const template = FERDIUM_TEMPLATES[Number(card.dataset.templateIndex)];
    if (template) openServiceDialog(undefined, template);
  });

  templateList.addEventListener("click", (event) => {
    const card = (event.target as HTMLElement).closest<HTMLElement>("[data-template-index]");
    if (!card) return;
    const template = FERDIUM_TEMPLATES[Number(card.dataset.templateIndex)];
    if (template) applyTemplate(template);
  });

  document.addEventListener("click", (event) => {
    if (
      !serviceMenu.classList.contains("hidden") &&
      !(event.target as HTMLElement).closest("#service-menu")
    ) {
      closeServiceMenu();
    }

    const closer = (event.target as HTMLElement).closest<HTMLElement>("[data-close]");
    if (!closer) return;
    const dialog = document.getElementById(closer.dataset.close ?? "");
    if (dialog instanceof HTMLDialogElement) dialog.close();
  });

  document.addEventListener("keydown", (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      toggleQuickSwitch();
      return;
    }
    if (
      isWindows &&
      (event.metaKey || event.ctrlKey) &&
      !event.shiftKey &&
      !event.altKey &&
      event.key.toLowerCase() === "n"
    ) {
      event.preventDefault();
      openServiceDialog();
      return;
    }
    if (event.key === "Escape" && !serviceMenu.classList.contains("hidden")) {
      event.preventDefault();
      closeServiceMenu();
    }
  });

  for (const dialog of DIALOGS) {
    dialog.addEventListener("close", syncOverlay);
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    });
  }

  byId("sidebar").addEventListener("transitionend", (event) => {
    if ((event as TransitionEvent).propertyName === "width") scheduleBounds();
  });

  window.addEventListener("resize", () => {
    closeServiceMenu();
    scheduleBounds();
  });
}

function wireBackendEvents(): void {
  void listen<ServiceUrlEvent>("service-loading", (event) => {
    markLoading(event.payload.id);
  });

  void listen<ServiceUrlEvent>("service-url", (event) => {
    if (loadingId === event.payload.id) markLoading(null);
    if (event.payload.id !== state.activeServiceId) return;
    if (event.payload.url) {
      state.activeUrl = event.payload.url;
      urlText.textContent = event.payload.url;
      urlText.title = event.payload.url;
      maybeGoogleAccountNotice(event.payload.id, event.payload.url);
    }
  });

  void listen<Snapshot>("state-changed", (event) => {
    applySnapshot(event.payload);
  });

  void listen<UnreadPayload>("unread-changed", (event) => {
    state.unread = event.payload.unread;
    renderSidebar();
  });

  void listen<DownloadsPayload>("downloads-changed", (event) => {
    handleDownloadsChanged(event.payload.downloads);
  });
  void refreshDownloads();

  void listen<UpdateProgress>("update-progress", (event) => {
    const { downloaded, total } = event.payload;
    const text = total
      ? `Downloading update… ${Math.min(100, Math.round((downloaded / total) * 100))}%`
      : `Downloading update… ${Math.round(downloaded / 1024)} KB`;
    updateStatus.textContent = text;
  });

  void listen("check-updates", () => {
    void checkForUpdates(true, true);
  });

  void listen<string>("icon-error", (event) => {
    showError(event.payload);
  });

  void listen("quick-switch", () => {
    toggleQuickSwitch();
  });

  void listen("toggle-sidebar", () => {
    void toggleSidebar();
  });

  void listen("add-service", () => {
    openServiceDialog();
  });
}

/* -------------------------------------------------------------------------- */
/* Boot                                                                       */
/* -------------------------------------------------------------------------- */

async function init(): Promise<void> {
  wireEvents();
  wireBackendEvents();
  emptyTemplates.innerHTML = templateMarkup(popularTemplateEntries());
  renderTemplateList();

  try {
    const initial = await invoke<Snapshot>("get_snapshot");
    applySnapshot(initial);

    await nextFrame();
    await nextFrame();

    const bounds = currentBounds();
    lastBoundsKey = boundsKey(bounds);

    bootOverlay.classList.add("gone");
    window.setTimeout(() => bootOverlay.remove(), 260);

    await invoke("set_overlay_hidden", { hidden: false }).catch(() => undefined);
    const restored = await invoke<Snapshot>("restore_session", { bounds });
    applySnapshot(restored);

    new ResizeObserver(scheduleBounds).observe(content);
    booted = true;

    void invoke<string>("app_version")
      .then((version) => {
        appVersion.textContent = version;
      })
      .catch(() => undefined);

    // Check silently a few seconds after startup; manual checks report errors.
    window.setTimeout(() => void checkForUpdates(false), 12_000);

    // The window-state plugin may restore the saved window size after the
    // shell has already computed its first bounds. Re-apply once now and once
    // after the restore settles so the child view always fills the pane.
    scheduleBounds();
    window.setTimeout(() => {
      lastBoundsKey = "";
      scheduleBounds();
    }, 400);
  } catch (error) {
    bootOverlay.innerHTML = "";
    const label = document.createElement("div");
    label.className = "boot-label";
    label.textContent = `Kestrel could not start: ${errorMessage(error)}`;
    bootOverlay.append(label);
  }
}

void init();
