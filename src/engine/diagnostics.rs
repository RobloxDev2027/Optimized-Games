use crate::core;
pub fn diagnostics()->Result<String,String>{
    let script=r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; $o=Get-CimInstance Win32_OperatingSystem; $c=Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'"; $g=@(Get-CimInstance Win32_VideoController | Select-Object Name,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate); @{cpu=$c.PercentProcessorTime;ramUsed=[math]::Round(($o.TotalVisibleMemorySize-$o.FreePhysicalMemory)/1MB,2);ramTotal=[math]::Round($o.TotalVisibleMemorySize/1MB,2);displays=$g}|ConvertTo-Json -Depth 4 -Compress"#;
    let o=core::command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|e.to_string())?;
    if !o.status.success(){return Err("System telemetry unavailable.".into());}
    let j:serde_json::Value=serde_json::from_slice(&o.stdout).map_err(|e|e.to_string())?;
    let mut s=format!("SYSTEM SNAPSHOT (not a gameplay benchmark)\nCPU total: {}%\nRAM: {} / {} GiB\nVideo-controller reported display modes: {}\n",j["cpu"],j["ramUsed"],j["ramTotal"],j["displays"]);
    let generic=r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; $e=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine); $m=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory | Select-Object Name,DedicatedUsage,SharedUsage); @{maxEngine=($e | Measure-Object UtilizationPercentage -Maximum).Maximum;adapterMemory=$m}|ConvertTo-Json -Depth 4 -Compress"#;
    if let Ok(o)=core::command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",generic]).output(){
        if o.status.success(){if let Ok(j)=serde_json::from_slice::<serde_json::Value>(&o.stdout){s.push_str(&format!("WDDM max reported engine instance utilization: {}% (not whole-GPU utilization)\nAdapter dedicated/shared memory bytes: {}\n",j["maxEngine"],j["adapterMemory"]));}}
    }
    if let Ok(o)=core::command("nvidia-smi.exe").args(["--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu","--format=csv,noheader,nounits"]).output(){
        if o.status.success(){s.push_str("\nNVIDIA snapshot: name, GPU %, VRAM used MiB, total MiB, temperature C\n");s.push_str(&String::from_utf8_lossy(&o.stdout));}
    }
    if let Some((w,p))=core::memory_snapshot(){s.push_str(&format!("\nOptimizer working set: {:.1} MiB | Private committed: {:.1} MiB\n",w as f64/1048576.0,p as f64/1048576.0));}
    Ok(s)
}
