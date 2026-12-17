//! Task scheduler for automated runs

use crate::models::*;
use crate::storage::StorageManager;
use crate::search::SearchService;
use crate::config::AppConfig;
use crate::error::Result;
use std::sync::Arc;
use tokio::sync::Mutex;
use chrono::{DateTime, Utc, TimeZone, Local};
use tracing::{info, error};

pub struct SchedulerService {
    config: AppConfig,
    storage: Arc<StorageManager>,
    search_service: Arc<SearchService>,
    running: Arc<Mutex<bool>>,
    poll_interval: std::time::Duration,
    job_timeout: std::time::Duration,
    exit_when_idle: bool,
}

impl SchedulerService {
    pub fn new(
        config: AppConfig,
        storage: Arc<StorageManager>,
        search_service: Arc<SearchService>,
    ) -> Self {
        let poll_interval = std::time::Duration::from_secs(config.scheduler.poll_interval_seconds);
        let job_timeout = std::time::Duration::from_secs(config.scheduler.job_timeout_seconds);
        let exit_when_idle = config.scheduler.exit_when_idle;
        
        Self {
            config,
            storage,
            search_service,
            running: Arc::new(Mutex::new(false)),
            poll_interval,
            job_timeout,
            exit_when_idle,
        }
    }

    pub async fn run(&self, exit_when_idle: bool) -> Result<()> {
        *self.running.lock().await = true;
        info!("Scheduler started (exit_when_idle={})", exit_when_idle);

        // Preload LLM models if configured
        // (In real implementation, call LLM client preload)

        loop {
            let should_exit = {
                let running = self.running.lock().await;
                !*running
            };
            if should_exit {
                break;
            }

            // Get due jobs
            let due_jobs = self.storage.get_due_jobs().await?;
            
            if due_jobs.is_empty() {
                if exit_when_idle {
                    info!("No due jobs, exiting");
                    break;
                }
                // Sleep and check again
                tokio::time::sleep(self.poll_interval).await;
                continue;
            }

            info!("Found {} due job(s)", due_jobs.len());

            // Process each job
            for job in due_jobs {
                let should_continue = {
                    let running = self.running.lock().await;
                    *running
                };
                if !should_continue {
                    break;
                }

                if let Err(e) = self.process_job(job).await {
                    error!("Job processing failed: {}", e);
                }
            }

            if exit_when_idle {
                // Check if there are more due jobs
                let more_due = self.storage.get_due_jobs().await?.is_empty();
                if more_due {
                    info!("No more due jobs, exiting");
                    break;
                }
            }
        }

        *self.running.lock().await = false;
        info!("Scheduler stopped");
        Ok(())
    }

    async fn process_job(&self, mut job: ScheduledJob) -> Result<()> {
        info!("Processing job: {} ({})", job.id, job.prompt);

        // Execute with timeout
        let search_future = self.search_service.run_scheduled_job(job.clone());
        let timeout_future = tokio::time::sleep(self.job_timeout);

        tokio::select! {
            result = search_future => {
                match result {
                    Ok(response) => {
                        info!("Job {} completed: {} deals found", job.id, response.deals.len());
                    }
                    Err(e) => {
                        error!("Job {} failed: {}", job.id, e);
                    }
                }
            }
            _ = timeout_future => {
                error!("Job {} timed out after {:?}", job.id, self.job_timeout);
            }
        }

        // Update job schedule
        job.run_count += 1;
        job.last_run = Some(Utc::now());
        
        // Compute next run
        job.next_run = self.compute_next_run(&job.schedule).await?;
        
        // Check if job should be disabled (max runs reached)
        if let Some(max_runs) = job.max_runs {
            if job.run_count >= max_runs {
                job.enabled = false;
                info!("Job {} reached max runs ({}), disabling", job.id, max_runs);
            }
        }

        self.storage.update_job_next_run(&job.id, job.next_run, job.run_count).await?;
        self.storage.save_scheduled_job(&job).await?;

        Ok(())
    }

    async fn compute_next_run(&self, schedule: &ScheduleConfig) -> Result<DateTime<Utc>> {
        let now = Utc::now();
        let local_now = Local::now();
        
        match schedule {
            ScheduleConfig::Once { at } => {
                // One-time job, don't reschedule
                Ok(*at)
            }
            ScheduleConfig::Interval { hours } => {
                Ok(now + chrono::Duration::hours(*hours as i64))
            }
            ScheduleConfig::Daily { at } => {
                let parts: Vec<&str> = at.split(':').collect();
                if parts.len() != 2 {
                    return Ok(now + chrono::Duration::days(1));
                }
                let hour: u32 = parts[0].parse().unwrap_or(0);
                let minute: u32 = parts[1].parse().unwrap_or(0);
                
                let mut next = Local::now().date_naive().and_hms_opt(hour, minute, 0).unwrap();
                if next <= local_now.naive_local() {
                    next = next + chrono::Duration::days(1);
                }
                Ok(Local.from_local_datetime(&next).unwrap().with_timezone(&Utc))
            }
            ScheduleConfig::Cron { expression } => {
                // Simplified cron - in production use cron crate
                Ok(now + chrono::Duration::hours(1))
            }
        }
    }

