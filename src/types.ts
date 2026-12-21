export type UaPreset = "default" | "safari" | "chrome" | "custom";
export type IconMode = "auto" | "url" | "file";
export type NotificationPolicy = "live" | "periodic" | "manual";
export type MemoryLevel = "normal" | "warning" | "critical" | "emergency";

export interface Workspace {
  id: string;
  name: string;
}

export interface Service {
  id: string;
  workspaceId: string;
  name: string;
  url: string;
  uaPreset: UaPreset;
  customUserAgent: string;
  profileId: string;
  muted: boolean;
  showDotBadge: boolean;
  iconMode: IconMode;
  iconValue: string;
  hibernateEnabled: boolean;
  keepLoaded: boolean;
  lastUrl: string;
  notificationPolicy: NotificationPolicy;
  hideToolbar: boolean;
  openLinksExternally: boolean;
  badgeSelector: string;
  badgeScript: string;
  customCss: string;
  customCssEnabled: boolean;
  customJs: string;
  customJsEnabled: boolean;
  zoomLevel: number;
  spellcheckEnabled: boolean;
  proxyUrl: string;
}

export interface UiState {
  sidebarWidth: number;
  sidebarCollapsed: boolean;
  recentServiceIds: string[];
}

export interface Settings {
  autoHibernate: boolean;
  idleSeconds: number;
  fullBleed: boolean;
  hibernateOnStartup: boolean;
  suspendInBackground: boolean;
  showDockBadge: boolean;
  launchAtLogin: boolean;
  globalDnd: boolean;
  accentPreset: string;
  maxLoadedInactive: number;
  memoryGuardEnabled: boolean;
  hibernateActiveUnderPressure: boolean;
  periodicIntervalSeconds: number;
  periodicWindowSeconds: number;
  periodicJitterSeconds: number;
  dndEnabled: boolean;
  dndStartMinutes: number;
  dndEndMinutes: number;
}

export interface Unread {
  count: number;
  dot: boolean;
}

export interface Snapshot {
  services: Service[];
  workspaces: Workspace[];
  activeWorkspaceId: string | null;
  ui: UiState;
  settings: Settings;
  activeServiceId: string | null;
  activeUrl: string | null;
  sleepingServiceIds: string[];
  loadedServiceIds: string[];
  crashedServiceIds: string[];
  unread: Record<string, Unread>;
  icons: Record<string, string>;
  error: string | null;
  platform: string;
}

export interface UnreadPayload {
  unread: Record<string, Unread>;
}

export interface GovernorMemory {
  availablePercent: number;
  totalMb: number;
  availableMb: number;
  level: MemoryLevel;
  lastAction: string | null;
  lastActionAt: number | null;
}

export interface GovernorStatus {
  memory: GovernorMemory;
  loadedServiceIds: string[];
  sleepingServiceIds: string[];
  lruOrder: string[];
  mediaPlaying: Record<string, boolean>;
  sleepingReasons: Record<string, string>;
  periodicActive: string | null;
  settings: Settings;
}

export interface ServiceInput {
  id?: string | null;
  workspaceId: string;
  name: string;
  url: string;
  uaPreset: UaPreset;
  customUserAgent: string;
  hibernateEnabled: boolean;
  keepLoaded: boolean;
  notificationPolicy: NotificationPolicy;
  hideToolbar: boolean;
  openLinksExternally: boolean;
  muted: boolean;
  showDotBadge: boolean;
  badgeSelector: string;
  badgeScript: string;
  customCss: string;
  customCssEnabled: boolean;
  customJs: string;
  customJsEnabled: boolean;
  zoomLevel: number;
  spellcheckEnabled: boolean;
  proxyUrl: string;
}

export interface Bounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ServiceUrlEvent {
  id: string;
  url?: string;
}


export interface UpdateInfo {
  currentVersion: string;
  version: string;
  body: string | null;
  date: string | null;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export type DownloadStatus = "downloading" | "completed" | "failed";

export interface DownloadEntry {
  id: string;
  filename: string;
  url: string;
  host: string;
  bytes: number;
  status: DownloadStatus;
  startedAt: number;
  finishedAt: number | null;
}

export interface DownloadsPayload {
  downloads: DownloadEntry[];
}
