<#
.SYNOPSIS
    Uninstalls Windows Task Scheduler tasks for Deal Hunter GPU Search

.DESCRIPTION
    Removes the scheduled tasks created by install_windows_tasks.ps1
#>

Write-Host "Removing Deal Hunter GPU Search tasks..." -ForegroundColor Yellow

$tasks = Get-ScheduledTask -TaskName "DealHunter-GPU-Search-*" -ErrorAction SilentlyContinue

if ($tasks) {
    foreach ($task in $tasks) {
        $taskName = $task.TaskName
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
        Write-Host "Removed task: $taskName" -ForegroundColor Green
    }
    Write-Host "`nAll Deal Hunter GPU Search tasks removed!" -ForegroundColor Green
} else {
    Write-Host "No Deal Hunter GPU Search tasks found." -ForegroundColor Yellow
}