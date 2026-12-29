use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use weclean_core::{
    apply, export_schedule, export_windows_powershell, format_bytes, load_history, load_runtime,
    preview, scan, CleanConfig, DeleteMode, DiscoveryContext, HostPlatform, ScheduleConfig,
};

#[derive(Parser, Debug)]
#[command(name = "weclean", about = "WeClean / 微信桌面端智能清理工具", version)]
struct Cli {
    /// 输出 JSON
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 扫描微信缓存占用
    Scan,
    /// 预览或执行清理。默认 dry-run，必须显式传入 --apply 才会删除。
    Clean {
        /// 仅预览，不删除任何文件
        #[arg(long)]
        dry_run: bool,
        /// 真正执行清理（默认移入回收站）
        #[arg(long)]
        apply: bool,
        /// 永久删除，而不是移入回收站
        #[arg(long)]
        permanent: bool,
        /// 忽略体积 / 剩余空间阈值
        #[arg(long)]
        ignore_thresholds: bool,
    },
    /// 导出每周定时任务（macOS launchd plist 或 Windows 任务计划 XML）
    ScheduleExport {
        /// macos 或 windows，默认当前可识别平台
        #[arg(long)]
        platform: Option<String>,
        /// 0=周日 ... 3=周三 ... 6=周六
        #[arg(long, default_value_t = 3)]
        weekday: u8,
        #[arg(long, default_value_t = 10)]
        hour: u8,
        #[arg(long, default_value_t = 0)]
        minute: u8,
        /// 输出文件路径
        #[arg(long)]
        output: Option<PathBuf>,
        /// 同时打印 Windows PowerShell 注册命令
        #[arg(long)]
        powershell: bool,
        /// 计划任务调用的 weclean 可执行文件路径
        #[arg(long)]
        program: Option<String>,
    },
    /// 查看清理历史
    History,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("错误: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Scan => cmd_scan(cli.json),
        Commands::Clean {
            dry_run,
            apply,
            permanent,
            ignore_thresholds,
        } => cmd_clean(cli.json, dry_run, apply, permanent, ignore_thresholds),
        Commands::ScheduleExport {
            platform,
            weekday,
            hour,
            minute,
            output,
            powershell,
            program,
        } => cmd_schedule(platform, weekday, hour, minute, output, powershell, program),
        Commands::History => cmd_history(cli.json),
    }
}

fn runtime() -> Result<(DiscoveryContext, CleanConfig), Box<dyn std::error::Error>> {
    Ok(load_runtime()?)
}

fn cmd_scan(json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (ctx, config) = runtime()?;
    let report = scan(&ctx, &config)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!("WeClean 扫描结果");
    println!("平台: {}", ctx.platform.as_str());
    println!("已发现根目录:");
    for root in &report.discovery.roots {
        println!(
            "  [{}] {}  {}",
            if root.exists { "存在" } else { "缺失" },
            root.label,
            root.path.display()
        );
    }
    if !report.discovery.rejected_custom_paths.is_empty() {
        println!("已拒绝的自定义路径:");
        for item in &report.discovery.rejected_custom_paths {
            println!("  - {} ({})", item.path.display(), item.reason);
        }
    }
    println!();
    println!("分类占用:");
    for cat in &report.categories {
        if cat.file_count == 0 {
            continue;
        }
        println!(
            "  {}: 总计 {} / 可清理 {}  ({} 个文件)",
            cat.label,
            format_bytes(cat.total_bytes),
            format_bytes(cat.deletable_bytes),
            cat.file_count
        );
    }
    println!();
    println!("可清理: {}", format_bytes(report.deletable_bytes));
    println!("受保护: {}", format_bytes(report.protected_bytes));
    println!("保留期内: {}", format_bytes(report.retained_bytes));
    println!("白名单: {}", format_bytes(report.whitelist_bytes));
    println!("阈值: {}", report.threshold.reason);
    Ok(())
}

