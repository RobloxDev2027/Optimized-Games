use super::{Specs,command};
pub fn detect() -> Result<Specs, String> {
    let script = r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; $c=Get-CimInstance Win32_Processor; $g=Get-CimInstance Win32_VideoController; $m=Get-CimInstance Win32_ComputerSystem; @{cpu=($c.Name -join ' / ');gpu=($g.Name -join ' / ');ram=[int][math]::Round($m.TotalPhysicalMemory/1GB);threads=[int](($c | Measure-Object NumberOfLogicalProcessors -Sum).Sum)} | ConvertTo-Json -Compress"#;
    let o = command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e| e.to_string())?;
    if !o.status.success() { return Err("Hardware query failed. Enter specifications manually.".into()); }
    let j: serde_json::Value = serde_json::from_slice(&o.stdout).map_err(|e| e.to_string())?;
    let gpu = j["gpu"].as_str().unwrap_or("").to_owned();
    let mut vram = 0;
    if gpu.to_lowercase().contains("nvidia") {
        if let Ok(o) = command("nvidia-smi.exe").args(["--query-gpu=memory.total","--format=csv,noheader,nounits"]).output() {
            if o.status.success() {
                vram = String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.trim().parse::<u32>().ok()).max().unwrap_or(0).div_ceil(1024);
            }
        }
    }
    Ok(Specs { cpu: j["cpu"].as_str().unwrap_or("").into(), gpu, ram: j["ram"].as_u64().unwrap_or(0) as u32, threads: j["threads"].as_u64().unwrap_or(0) as u32, vram, fps: 0 })
}
pub fn memory_snapshot()->Option<(usize,usize)> {
    #[cfg(windows)] {
        use std::{ffi::c_void,mem::size_of};
        #[repr(C)]
        #[derive(Default)]
        struct Counters { cb:u32, faults:u32, peak_ws:usize, ws:usize, peak_paged:usize, paged:usize, peak_nonpaged:usize, nonpaged:usize, pagefile:usize, peak_pagefile:usize, private_usage:usize }
        #[link(name="kernel32")]
        extern "system" {
            fn GetCurrentProcess()->*mut c_void;
            fn K32GetProcessMemoryInfo(process:*mut c_void,counters:*mut Counters,cb:u32)->i32;
        }
        let mut c=Counters{cb:size_of::<Counters>() as u32,..Default::default()};
        let ok=unsafe{K32GetProcessMemoryInfo(GetCurrentProcess(),&mut c,c.cb)};
        if ok!=0 {return Some((c.ws,c.private_usage));}
    }
    None
}
