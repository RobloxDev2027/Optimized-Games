use crate::core;
use super::settings::root;
use std::{fs,io::Read,path::Path,process::Stdio,thread,time::{Duration,Instant}};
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
    let mut times=Vec::new();let mut cpu=(0.0,0usize);let mut gpu=(0.0,0usize);let mut stream:Option<(String,String)>=None;
    let mut row=csv::StringRecord::new();
    while r.read_record(&mut row).map_err(|e|e.to_string())?{
        if !row.get(ai).unwrap_or("").eq_ignore_ascii_case(app_filter.trim()){continue;}
        let id=(row.get(pi).unwrap_or(""),row.get(si).unwrap_or(""));
        if id.0.is_empty()||id.1.is_empty(){return Err("Missing process/swap chain identifier".into());}
        if let Some((pid,swap))=&stream{if pid!=id.0||swap!=id.1{return Err("Capture contains multiple processes or swap chains. Export one stream before comparing.".into());}}else{stream=Some((id.0.to_owned(),id.1.to_owned()));}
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

pub fn capture(exe:&Path,app:&str)->Result<Bench,String>{
    let exe=fs::canonicalize(exe).map_err(|e|e.to_string())?;
    let name=exe.file_name().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
    if !name.starts_with("presentmon")||!name.ends_with(".exe")||!exe.is_file(){return Err("Select a trusted official PresentMon console executable.".into());}
    if app.is_empty()||app.len()>128||!app.to_ascii_lowercase().ends_with(".exe")||app.contains(['\\','/',':','\n','\r'])||app.starts_with('-'){return Err("Enter a game executable name only, e.g. cod.exe.".into());}
    let output=core::unique(&root()?.join("capture"),"pm").with_extension(format!("{}.csv",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    let session=format!("OptimizedGames-{}",std::process::id());
    let mut child=core::command(exe.to_str().ok_or("Unsupported executable path")?).args(["--process_name",app,"--delay","5","--timed","30","--terminate_after_timed","--no_console_stats","--v1_metrics","--session_name",&session,"--output_file"]).arg(&output).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
    let start=Instant::now();
    loop{
        if let Some(status)=child.try_wait().map_err(|e|e.to_string())?{
            if !status.success(){return Err(format!("PresentMon failed ({status}); verify console version and capture permissions. CSV, if any: {}",output.display()));}
            return benchmark(&output,app);
        }
        if start.elapsed()>Duration::from_secs(50){let _=child.kill();let _=child.wait();return Err("Capture timed out; only the launched capture process was stopped.".into());}
        thread::sleep(Duration::from_millis(150));
    }
}
