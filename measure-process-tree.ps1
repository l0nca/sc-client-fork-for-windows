[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateRange(1, 2147483647)]
    [int] $RootProcessId,

    [ValidateRange(1, 60)]
    [int] $Samples = 8,

    [ValidateRange(1, 30)]
    [int] $IntervalSeconds = 2
)

$ErrorActionPreference = 'Stop'
$scRoot = Get-Process -Id $RootProcessId
$scCpuCount = [Environment]::ProcessorCount
$scGpuAvailable = $true

for ($scSample = 0; $scSample -lt $Samples; $scSample++) {
    $scCurrent = Get-Process -Id $RootProcessId -ErrorAction SilentlyContinue
    if (!$scCurrent -or $scCurrent.StartTime -ne $scRoot.StartTime) { break }

    # Use one snapshot so every included child has a consistent parent.
    $scTree = [System.Collections.Generic.HashSet[int]]::new()
    $scQueue = [System.Collections.Generic.Queue[int]]::new()
    [void] $scTree.Add($RootProcessId)
    $scQueue.Enqueue($RootProcessId)
    $scByParent = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId |
        Group-Object -Property ParentProcessId -AsHashTable
    while ($scQueue.Count) {
        $scParent = [uint32] $scQueue.Dequeue()
        foreach ($scChild in $scByParent[$scParent]) {
            $scChildId = [int] $scChild.ProcessId
            if ($scTree.Add($scChildId)) { $scQueue.Enqueue($scChildId) }
        }
    }

    $scCounters = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
        Where-Object { $scTree.Contains([int] $_.IDProcess) })
    if ($scCounters.Count -eq 0) { throw 'No process counters were available for the application.' }

    $scGpuPeak = $null
    if ($scGpuAvailable) {
        try {
            $scEngines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine |
                Where-Object { $_.Name -match '^pid_(\d+)_(.+)$' -and $scTree.Contains([int] $Matches[1]) } |
                Group-Object { $_.Name -replace '^pid_\d+_', '' }
            $scGpuPeak = ($scEngines | ForEach-Object {
                ($_.Group | Measure-Object -Property UtilizationPercentage -Sum).Sum
            } | Measure-Object -Maximum).Maximum
            if ($null -eq $scGpuPeak) { $scGpuPeak = 0 }
        } catch {
            $scGpuAvailable = $false
        }
    }

    [pscustomobject] @{
        Time = Get-Date -Format 'HH:mm:ss'
        Processes = $scCounters.Count
        PrivateWorkingSetMiB = [math]::Round(($scCounters | Measure-Object -Property WorkingSetPrivate -Sum).Sum / 1MB, 1)
        PrivateCommitMiB = [math]::Round(($scCounters | Measure-Object -Property PrivateBytes -Sum).Sum / 1MB, 1)
        CpuPercentOfMachine = [math]::Round(($scCounters | Measure-Object -Property PercentProcessorTime -Sum).Sum / $scCpuCount, 2)
        BusiestGpuEnginePercent = $scGpuPeak
    }

    if ($scSample + 1 -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}
