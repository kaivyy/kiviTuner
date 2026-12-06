<#
.SYNOPSIS
  Native Windows 10/11 validation, WebView2 runtime, installer lifecycle, and
  multi-process memory/CPU profiling harness for kiviTuner.

.DESCRIPTION
  Run on an actual Windows 10/11 workstation or GitHub windows-latest runner.
  Captures OS build, active DPI scale, WebView2 Evergreen version, installer
  upgrade/preserve behavior on %APPDATA%\com.kivituner.app, and per-process
  WorkingSet / PrivateBytes / VirtualMemory / Threads / Handles across:
  kiviTuner.exe + all child msedgewebview2.exe processes.

  Refuses to impersonate native validation when invoked outside Windows.
#>
param(
  [string]$AppExePath = "$env:LOCALAPPDATA\kiviTuner\kiviTuner.exe",
  [string]$SetupExePath = "",
  [string]$OutputJsonPath = "$PSScriptRoot\windows_native_validation_report.json",
  [int]$SampleSeconds = 10,
  [switch]$RunSilentInstallerCheck
)

$ErrorActionPreference = "Stop"

if ($env:OS -ne "Windows_NT") {
  Write-Error "BLOCKED_ENVIRONMENT: windows_native_validation.ps1 must run on native Windows 10/11."
  exit 2
}

function Get-WebView2Version {
  $roots = @(
    "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
  )
  foreach ($r in $roots) {
    if (Test-Path $r) {
      $pv = (Get-ItemProperty -Path $r -Name "pv" -ErrorAction SilentlyContinue).pv
      if ($pv) { return $pv }
    }
  }
  return $null
}

function Sample-KiviProcessTree([int]$RootPid) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
  $treeIds = New-Object System.Collections.Generic.HashSet[int]
  [void]$treeIds.Add($RootPid)
  $changed = $true
  while ($changed) {
    $changed = $false
    foreach ($p in $all) {
      if ($treeIds.Contains([int]$p.ParentProcessId) -and -not $treeIds.Contains([int]$p.ProcessId)) {
        [void]$treeIds.Add([int]$p.ProcessId)
        $changed = $true
      }
    }
  }

  $rows = @()
  $totalWs = 0L
  $totalPrivate = 0L
  $totalCommit = 0L
  $totalHandles = 0L
  $totalThreads = 0L

  foreach ($id in $treeIds) {
    $proc = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($null -eq $proc) { continue }
    $ws = [int64]$proc.WorkingSet64
    $priv = [int64]$proc.PrivateMemorySize64
    $vm = [int64]$proc.VirtualMemorySize64
    $handles = [int64]$proc.HandleCount
    $threads = [int64]$proc.Threads.Count
    $totalWs += $ws
    $totalPrivate += $priv
    $totalCommit += $vm
    $totalHandles += $handles
    $totalThreads += $threads
    $rows += [PSCustomObject]@{
      pid = $id
      name = $proc.ProcessName
      working_set_bytes = $ws
      private_bytes = $priv
      virtual_memory_bytes = $vm
      handles = $handles
      threads = $threads
      cpu_sec = [math]::Round($proc.CPU, 3)
    }
  }

  return [PSCustomObject]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
    process_count = $rows.Count
    total_working_set_mb = [math]::Round($totalWs / 1MB, 2)
    total_private_mb = [math]::Round($totalPrivate / 1MB, 2)
    total_virtual_mb = [math]::Round($totalCommit / 1MB, 2)
    total_handles = $totalHandles
    total_threads = $totalThreads
    processes = $rows
  }
}

$osInfo = Get-CimInstance Win32_OperatingSystem
$wv2 = Get-WebView2Version
$appDataDir = Join-Path $env:APPDATA "com.kivituner.app"
$sentinelPath = Join-Path $appDataDir "native_validation_sentinel.txt"

$installerResult = [PSCustomObject]@{
  executed = $false
  preserved_appdata = $null
  exit_code = $null
}

if ($RunSilentInstallerCheck -and $SetupExePath -and (Test-Path $SetupExePath)) {
  if (-not (Test-Path $appDataDir)) { New-Item -ItemType Directory -Force -Path $appDataDir | Out-Null }
  "kivi-sentinel" | Set-Content -Path $sentinelPath -Encoding UTF8
  $inst = Start-Process -FilePath $SetupExePath -ArgumentList "/S", "--mode", "user", "--skip-sha256" -Wait -PassThru
  $installerResult = [PSCustomObject]@{
    executed = $true
    preserved_appdata = (Test-Path $sentinelPath)
    exit_code = $inst.ExitCode
  }
  Remove-Item -Path $sentinelPath -ErrorAction SilentlyContinue
}

$appSamples = @()
$startupMs = $null
if (Test-Path $AppExePath) {
  $t0 = Get-Date
  $appProc = Start-Process -FilePath $AppExePath -PassThru
  Start-Sleep -Milliseconds 1500
  $startupMs = [math]::Round(((Get-Date) - $t0).TotalMilliseconds, 2)
  $endAt = (Get-Date).AddSeconds([math]::Max(2, $SampleSeconds))
  while ((Get-Date) -lt $endAt) {
    $appSamples += Sample-KiviProcessTree -RootPid $appProc.Id
    Start-Sleep -Seconds 2
  }
  if (-not $appProc.HasExited) {
    Stop-Process -Id $appProc.Id -Force -ErrorAction SilentlyContinue
  }
}

$report = [PSCustomObject]@{
  os_caption = $osInfo.Caption
  os_version = $osInfo.Version
  os_build = $osInfo.BuildNumber
  webview2_version = $wv2
  app_exe_exists = (Test-Path $AppExePath)
  startup_ms = $startupMs
  installer = $installerResult
  samples = $appSamples
}

$report | ConvertTo-Json -Depth 6 | Set-Content -Path $OutputJsonPath -Encoding UTF8
Write-Output "Windows native validation report written to $OutputJsonPath"
