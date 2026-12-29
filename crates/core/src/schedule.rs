use serde::{Deserialize, Serialize};

use crate::config::ScheduleConfig;
use crate::error::{CoreError, Result};
use crate::platform::HostPlatform;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleExport {
    pub platform: HostPlatform,
    pub filename: String,
    pub contents: String,
    pub install_hint: String,
}

pub fn export_schedule(
    platform: HostPlatform,
    schedule: &ScheduleConfig,
    program: &str,
) -> Result<ScheduleExport> {
    validate_schedule(schedule)?;
    match platform {
        HostPlatform::Macos => Ok(macos_plist(schedule, program)),
        HostPlatform::Windows => Ok(windows_task_xml(schedule, program)),
        HostPlatform::Other => Err(CoreError::Message(
            "schedule-export 仅支持 macOS 与 Windows".into(),
        )),
    }
}

pub fn export_windows_powershell(schedule: &ScheduleConfig, program: &str) -> Result<String> {
    validate_schedule(schedule)?;
    let day = windows_weekday(schedule.weekday)?;
    Ok(format!(
        "$action = New-ScheduledTaskAction -Execute '{program}' -Argument 'clean --apply'\n\
         $trigger = New-ScheduledTaskTrigger -Weekly -DaysOfWeek {day} -At {hour:02}:{minute:02}\n\
         Register-ScheduledTask -TaskName 'WeClean' -Action $action -Trigger $trigger -Description 'WeChat desktop cache cleaner'\n",
        program = program.replace('\'', "''"),
        day = day,
        hour = schedule.hour,
        minute = schedule.minute
    ))
}

fn validate_schedule(schedule: &ScheduleConfig) -> Result<()> {
    if schedule.weekday > 6 {
        return Err(CoreError::Message("weekday 必须在 0-6 之间".into()));
    }
    if schedule.hour > 23 || schedule.minute > 59 {
        return Err(CoreError::Message("时间必须是合法的小时/分钟".into()));
    }
    Ok(())
}

fn macos_plist(schedule: &ScheduleConfig, program: &str) -> ScheduleExport {
    // launchd: 0 和 7 都表示周日，1 = 周一。
    let weekday = if schedule.weekday == 0 {
        0
    } else {
        schedule.weekday
    };
    let contents = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>app.weclean.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>clean</string>
    <string>--apply</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Weekday</key>
    <integer>{weekday}</integer>
    <key>Hour</key>
    <integer>{hour}</integer>
    <key>Minute</key>
    <integer>{minute}</integer>
  </dict>
  <key>RunAtLoad</key>
  <false/>
</dict>
</plist>
"#,
        program = xml_escape(program),
        weekday = weekday,
        hour = schedule.hour,
        minute = schedule.minute
    );
    ScheduleExport {
        platform: HostPlatform::Macos,
        filename: "app.weclean.desktop.plist".into(),
        contents,
        install_hint: "将 plist 复制到 ~/Library/LaunchAgents/ 后执行 launchctl load ~/Library/LaunchAgents/app.weclean.desktop.plist".into(),
    }
}

fn windows_task_xml(schedule: &ScheduleConfig, program: &str) -> ScheduleExport {
    let day = windows_xml_day(schedule.weekday).unwrap_or("Wednesday");
    let contents = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>WeClean WeChat desktop cache cleaner</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-01T{hour:02}:{minute:02}:00</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByWeek>
        <DaysOfWeek>
          <{day} />
        </DaysOfWeek>
        <WeeksInterval>1</WeeksInterval>
      </ScheduleByWeek>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT2H</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>clean --apply</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        hour = schedule.hour,
        minute = schedule.minute,
        day = day,
        program = xml_escape(program)
    );
    ScheduleExport {
        platform: HostPlatform::Windows,
        filename: "WeClean.xml".into(),
        contents,
        install_hint: "以当前用户执行: schtasks /Create /TN WeClean /XML WeClean.xml".into(),
    }
}

fn windows_weekday(weekday: u8) -> Result<&'static str> {
    Ok(match weekday {
        0 => "Sunday",
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        6 => "Saturday",
        _ => {
            return Err(CoreError::Message("weekday 必须在 0-6 之间".into()));
        }
    })
}

fn windows_xml_day(weekday: u8) -> Result<&'static str> {
    windows_weekday(weekday)
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_wednesday_macos_plist() {
        let schedule = ScheduleConfig {
            weekday: 3,
            hour: 10,
            minute: 0,
            enabled: true,
        };
        let exported =
            export_schedule(HostPlatform::Macos, &schedule, "/usr/local/bin/weclean").unwrap();
        assert!(exported.contents.contains("<integer>3</integer>"));
        assert!(exported.contents.contains("<integer>10</integer>"));
        assert!(exported.contents.contains("clean"));
    }

    #[test]
    fn exports_windows_xml_and_powershell() {
        let schedule = ScheduleConfig::default();
        let exported =
            export_schedule(HostPlatform::Windows, &schedule, "C:\\Tools\\weclean.exe").unwrap();
        assert!(exported.contents.contains("<Wednesday />"));
        let ps = export_windows_powershell(&schedule, "C:\\Tools\\weclean.exe").unwrap();
        assert!(ps.contains("Wednesday"));
        assert!(ps.contains("10:00"));
    }
}
