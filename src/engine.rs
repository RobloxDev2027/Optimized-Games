use crate::core::{self,Game,Goals,Mode,Plan,Specs,Undo};
use serde::{Deserialize,Serialize};
use std::{collections::{BTreeSet,HashSet},env,fs,io::{Read,Write},path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};
pub const PROFILES:[&str;10]=["Automatic","Competitive","Maximum FPS","Balanced","Ultra quality","Streaming","Low resource","Power efficiency","Manual","Adaptive (measured)"];
pub fn profile(i:usize)->(Mode,Goals) {
    let a=match i {
        1=>(Mode::Performance,[true,true,true,true,true,false,true,false,true,true,true]),
        2=>(Mode::Performance,[true,true,true,true,true,true,true,false,true,true,true]),
        4=>(Mode::Quality,[true,true,false,false,false,false,true,false,true,false,false]),
        5=>(Mode::Performance,[true,true,true,true,true,true,true,false,true,false,true]),
        6|7=>(Mode::Performance,[true,true,false,true,true,true,false,false,true,false,false]),
        8=>(Mode::Balanced,[false;11]),
        _=>(Mode::Balanced,[true,true,false,false,false,false,false,false,true,false,false])
    };(a.0,Goals(a.1))
}
#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Preferences {pub specs:Specs,pub profile:usize,pub mode:Mode,pub goals:Goals,pub steam:String}
impl Default for Preferences {
    fn default()->Self {let (mode,goals)=profile(0);Self{specs:Specs{fps:144,..Default::default()},profile:0,mode,goals,steam:String::new()}}
}
fn root()->Result<PathBuf,String> {
    let p=env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?;
    let d=PathBuf::from(p).join("OptimizedGames");fs::create_dir_all(&d).map_err(|e|e.to_string())?;Ok(d)
}
fn json_read<T:serde::de::DeserializeOwned>(p:&Path)->Result<T,String>{
    let b=core::read_bounded(p)?;serde_json::from_slice(&b).map_err(|e|e.to_string())
}
fn json_write<T:Serialize>(p:&Path,v:&T)->Result<(),String>{
    let b=serde_json::to_vec_pretty(v).map_err(|e|e.to_string())?;
    if p.exists(){let old=core::read_bounded(p)?;core::replace(p,&old,&b)}else{core::write_new(p,&b).map_err(|e|e.to_string())}
}
pub fn load_prefs()->Preferences {
    let mut p=root().and_then(|r|json_read::<Preferences>(&r.join("settings.json"))).unwrap_or_default();
    p.profile=p.profile.min(PROFILES.len()-1);p.specs.fps=p.specs.fps.clamp(30,240);p
}
pub fn save_prefs(p:&Preferences)->Result<(),String>{json_write(&root()?.join("settings.json"),p)}
pub fn overrides(s:&str)->Result<Vec<(String,String)>,String>{
    if s.len()>4096{return Err("Overrides exceed size limit".into());}
    let mut result=Vec::new();let mut seen=HashSet::new();
    for line in s.split(';').map(str::trim).filter(|x|!x.is_empty()){
        let (k,v)=line.split_once('=').ok_or("Use Key=Value; Key2=Value2")?;
        let k=k.trim();let v=v.trim();
        if k.is_empty()||v.is_empty()||!seen.insert(k.to_ascii_lowercase())||result.len()>=16{return Err("Empty, duplicate or too many overrides".into());}
        result.push((k.into(),v.into()));
    }
    Ok(result)
}
pub struct Review {pub game:Game,pub plans:Vec<Plan>,pub report:String,pub changed:usize}
pub fn review(game:Game,paths:Vec<PathBuf>,prefs:Preferences,overrides:Vec<(String,String)>)->Result<Review,String>{
    if paths.is_empty()||paths.len()>8{return Err("Select 1–8 files for review.".into());}
    let mut seen=BTreeSet::new();let mut plans=Vec::new();let mut report=String::new();let mut changed=0;
    use std::fmt::Write as _;
    let _=writeln!(report,"CONFIGURATION AUDIT — {}\nOnly selected files. Exit the game before editing. Steam Cloud may overwrite local changes. No unknown keys are added.\n",game.name);
    for p in paths {
        let p=fs::canonicalize(&p).map_err(|e|e.to_string())?;
        if !seen.insert(p.clone()){continue;}
        if !core::supported(&game,&p){
            let _=writeln!(report,"READ-ONLY: {}\n{}\n",p.display(),inspect(&p).unwrap_or_else(|e|e));continue;
        }
        match core::preview_custom(&game,&p,&prefs.specs,prefs.mode,prefs.goals,&overrides) {
            Ok(mut plan)=>{
                let _=writeln!(report,"MATCH: {} | CHANGE: {} | UNAVAILABLE: {}\n{}",plan.audit.matched,plan.changes.len(),plan.audit.missing.len(),plan.manual_report());
                for row in plan.audit.rows.iter().filter(|r|!r.changed){let _=writeln!(report,"Already matching: {} = {}",row.key,row.current);}
                report.push('\n');
                changed+=plan.changes.len();
                if !plan.changes.is_empty(){plan.audit.rows.clear();plan.audit.rows.shrink_to_fit();plans.push(plan);}
            }
            Err(e)=>{return Err(format!("Review stopped at {}: {e}. No files modified.",p.display()));}
        }
    }
    if changed==0{report.push_str("\nNo supported differences found. No write is necessary, or the selected format is read-only.");}
    Ok(Review{game,plans,report,changed})
}
pub fn inspect(p:&Path)->Result<String,String>{
    let b=core::read_bounded(p)?;let text=std::str::from_utf8(&b).map_err(|_|"Unknown/binary encoding; read-only.")?.trim_start_matches('\u{feff}');
    let ext=p.extension().and_then(|s|s.to_str()).unwrap_or("").to_lowercase();
    let result=match ext.as_str(){
        "json"=>{let _:serde_json::Value=serde_json::from_str(text).map_err(|e|format!("Invalid JSON: {e}"))?;"JSON syntax parsed"}
        "xml"=>{let mut reader=quick_xml::Reader::from_str(text);let mut depth=0usize;let mut roots=0;
            loop {use quick_xml::events::Event;match reader.read_event(){Ok(Event::Start(_))=>{if depth==0{roots+=1;}depth+=1;},Ok(Event::Empty(_))=>{if depth==0{roots+=1;}},Ok(Event::End(_))=>{depth=depth.checked_sub(1).ok_or("Unbalanced XML")?;},Ok(Event::Eof)=>break,Err(e)=>return Err(e.to_string()),_=>{}}}
            if depth!=0||roots!=1{return Err("Invalid XML structure".into());}"XML element structure parsed"}
        "vdf"=> "VDF text detected (generic writes disabled)",
        "ini"|"cfg"|"cst"|"txt"|"txt0"|"txt1"|"toml"|"yaml"|"yml"=>"Text configuration detected; no verified adapter",
        _=>"Unknown format",
    };
    Ok(format!("{result}. {} bytes. No automatic modifications.",b.len()))
}
#[derive(Clone,Serialize,Deserialize)]
pub struct History {pub game:Game,pub entries:Vec<Undo>,pub time:u64}
fn journal_path()->Result<PathBuf,String>{Ok(root()?.join("last-transaction.json"))}
pub fn last_history()->Option<History>{journal_path().ok().and_then(|p|json_read(&p).ok())}
fn seconds()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn game_closed(g:&Game)->Result<(),String>{
    let script=r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; @(Get-CimInstance Win32_Process | Select-Object Name,ExecutablePath) | ConvertTo-Json -Compress"#;
    let o=core::command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|e.to_string())?;
    if !o.status.success(){return Err("Unable to verify running processes; no config writes.".into());}
    let v:serde_json::Value=serde_json::from_slice(&o.stdout).map_err(|e|e.to_string())?;
    let rows=v.as_array().ok_or("Invalid process query result")?;
    let dir=g.dir.to_string_lossy().replace('/',"\\").to_ascii_lowercase().trim_end_matches('\\').to_owned()+"\\";
    let names:&[&str]=match g.id.as_str(){"1938090"|"2519060"|"3595270"=>&["cod.exe","cod23.exe","cod26.exe"],"311210"=>&["blackops3.exe"],"730"=>&["cs2.exe"],_=>&[]};
    for row in rows {
        let name=row["Name"].as_str().unwrap_or("").to_ascii_lowercase();
        let path=row["ExecutablePath"].as_str().unwrap_or("").replace('/',"\\").to_ascii_lowercase();
        if path.starts_with(&dir)||names.contains(&name.as_str()){return Err(format!("Game-related process still running: {name}. Exit it normally."));}
    }
    Ok(())
}
pub fn apply_review(r:Review)->Result<History,String>{
    if r.plans.is_empty(){return Err("No changes to apply.".into());}
    game_closed(&r.game)?;
    for p in &r.plans{if core::read_bounded(&p.path)?!=p.before{return Err(format!("{} changed since review; nothing applied.",p.path.display()));}}
    let jp=journal_path()?;
    let prior=last_history();
    // Back up and verify every file before modifying any configuration.
    let entries=r.plans.iter().map(core::prepare_undo).collect::<Result<Vec<_>,_>>()?;
    let h=History{game:r.game,entries,time:seconds()};
    // Persist a recovery record BEFORE the first write. A partially applied batch is recoverable.
    let archive=root()?.join(format!("transaction-{}-{}.json",h.time,std::process::id()));
    let archive=core::unique(&archive,"record");
    core::write_new(&archive,&serde_json::to_vec_pretty(&h).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    json_write(&jp,&h)?;
    for (p,u) in r.plans.into_iter().zip(&h.entries) {
        if let Err(e)=core::apply_prepared(p,u){
            let errors=rollback(&h.entries);
            if errors=="complete"{if let Some(old)=prior{let _=json_write(&jp,&old);}else if jp.exists(){let _=fs::remove_file(&jp);}}
            return Err(format!("Apply failed: {e}. Verified rollback: {errors}. Backups and recovery record retained."));
        }
    }
    append_history(&format!("{} APPLY {} files {}",h.time,h.entries.len(),h.game.name));Ok(h)
}
fn rollback(entries:&[Undo])->String{
    let errors:Vec<_>=entries.iter().rev().filter_map(|u|core::restore(u).err().map(|e|format!("{}: {e}",u.path.display()))).collect();
    if errors.is_empty(){"complete".into()}else{errors.join("\n")}
}
pub fn restore_history(h:&History)->Result<(),String>{
    game_closed(&h.game)?;
    for u in &h.entries {core::check_restore(u)?;}
    let errors=rollback(&h.entries);
    if errors!="complete"{return Err(format!("Restore incomplete; backups retained: {errors}"));}
    let p=journal_path()?;if p.exists(){fs::remove_file(p).map_err(|e|format!("Files restored; journal cleanup failed: {e}"))?;}
    append_history(&format!("{} RESTORE {} files {}",seconds(),h.entries.len(),h.game.name));Ok(())
}
fn append_history(s:&str){if let Ok(p)=root(){let p=p.join("history.log");if fs::metadata(&p).map(|m|m.len()>256*1024).unwrap_or(false){return;}if let Ok(mut f)=fs::OpenOptions::new().create(true).append(true).open(p){let _=writeln!(f,"{}",s.replace(['\r','\n']," "));}}}
pub fn history_report()->String{
    let mut s=root().and_then(|r|core::read_bounded(&r.join("history.log"))).map(|b|String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|_|"No local history yet.".into());
    if let Some(h)=last_history(){s.push_str(&format!("\nLast restorable batch: {}\n",h.game.name));for u in h.entries {s.push_str(&format!("{}\nBackup: {}\n",u.path.display(),u.backup.display()));}}s
}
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
#[derive(Clone,Debug)]
pub struct Bench {pub app:String,pub metric:String,pub frames:usize,pub avg:f64,pub low1:f64,pub low01:Option<f64>,pub p99:f64,pub cpu:Option<f64>,pub gpu:Option<f64>}
fn mean(v:&[f64])->f64{v.iter().sum::<f64>()/v.len() as f64}
fn sample(s:&str)->Option<f64>{s.parse::<f64>().ok().filter(|v|v.is_finite()&&*v>0.0&&*v<=60_000.0)}
pub fn benchmark(p:&Path,app_filter:&str)->Result<Bench,String>{
    if app_filter.trim().is_empty(){return Err("Enter the exact executable name from the CSV (e.g. cod.exe).".into());}
    let file=fs::File::open(p).map_err(|e|e.to_string())?;
    if file.metadata().map_err(|e|e.to_string())?.len()>128*1024*1024{return Err("CSV exceeds 128 MiB.".into());}
    let mut r=csv::ReaderBuilder::new().trim(csv::Trim::All).from_reader(file.take(128*1024*1024+1));
    let h=r.headers().map_err(|e|e.to_string())?.clone();
    let find=|x:&str|h.iter().position(|s|s.trim_start_matches('\u{feff}').eq_ignore_ascii_case(x));
    let ai=find("Application").ok_or("PresentMon Application column required")?;
    let ti=find("MsBetweenPresents").ok_or("PresentMon MsBetweenPresents required")?;
    let ci=find("MsCPUBusy");let gi=find("MsGPUBusy");let pi=find("ProcessID").ok_or("ProcessID required")?;let si=find("SwapChainAddress").ok_or("SwapChainAddress required")?;
    let mut times=Vec::new();let mut cpu=(0.0,0usize);let mut gpu=(0.0,0usize);let mut stream=None;
    for row in r.records(){
        let row=row.map_err(|e|e.to_string())?;
        if !row.get(ai).unwrap_or("").eq_ignore_ascii_case(app_filter.trim()){continue;}
        let id=(row.get(pi).unwrap_or("").to_owned(),row.get(si).unwrap_or("").to_owned());
        if id.0.is_empty()||id.1.is_empty(){return Err("Missing process/swap chain identifier".into());}
        if let Some(ref old)=stream{if old!=&id{return Err("Capture contains multiple processes or swap chains. Export one stream before comparing.".into());}}else{stream=Some(id);}
        if let Some(t)=row.get(ti).and_then(sample){times.push(t);if times.len()>1_000_000{return Err("More than one million valid frames.".into());}
            if let Some(v)=ci.and_then(|i|row.get(i)).and_then(sample){cpu.0+=v;cpu.1+=1;}
            if let Some(v)=gi.and_then(|i|row.get(i)).and_then(sample){gpu.0+=v;gpu.1+=1;}
        }
    }
    if times.len()<100{return Err("Need at least 100 valid frame intervals for a useful comparison.".into());}
    times.sort_unstable_by(f64::total_cmp);let n=times.len();
    let low1=1000.0/mean(&times[n-n.div_ceil(100)..]);
    let low01=(n>=1000).then(||1000.0/mean(&times[n-n.div_ceil(1000)..]));
    Ok(Bench{app:app_filter.trim().to_owned(),metric:"Presented FPS (MsBetweenPresents)".into(),frames:n,avg:1000.0/mean(&times),low1,low01,p99:times[(n*99).div_ceil(100)-1],cpu:(cpu.1==n).then(||cpu.0/cpu.1 as f64),gpu:(gpu.1==n).then(||gpu.0/gpu.1 as f64)})
}
pub fn bench_report(b:&Bench)->String{
    format!("{} | {}\n{} frames | Average {:.2} FPS | 1% low {:.2} FPS | 0.1% low {} | P99 {:.2} ms\nCPU busy mean: {} ms | GPU busy mean: {} ms\n",b.app,b.metric,b.frames,b.avg,b.low1,b.low01.map(|v|format!("{v:.2} FPS")).unwrap_or("insufficient frames".into()),b.p99,b.cpu.map(|v|format!("{v:.2}")).unwrap_or("unavailable".into()),b.gpu.map(|v|format!("{v:.2}")).unwrap_or("unavailable".into()))
}
pub fn compare(a:&Bench,b:&Bench)->String{
    if !a.app.eq_ignore_ascii_case(&b.app)||a.metric!=b.metric{return "Different application/metric; comparison refused.".into();}
    let d=(b.avg/a.avg-1.0)*100.0;let low=(b.low1/a.low1-1.0)*100.0;
    let advice=if d< -3.0||low< -5.0{"Regression signal. Repeat the same scene, then consider verified restore."}else if d>3.0&&low>= -2.0{"Improvement signal. Repeat the same scene before accepting."}else{"Mixed or small changes. Run additional captures."};
    let bottleneck=match (b.cpu,b.gpu){(Some(c),Some(g)) if g>c*1.25=>"GPU busy time dominates this sample; try GPU workload reduction.",(Some(c),Some(g)) if c>g*1.25=>"CPU busy time dominates this sample; try CPU workload reduction.",_=>"No clear CPU/GPU busy-time imbalance."};
    format!("BEFORE\n{}\nAFTER\n{}\nAverage change {d:+.2}% | 1% low change {low:+.2}%\n{advice}\n{bottleneck}\nUse identical scenes, resolution, capture length, frame generation and power conditions. Not an automatic rollback or causal proof.",bench_report(a),bench_report(b))
}
pub fn research(g:&Game)->String{
    let q=format!("{} PC graphics configuration file location",g.name);
    let enc:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().join("");
    format!("CONFIG RESEARCH (unverified evidence; no remote rules executed)\n{}\nSteam community: https://steamcommunity.com/app/{}/guides/\nWeb search: https://www.google.com/search?q={}\n",core::lookup(&g.name).unwrap_or_else(|e|format!("PCGamingWiki unavailable: {e}")),g.id,enc)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn profiles_valid(){for i in 0..10{let (_,g)=profile(i);assert_eq!(g.0.len(),11);}assert!(!profile(8).1.0.iter().any(|x|*x));}
    #[test]fn override_parser(){assert_eq!(overrides("MaxFPS=144; VSync=disabled").unwrap().len(),2);assert!(overrides("a=1; A=2").is_err());assert!(overrides("noequal").is_err());}
    #[test]fn benchmark_fixture(){
        let p=std::env::temp_dir().join(format!("og-v2-bench-{}",std::process::id()));let mut s=String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents,MsCPUBusy,MsGPUBusy\n");
        for _ in 0..1000{s.push_str("cod.exe,1,abc,10,3,6\n");}fs::write(&p,s).unwrap();let b=benchmark(&p,"cod.exe").unwrap();assert_eq!(b.avg,100.0);assert_eq!(b.low1,100.0);assert_eq!(b.low01,Some(100.0));assert!(compare(&b,&b).contains("+0.00%"));fs::remove_file(p).unwrap();
    }
    #[test]fn rejects_mixed_benchmark_streams(){
        let p=std::env::temp_dir().join(format!("og-v2-mixed-{}",std::process::id()));let mut s=String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents\n");
        for i in 0..100{s.push_str(&format!("cod.exe,1,{},10\n",i%2));}fs::write(&p,s).unwrap();assert!(benchmark(&p,"cod.exe").is_err());fs::remove_file(p).unwrap();
    }
    #[test]fn format_validation(){let p=std::env::temp_dir().join(format!("og-v2-{}.json",std::process::id()));fs::write(&p,b"{bad").unwrap();assert!(inspect(&p).is_err());fs::write(&p,b"{\"graphics\":1}").unwrap();assert!(inspect(&p).is_ok());fs::remove_file(p).unwrap();}
}
