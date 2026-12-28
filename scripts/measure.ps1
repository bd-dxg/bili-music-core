# 输出进程内存与 CPU 快照（Working Set / Private Bytes / Commit Size）。用法: pwsh -File scripts/measure.ps1 -ProcessId 1234
param(
    [Parameter(Mandatory = $true)][int]$ProcessId
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ProcMem {
    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_MEMORY_COUNTERS {
        public uint cb; public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize; public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage; public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage; public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage; public UIntPtr PeakPagefileUsage;
        public UIntPtr PrivateUsage;
    }
    [DllImport("psapi.dll", SetLastError = true)]
    static extern bool GetProcessMemoryInfo(IntPtr hProcess, out PROCESS_MEMORY_COUNTERS counters, uint size);
    public static long[] Get(IntPtr handle) {
        PROCESS_MEMORY_COUNTERS c;
        if (!GetProcessMemoryInfo(handle, out c, (uint)Marshal.SizeOf(typeof(PROCESS_MEMORY_COUNTERS)))) throw new Exception("GetProcessMemoryInfo failed");
        return new long[] { (long)c.WorkingSetSize, (long)c.PrivateUsage, (long)c.PagefileUsage };
    }
}
'@
$p = Get-Process -Id $ProcessId
$m = [ProcMem]::Get($p.Handle)
[pscustomobject]@{
    Pid = $p.Id
    Process = $p.ProcessName
    Responding = $p.Responding
    Threads = $p.Threads.Count
    WorkingSetMB = [Math]::Round($m[0] / 1MB, 2)
    PrivateBytesMB = [Math]::Round($m[1] / 1MB, 2)
    CommitSizeMB = [Math]::Round($m[2] / 1MB, 2)
    CpuTotalSeconds = [Math]::Round($p.TotalProcessorTime.TotalSeconds, 3)
} | Format-List