    pub async fn stop(&self) {
        *self.running.lock().await = false;
    }

    pub async fn add_job(&self, job: ScheduledJob) -> Result<()> {
        self.storage.save_scheduled_job(&job).await
    }

    pub async fn remove_job(&self, job_id: &str) -> Result<bool> {
        // In real implementation, remove from storage
        Ok(true)
    }

    pub async fn enable_job(&self, job_id: &str, enabled: bool) -> Result<()> {
        // In real implementation, update in storage
        Ok(())
    }
}

/// Schedule installer for system-level scheduling (cron, Windows Task Scheduler)
pub struct ScheduleInstaller;

impl ScheduleInstaller {
    pub fn install_system_schedule(config: &AppConfig) -> Result<()> {
        #[cfg(windows)]
        {
            Self::install_windows_tasks(config)?;
        }
        #[cfg(unix)]
        {
            Self::install_unix_cron(config)?;
        }
        Ok(())
    }

    pub fn uninstall_system_schedule() -> Result<()> {
        #[cfg(windows)]
        {
            Self::uninstall_windows_tasks()?;
        }
        #[cfg(unix)]
        {
            Self::uninstall_unix_cron()?;
        }
        Ok(())
    }


/// Quote a value for PowerShell (single quotes, doubled inside).
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Quote a value for POSIX shell / cron (single quotes, embedded quote escaped).
#[cfg_attr(not(unix), allow(dead_code))]
fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Validate an HH:MM cron time and return (hour, minute) as two digit strings.
#[cfg_attr(not(unix), allow(dead_code))]
fn validated_cron_time(value: &str) -> Result<(String, String)> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if parts.len() != 2 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return Err(crate::error::DealHunterError::Scheduler(format!(
            "Invalid schedule time {value:?}; expected HH:MM")));
    }
    let hour: u32 = parts[0].parse().unwrap_or(99);
    let minute: u32 = parts[1].parse().unwrap_or(99);
    if hour > 23 || minute > 59 {
        return Err(crate::error::DealHunterError::Scheduler(format!(
            "Schedule time out of range: {value:?}")));
    }
    Ok((format!("{hour:02}"), format!("{minute:02}")))
}

