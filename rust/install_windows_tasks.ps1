<#
.SYNOPSIS
    Installs Windows Task Scheduler tasks for Deal Hunter GPU Search (twice daily)

.DESCRIPTION
    Creates two scheduled tasks to run the GPU search at 08:00 and 20:00 daily.
    Uses the deal-hunter.exe binary with the GPU search configuration.

.PARAMETER DealHunterPath
    Path to the deal-hunter.exe binary (default: current directory)

.PARAMETER ConfigPath
    Path to the gpu_search_config.yaml file (default: current directory)

.PARAMETER User
    User account to run the task (default: current user)

.EXAMPLE
    .\install_windows_tasks.ps1 -DealHunterPath "C:\deal-hunter\deal-hunter.exe" -ConfigPath "C:\deal-hunter\gpu_search_config.yaml"
#>

param(
    [Parameter(Mandatory=$false)]
    [string]$DealHunterPath = (Join-Path $PSScriptRoot "target\release\deal-hunter.exe"),
    
    [Parameter(Mandatory=$false)]
    [string]$ConfigPath = (Join-Path $PSScriptRoot "gpu_search_config.yaml"),
    
    [Parameter(Mandatory=$false)]
    [string]$User = $env:USERNAME
)

# Verify files exist
if (-not (Test-Path $DealHunterPath)) {
    Write-Error "Deal Hunter binary not found at: $DealHunterPath"
    exit 1
}

if (-not (Test-Path $ConfigPath)) {
    Write-Error "Config file not found at: $ConfigPath"
    exit 1
}

Write-Host "Installing Deal Hunter GPU Search tasks..." -ForegroundColor Green
Write-Host "Binary: $DealHunterPath" -ForegroundColor Cyan
Write-Host "Config: $ConfigPath" -ForegroundColor Cyan

# Function to create a scheduled task
function Create-SearchTask {
    param(
        [string]$TaskName,
        [string]$Time,
        [string]$Description
    )
    
    $action = New-ScheduledTaskAction -Execute $DealHunterPath -Argument "gpu --config `"$ConfigPath`" --min-vram 8 --max-price 250 --max-tdp 100 --min-tdp 50 --video-output --brands NVIDIA,RTX,GTX,RX --sites bazos,bazos_cz,aukro,ebay,facebook --country EU --format table"
    
    $trigger = New-ScheduledTaskTrigger -Daily -At $Time
    
    $settings = New-ScheduledTaskSettingsSet `
        -StartWhenAvailable `
        -DontStopOnIdleEnd `
        -AllowStartIfOnBatteries `
        -ExecutionTimeLimit (New-TimeSpan -Hours 2) `
        -Hidden
    
    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Highest
    
    Register-ScheduledTask `
        -TaskName $TaskName `
        -Action $action `
        -Trigger $trigger `
        -Settings $settings `
        -Principal $principal `
        -Description $Description `
        -Force
    
    Write-Host "Created task: $TaskName (runs daily at $Time)" -ForegroundColor Green
}

# Create morning search task (08:00)
Create-SearchTask `
    -TaskName "DealHunter-GPU-Search-Morning" `
    -Time "08:00" `
    -Description "Morning GPU search for deals (8GB+ VRAM, under 250 EUR)"

# Create evening search task (20:00)
Create-SearchTask `
    -TaskName "DealHunter-GPU-Search-Evening" `
    -Time "20:00" `
    -Description "Evening GPU search for deals (8GB+ VRAM, under 250 EUR)"

Write-Host "`nAll tasks installed successfully!" -ForegroundColor Green
Write-Host "Tasks will run daily at 08:00 and 20:00" -ForegroundColor Cyan
Write-Host "`nTo view tasks: Get-ScheduledTask -TaskName 'DealHunter-*'" -ForegroundColor Yellow
Write-Host "To run manually: Start-ScheduledTask -TaskName 'DealHunter-GPU-Search-Morning'" -ForegroundColor Yellow
Write-Host "To remove tasks: .\uninstall_windows_tasks.ps1" -ForegroundColor Yellow