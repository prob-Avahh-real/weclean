export type DeleteMode = "trash" | "permanent";

export type CacheCategory =
  | "mini_program"
  | "cache"
  | "logs"
  | "temp"
  | "custom";

export interface ScheduleConfig {
  weekday: number;
  hour: number;
  minute: number;
  enabled: boolean;
}

export interface CleanConfig {
  retention_days: number;
  min_cache_mb: number | null;
  min_free_disk_gb: number | null;
  whitelist_app_ids: string[];
  custom_paths: string[];
  delete_mode: DeleteMode;
  schedule: ScheduleConfig;
}

export interface CategoryBreakdown {
  category: string;
  label: string;
  total_bytes: number;
  deletable_bytes: number;
  file_count: number;
  deletable_count: number;
}

export interface ScanItem {
  path: string;
  category: CacheCategory;
  bytes: number;
  app_id: string | null;
  last_access_unix: number | null;
  disposition: "delete" | "keep_retention" | "keep_whitelist" | "keep_protected";
  root_label: string;
}

export interface ScanReport {
  discovery: {
    platform: string;
    roots: { path: string; label: string; exists: boolean }[];
    targets: { path: string; category: CacheCategory; root_label: string }[];
    rejected_custom_paths?: { path: string; reason: string }[];
  };
  items: ScanItem[];
  categories: CategoryBreakdown[];
  total_bytes: number;
  deletable_bytes: number;
  protected_bytes: number;
  retained_bytes: number;
  whitelist_bytes: number;
  disk: { path: string; total_bytes: number; free_bytes: number };
  threshold: {
    cache_bytes: number;
    free_bytes: number;
    should_clean: boolean;
    reason: string;
  };
}

export interface CleanPlan {
  dry_run: boolean;
  delete_mode: DeleteMode;
  items: ScanItem[];
  bytes_planned: number;
  files_planned: number;
  skipped_protected: number;
  skipped_retention: number;
  skipped_whitelist: number;
  threshold_blocked: boolean;
  threshold_reason: string;
  scan: ScanReport;
}

export interface CleanResult {
  dry_run: boolean;
  delete_mode: DeleteMode;
  bytes_planned: number;
  bytes_freed: number;
  files_planned: number;
  files_deleted: number;
  skipped_protected: number;
  errors: string[];
  history_id: string | null;
}

export interface HistoryEntry {
  id: string;
  timestamp: string;
  dry_run: boolean;
  delete_mode: DeleteMode;
  bytes_planned: number;
  bytes_freed: number;
  files_planned: number;
  files_deleted: number;
  skipped_protected: number;
  skipped_retention: number;
  skipped_whitelist: number;
  errors: string[];
}

export interface HistoryLog {
  entries: HistoryEntry[];
}

export interface RuntimeInfo {
  platform: string;
  home: string;
  data_dir: string;
  config: CleanConfig;
}

export interface ScheduleExport {
  platform: string;
  filename: string;
  contents: string;
  install_hint: string;
}