/// Reject job names that could inject extra cron lines or shell syntax.
#[cfg_attr(not(unix), allow(dead_code))]
fn validated_cron_name(value: &str) -> Result<String> {
    if value.is_empty()
        || value.chars().any(|c| c == '\n' || c == '\r' || c == '\0')
        || !value.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
    {
        return Err(crate::error::DealHunterError::Scheduler(format!(
            "Invalid scheduled task name: {value:?}")));
    }
    Ok(value.to_string())
}

    #[cfg(windows)]
    fn install_windows_tasks(config: &AppConfig) -> Result<()> {
        use std::process::Command;
        
        let python_exe = std::env::current_exe()?;
        let python_str = python_exe.to_string_lossy();
        
        for task in &config.scheduler.tasks {
            if !task.enabled { continue; }
            
            let safe_name = format!("DealHunter-{}", task.name.replace(' ', "-"));
            
            let ps_script = format!(
                r#"
$action = New-ScheduledTaskAction -Execute {} -Argument 'schedule run --job {}'
$trigger = New-ScheduledTaskTrigger -Daily -At {}
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -DontStopOnIdleEnd
Register-ScheduledTask -TaskName {} -Action $action -Trigger $trigger -Settings $settings -Force
"#,
                Self::ps_quote(python_str.as_ref()), task.name.replace('\'', ""), Self::ps_quote(task.trigger_value.as_deref().unwrap_or("05:00")), Self::ps_quote(safe_name.as_str())
            );
            
            Command::new("powershell")
                .args(["-Command", &ps_script])
                .status()?;
        }
        
        // Also install daily monitor
        let monitor_name = "DealHunter-Monitor";
        let monitor_script = format!(
            r#"
$action = New-ScheduledTaskAction -Execute {} -Argument 'schedule service --exit-when-idle'
$trigger = New-ScheduledTaskTrigger -Daily -At '05:00'
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -DontStopOnIdleEnd -Hidden -ExecutionTimeLimit (New-TimeSpan -Hours 6)
Register-ScheduledTask -TaskName {} -Action $action -Trigger $trigger -Settings $settings -Force
"#,
                Self::ps_quote(python_str.as_ref()), Self::ps_quote(monitor_name)
        );
        
        Command::new("powershell")
            .args(["-Command", &monitor_script])
            .status()?;
        
        Ok(())
    }

    #[cfg(windows)]
    fn uninstall_windows_tasks() -> Result<()> {
        use std::process::Command;
        
        Command::new("powershell")
            .args(["-Command", "Get-ScheduledTask -TaskName 'DealHunter-*' | Unregister-ScheduledTask -Confirm:$false"])
            .status()?;
        
        Ok(())
    }

    #[cfg(unix)]
    fn install_unix_cron(config: &AppConfig) -> Result<()> {
        use std::process::Command;
        
        let python_exe = std::env::current_exe()?;
        let python_str = python_exe.to_string_lossy();
        let repo_root = std::env::current_dir()?;
        let repo_str = repo_root.to_string_lossy();
        
        if repo_str.contains(['\n', '\r']) || python_str.contains(['\n', '\r']) {
            return Err(crate::error::DealHunterError::Scheduler(
                "Refusing to write cron entries containing newline characters".to_string()));
        }
        let repo_quoted = Self::sh_quote(repo_str.as_ref());
        let exe_quoted = Self::sh_quote(python_str.as_ref());
        let mut cron_lines = Vec::new();
        
        for task in &config.scheduler.tasks {
            if !task.enabled { continue; }
            
            if let Some(trigger_value) = &task.trigger_value {
                if task.trigger == "at" {
                    let (hour, minute) = Self::validated_cron_time(trigger_value)?;
                    let job_name = Self::validated_cron_name(&task.name)?;
                    cron_lines.push(format!(
                        "{} {} * * * cd {} && {} schedule run --job {}",
                        minute, hour, repo_quoted, exe_quoted, Self::sh_quote(&job_name)
                    ));
                }
            }
        }
        
        // Daily monitor
        cron_lines.push(format!(
            "0 5 * * * cd {} && {} schedule service --exit-when-idle",
            repo_quoted, exe_quoted
        ));
        
        let new_cron = cron_lines.join("\n") + "\n";
        
        // Get current crontab
        let current = Command::new("crontab")
            .args(["-l"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        
        // Remove old DealHunter entries
        let filtered: Vec<&str> = current.lines()
            .filter(|l| !l.contains("DealHunter") && !l.contains("schedule"))
            .collect();
        
        let updated = format!("{}\n{}", filtered.join("\n"), new_cron);
        
        Command::new("crontab")
            .args(["-"])
            .stdin(std::process::Stdio::piped())
            .spawn()?
            .stdin.as_mut().unwrap()
            .write_all(updated.as_bytes())?;
        
        Ok(())
    }

    #[cfg(unix)]
    fn uninstall_unix_cron() -> Result<()> {
        use std::process::Command;
        
        let current = Command::new("crontab")
            .args(["-l"])
            .output()?;
        
        let filtered: Vec<&str> = String::from_utf8_lossy(&current.stdout)
            .lines()
            .filter(|l| !l.contains("DealHunter") && !l.contains("schedule"))
            .collect();
        
        let updated = filtered.join("\n") + "\n";
        
        Command::new("crontab")
            .args(["-"])
            .stdin(std::process::Stdio::piped())
            .spawn()?
            .stdin.as_mut().unwrap()
            .write_all(updated.as_bytes())?;
        
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_compute_next_run_daily() {
        let config = AppConfig::default();
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let storage = Arc::new(StorageManager::new(&db_path).await.unwrap());
        let mut browser_manager = crate::browser::BrowserManager::new(crate::browser::BrowserConfig::default());
        browser_manager.initialize().await.unwrap();
        let browser_manager = Arc::new(browser_manager);
        let search_service = Arc::new(SearchService::new(config.clone(), storage.clone(), browser_manager, None));
        
        let scheduler = SchedulerService::new(config, storage, search_service);
        
        let schedule = ScheduleConfig::Daily { at: "05:00".to_string() };
        let next = scheduler.compute_next_run(&schedule).await.unwrap();
        
        // Next run should be in the future
        assert!(next > Utc::now());
    }

    #[test]
    fn cron_validation_rejects_injection_and_quotes_values() {
        assert_eq!(ScheduleInstaller::validated_cron_time("05:30").unwrap(), ("05".to_string(), "30".to_string()));
        assert!(ScheduleInstaller::validated_cron_time("05:30; rm -rf /").is_err());
        assert!(ScheduleInstaller::validated_cron_time("99:00").is_err());
        assert!(ScheduleInstaller::validated_cron_name("job\n* * * * * evil").is_err());
        assert!(ScheduleInstaller::validated_cron_name("job;id").is_err());
        assert_eq!(ScheduleInstaller::validated_cron_name("gpu search").unwrap(), "gpu search");
        assert_eq!(ScheduleInstaller::sh_quote("a'b"), "'a'\\''b'");
    }
}