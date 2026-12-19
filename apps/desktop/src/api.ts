import { invoke } from "@tauri-apps/api/core";
import type {
  CleanConfig,
  CleanPlan,
  CleanResult,
  HistoryLog,
  RuntimeInfo,
  ScanReport,
  ScheduleExport,
} from "./types";

const mockConfig: CleanConfig = {
  retention_days: 7,
  min_cache_mb: null,
  min_free_disk_gb: null,
  whitelist_app_ids: [],
  custom_paths: [],
  delete_mode: "trash",
  schedule: { weekday: 3, hour: 10, minute: 0, enabled: false },
};

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri()) {
    return invoke<T>(cmd, args);
  }
  return mockInvoke<T>(cmd, args);
}

function mockScan(): ScanReport {
  return {
    discovery: {
      platform: "macos",
      roots: [
        {
          path: "~/Library/Containers/com.tencent.xinWeChat/Data",
          label: "macOS 微信容器",
          exists: true,
        },
      ],
      targets: [],
    },
    items: [],
    categories: [
      {
        category: "mini_program",
        label: "小程序缓存",
        total_bytes: 186_000_000,
        deletable_bytes: 142_000_000,
        file_count: 820,
        deletable_count: 640,
      },
      {
        category: "cache",
        label: "系统缓存",
        total_bytes: 64_000_000,
        deletable_bytes: 64_000_000,
        file_count: 210,
        deletable_count: 210,
      },
      {
        category: "logs",
        label: "日志",
        total_bytes: 12_000_000,
        deletable_bytes: 12_000_000,
        file_count: 36,
        deletable_count: 36,
      },
      {
        category: "temp",
        label: "临时文件",
        total_bytes: 8_000_000,
        deletable_bytes: 8_000_000,
        file_count: 18,
        deletable_count: 18,
      },
      {
        category: "custom",
        label: "自定义路径",
        total_bytes: 0,
        deletable_bytes: 0,
        file_count: 0,
        deletable_count: 0,
      },
    ],
    total_bytes: 270_000_000,
    deletable_bytes: 226_000_000,
    protected_bytes: 0,
    retained_bytes: 44_000_000,
    whitelist_bytes: 0,
    disk: {
      path: "/",
      total_bytes: 512_000_000_000,
      free_bytes: 86_000_000_000,
    },
    threshold: {
      cache_bytes: 226_000_000,
      free_bytes: 86_000_000_000,
      should_clean: true,
      reason: "未设置体积或剩余空间阈值，允许清理。",
    },
  };
}

async function mockInvoke<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  switch (cmd) {
    case "get_runtime":
      return {
        platform: "macos",
        home: "/Users/demo",
        data_dir: "/Users/demo/Library/Application Support/WeClean",
        config: mockConfig,
      } as T;
    case "scan_now":
      return mockScan() as T;
    case "preview_clean":
      return {
        dry_run: true,
        delete_mode: mockConfig.delete_mode,
        items: [
          {
            path: "~/.../.wxapplet/Applet/wx1111111111111111/usr/cache.bin",
            category: "mini_program",
            bytes: 4_200_000,
            app_id: "wx1111111111111111",
            last_access_unix: null,
            disposition: "delete",
            root_label: "macOS .wxapplet/Applet",
          },
        ],
        bytes_planned: 226_000_000,
        files_planned: 904,
        skipped_protected: 12,
        skipped_retention: 180,
        skipped_whitelist: 0,
        threshold_blocked: false,
        threshold_reason: "未设置体积或剩余空间阈值，允许清理。",
        scan: mockScan(),
      } as T;
    case "apply_clean":
      return {
        dry_run: Boolean(args?.dryRun ?? args?.dry_run ?? true),
        delete_mode: mockConfig.delete_mode,
        bytes_planned: 226_000_000,
        bytes_freed: args?.dryRun || args?.dry_run ? 0 : 226_000_000,
        files_planned: 904,
        files_deleted: args?.dryRun || args?.dry_run ? 0 : 904,
        skipped_protected: 12,
        errors: [],
        history_id: "demo",
      } as T;
    case "get_config":
      return mockConfig as T;
    case "save_config":
      Object.assign(mockConfig, args?.config ?? {});
      return mockConfig as T;
    case "get_history":
      return {
        entries: [
          {
            id: "1",
            timestamp: new Date().toISOString(),
            dry_run: true,
            delete_mode: "trash",
            bytes_planned: 226_000_000,
            bytes_freed: 0,
            files_planned: 904,
            files_deleted: 0,
            skipped_protected: 12,
            skipped_retention: 180,
            skipped_whitelist: 0,
            errors: [],
          },
        ],
      } as T;
    case "export_weekly_schedule":
      return {
        platform: "macos",
        filename: "app.weclean.desktop.plist",
        contents: "<!-- preview -->",
        install_hint: "浏览器预览模式，请在桌面应用中导出真实计划任务。",
      } as T;
    default:
      throw new Error(`未知命令: ${cmd}`);
  }
}

export const api = {
  getRuntime: () => call<RuntimeInfo>("get_runtime"),
  scan: () => call<ScanReport>("scan_now"),
  preview: () => call<CleanPlan>("preview_clean"),
  apply: (dryRun: boolean) => call<CleanResult>("apply_clean", { dryRun }),
  getConfig: () => call<CleanConfig>("get_config"),
  saveConfig: (config: CleanConfig) => call<CleanConfig>("save_config", { config }),
  getHistory: () => call<HistoryLog>("get_history"),
  exportSchedule: (platform?: string) =>
    call<ScheduleExport>("export_weekly_schedule", { platform }),
};

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}