fn cmd_clean(
    json: bool,
    dry_run: bool,
    apply_flag: bool,
    permanent: bool,
    ignore_thresholds: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if apply_flag && dry_run {
        return Err("不能同时指定 --apply 与 --dry-run".into());
    }
    let execute = apply_flag && !dry_run;
    let (ctx, mut config) = runtime()?;
    if permanent {
        config.delete_mode = DeleteMode::Permanent;
    }
    if ignore_thresholds {
        config.min_cache_mb = None;
        config.min_free_disk_gb = None;
    }

    if !execute {
        let plan = preview(&ctx, &config)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&plan)?);
            return Ok(());
        }
        println!("Dry-run 预览（不会删除任何文件）");
        println!(
            "计划清理 {} 个文件，共 {}",
            plan.files_planned,
            format_bytes(plan.bytes_planned)
        );
        println!(
            "跳过: 受保护 {} / 保留期 {} / 白名单 {}",
            plan.skipped_protected, plan.skipped_retention, plan.skipped_whitelist
        );
        if plan.threshold_blocked {
            println!("注意: {}", plan.threshold_reason);
        }
        for item in plan.items.iter().take(50) {
            println!(
                "  - [{}] {} ({})",
                item.category.label_zh(),
                item.path.display(),
                format_bytes(item.bytes)
            );
        }
        if plan.items.len() > 50 {
            println!("  ... 其余 {} 项省略", plan.items.len() - 50);
        }
        let _ = apply(&ctx, &config, true)?;
        return Ok(());
    }

    let result = apply(&ctx, &config, false)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    println!(
        "清理完成: 删除 {} 个文件，释放 {}",
        result.files_deleted,
        format_bytes(result.bytes_freed)
    );
    if !result.errors.is_empty() {
        println!("部分失败:");
        for err in result.errors {
            println!("  - {err}");
        }
    }
    Ok(())
}

fn cmd_schedule(
    platform: Option<String>,
    weekday: u8,
    hour: u8,
    minute: u8,
    output: Option<PathBuf>,
    powershell: bool,
    program: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let platform = match platform.as_deref() {
        Some("macos") | Some("darwin") => HostPlatform::Macos,
        Some("windows") | Some("win") => HostPlatform::Windows,
        Some(other) => return Err(format!("未知平台: {other}").into()),
        None => match HostPlatform::current() {
            HostPlatform::Other => {
                return Err("请通过 --platform macos|windows 指定目标平台".into());
            }
            other => other,
        },
    };
    let schedule = ScheduleConfig {
        weekday,
        hour,
        minute,
        enabled: true,
    };
    let program = program.unwrap_or_else(|| {
        env::current_exe()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "weclean".into())
    });
    let exported = export_schedule(platform, &schedule, &program)?;
    if let Some(path) = output {
        std::fs::write(&path, &exported.contents)?;
        println!("已写入 {}", path.display());
    } else {
        print!("{}", exported.contents);
    }
    eprintln!("{}", exported.install_hint);
    if powershell || platform == HostPlatform::Windows {
        eprintln!("\nPowerShell:");
        eprintln!("{}", export_windows_powershell(&schedule, &program)?);
    }
    Ok(())
}

fn cmd_history(json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (ctx, _) = runtime()?;
    let log = load_history(&ctx.history_path())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&log)?);
        return Ok(());
    }
    if log.entries.is_empty() {
        println!("暂无清理历史。");
        return Ok(());
    }
    for entry in log.entries {
        println!(
            "{}  {}  计划 {} / 释放 {}  文件 {}/{}{}",
            entry.timestamp,
            if entry.dry_run { "预览" } else { "执行" },
            format_bytes(entry.bytes_planned),
            format_bytes(entry.bytes_freed),
            entry.files_deleted,
            entry.files_planned,
            if entry.delete_mode == DeleteMode::Permanent {
                "  [永久删除]"
            } else {
                "  [回收站]"
            }
        );
    }
    Ok(())
}
