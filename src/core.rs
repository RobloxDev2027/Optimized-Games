use std::{collections::{BTreeSet, HashSet}, env, fs, io::{self, Read, Write}, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Game { pub id: String, pub name: String, pub dir: PathBuf, pub library: PathBuf }
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Specs { pub cpu: String, pub gpu: String, pub ram: u32, pub threads: u32, pub vram: u32, pub fps: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode { Performance, Balanced, Quality }
pub const GOALS: [(&str,&str); 11] = [
    ("Frame rate target","Set a gameplay FPS cap. Does not generate extra FPS."),
    ("Graphics quality","Adjust shadows, effects and textures to the selected hardware tier."),
    ("Lower render latency","Enable supported NVIDIA Reflex or lower render queue depth. Does not change internet ping."),
    ("CPU workload","Reduce scene/model complexity. May reduce detail; worker count is preserved."),
    ("GPU workload","Reduce costly shadows, effects and internal resolution. May soften the image."),
    ("VRAM pressure","Reduce texture allocation and, where supported, memory budget. May increase streaming."),
    ("Visual clarity","Reduce blur and increase texture filtering where supported. May cost some FPS."),
    ("SDR color output","Select sRGB for a compatible SDR display. Does not calibrate HDR or change saturation."),
    ("Menu / background FPS","Limit non-gameplay FPS to lower heat and resource use."),
    ("Disable VSync","Reduce possible synchronization delay; can introduce tearing."),
    ("Frame generation off","Avoid added interpolation latency in supported MWIII configurations; displayed FPS may fall."),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Goals(pub [bool; 11]);
impl Default for Goals { fn default()->Self { Self([true,true,false,false,false,false,false,false,false,false,false]) } }
#[derive(Clone,Debug)]
pub struct Setting { pub key:String, pub section:String, pub line:usize, pub current:String, pub recommended:String, pub original_line:String, pub replacement_line:String, pub changed:bool, pub reason:&'static str }
#[derive(Clone,Debug,Default)]
pub struct Audit { pub matched:usize, pub missing:Vec<String>, pub total:usize, pub rows:Vec<Setting> }
pub fn explanation(key:&str)->&'static str {
    match key.to_ascii_lowercase().as_str() {
        "capfps" => "Enables the gameplay frame cap; does not increase rendering throughput.",
        "maxfpsingame"|"maxfps"|"frameratelimit" => "Sets the maximum gameplay frame rate. Choose a target your hardware can sustain.",
        "maxfpsinmenu"|"maxfpsoutoffocus" => "Reduces rendering while in menus or unfocused to save GPU power.",
        "texturequality"|"sg.texturequality" => "Changes texture detail and memory pressure. Lower quality may reduce sharpness.",
        "shadowquality"|"sg.shadowquality"|"shadowfiltering"|"spotshadowtexturesize"|"omnishadowtexturesize" => "Changes shadow detail or filtering cost. Lower settings can save GPU time.",
        "volumetricquality"|"volumetriclightingenabled" => "Changes volumetric fog and lighting cost; lower settings reduce visual detail.",
        "ssrmode" => "Changes screen-space reflection quality; disabling it reduces reflection detail and GPU work.",
        "particlequality"|"sg.effectsquality" => "Changes effects complexity; lower settings can improve performance in busy scenes.",
        "modelquality"|"sg.viewdistancequality"|"sg.foliagequality" => "Changes model, distance or foliage detail. May reduce CPU and GPU work.",
        "nvidiareflex" => "Adjusts NVIDIA Reflex render-queue latency. It cannot reduce network ping.",
        "maxframelatency" => "Limits queued frames to reduce potential render delay; throughput may fall.",
        "resolutionmultiplier"|"resolutionpercent"|"sg.resolutionquality" => "Changes internal rendering resolution; lower values can improve FPS but soften detail.",
        "videomemoryscale" => "Targets a proportion of VRAM. A smaller budget can reduce memory pressure but cause streaming.",
        "depthoffield"|"enablevelocitybasedblur"|"motionblur" => "Reduces supported blur effects for clearer motion.",
        "texturefilter" => "Improves angled texture clarity; can increase GPU sampling cost.",
        "displaygamma" => "Selects an SDR transfer/output mode. Use only if appropriate for your display; not HDR calibration.",
        "vsync"|"busevsync" => "Changes display synchronization. Disabling it can reduce delay but may cause tearing.",
        "dlssframegeneration"|"fsrframeinterpolation" => "Disables supported generated frames; reduces added interpolation latency, not necessarily total latency.",
        "sg.postprocessquality" => "Changes post-processing quality and GPU cost.",
        "sg.antialiasingquality" => "Changes edge smoothing; quality and cost depend on the game.",
        _ => "Supported profile setting; benchmark the result before keeping it.",
    }
}
impl Plan {
    pub fn manual_report(&self)->String {
        use std::fmt::Write as _;
        let mut out=String::new();
        let _=writeln!(out,"Optimized Games — manual optimization\nFile: {}\nClose the game. Make a separate backup. Recheck that current values still match before editing. Replace only the specified lines; preserve encoding and other settings. Do not add missing keys. Save, reopen the game and benchmark.\n",self.path.display());
        for r in &self.audit.rows {
            if !r.changed {continue;}
            let _=writeln!(out,"Line {} {} — {}\nWhy: {}\nFind: {}\nReplace with: {}\n",r.line,r.section,r.key,r.reason,r.original_line,r.replacement_line);
        }
        if self.changes.is_empty(){out.push_str("No changes recommended for the settings found.\n");}
        if !self.audit.missing.is_empty(){let _=writeln!(out,"Unavailable (do not add): {}",self.audit.missing.join(", "));}
        out
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Adapter { Bo3, Unreal, Cod23 }
#[derive(Clone,Debug)]
struct Rule { key:&'static str, target:String, allowed:&'static [&'static str] }
fn rule(r:&mut Vec<Rule>,key:&'static str,target:impl ToString,allowed:&'static [&'static str]) {
    let target=target.to_string();
    if let Some(x)=r.iter_mut().find(|x|x.key==key) { x.target=target; x.allowed=allowed; } else { r.push(Rule{key,target,allowed}); }
}
#[derive(Clone, Debug)]
pub struct Plan { pub path: PathBuf, pub before: Vec<u8>, pub after: Vec<u8>, pub changes: Vec<String>, pub audit: Audit }
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Undo { pub path: PathBuf, pub backup: PathBuf, before_hash:[u8;32], after_hash:[u8;32] }

pub fn command(name: &str) -> Command {
    let mut c = Command::new(name);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    c
}
fn text_file(p: &Path, limit: u64) -> io::Result<String> {
    let mut s = String::new();
    let f = fs::File::open(p)?;
    f.take(limit + 1).read_to_string(&mut s)?;
    if s.len() as u64 > limit { return Err(io::Error::new(io::ErrorKind::InvalidData, "File exceeds limit")); }
    Ok(s)
}
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                let mut v = String::new();
                while let Some(x) = it.next() {
                    if x == '"' { break; }
                    if x == '\\' {
                        match it.peek().copied() {
                            Some('\\' | '"') => v.push(it.next().unwrap()),
                            _ => v.push(x),
                        }
                    } else { v.push(x); }
                }
                out.push(v);
            }
            '{' | '}' => out.push(c.to_string()),
            '/' if it.peek() == Some(&'/') => { for x in it.by_ref() { if x == '\n' { break; } } }
            _ => {}
        }
    }
    out
}
fn value(t: &[String], key: &str) -> Option<String> {
    t.windows(2).find(|w| w[0].eq_ignore_ascii_case(key)).map(|w| w[1].clone())
}
fn steam_roots(extra: &str) -> BTreeSet<PathBuf> {
    let mut roots = BTreeSet::new();
    for name in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(p) = env::var_os(name) { roots.insert(PathBuf::from(p).join("Steam")); }
    }
    #[cfg(windows)]
    for (key, name) in [(r"HKCU\Software\Valve\Steam", "SteamPath"), (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"), (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath")] {
        if let Ok(o) = command("reg.exe").args(["query", key, "/v", name]).output() {
            if o.status.success() {
                for line in String::from_utf8_lossy(&o.stdout).lines() {
                    if let Some((_, p)) = line.split_once("REG_SZ") { roots.insert(PathBuf::from(p.trim())); }
                }
            }
        }
    }
    if !extra.trim().is_empty() { roots.insert(PathBuf::from(extra.trim())); }
    let mut libs = BTreeSet::new();
    for root in roots {
        if !root.join("steamapps").is_dir() { continue; }
        for p in [root.join("steamapps/libraryfolders.vdf"), root.join("config/libraryfolders.vdf")] {
            if let Ok(s) = text_file(&p, 4*1024*1024) {
                for w in tokens(&s).windows(2) {
                    if w[0].eq_ignore_ascii_case("path") || (w[0].parse::<u32>().is_ok() && Path::new(&w[1]).is_absolute()) {
                        let p = PathBuf::from(&w[1]);
                        if p.join("steamapps").is_dir() { libs.insert(p); }
                    }
                }
            }
        }
        libs.insert(root);
    }
    libs
}
fn safe_component(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':'])
}
pub fn scan(extra: &str) -> (Vec<Game>, usize) {
    let libs = steam_roots(extra);
    let mut games = Vec::new();
    let mut seen = HashSet::new();
    for lib in &libs {
        let Ok(entries) = fs::read_dir(lib.join("steamapps")) else { continue };
        for e in entries.flatten() {
            let n = e.file_name();
            let n = n.to_string_lossy();
            if !n.starts_with("appmanifest_") || !n.ends_with(".acf") { continue; }
            let Ok(s) = text_file(&e.path(), 1024*1024) else { continue };
            let t = tokens(&s);
            let (Some(id), Some(name), Some(folder)) = (value(&t, "appid"), value(&t, "name"), value(&t, "installdir")) else { continue };
            if !safe_component(&folder) || id.parse::<u32>().is_err() { continue; }
            let dir = lib.join("steamapps/common").join(folder);
            if dir.is_dir() && seen.insert((id.clone(), fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone()))) {
                games.push(Game { id, name, dir, library: lib.clone() });
            }
        }
    }
    games.sort_by_cached_key(|g| g.name.to_lowercase());
    (games, libs.len())
}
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
fn normalized(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect() }
fn candidate(p: &Path) -> bool {
    let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if n.contains("backup") || n.contains("default") || n.contains("ogbak") { return false; }
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !["ini","cfg","cst","txt","txt0","txt1","vdf","json","xml","toml","yaml","yml"].contains(&ext.as_str()) { return false; }
    if n.starts_with("s.1.0.cod") {return true;}
    ["config","setting","graphic","video","option","render","display","prefs"].iter().any(|x| n.contains(x))
}
fn walk(root: &Path, depth: u8, budget: &mut usize, out: &mut BTreeSet<PathBuf>) {
    if depth == 0 || *budget == 0 { return; }
    let Ok(rd) = fs::read_dir(root) else { return };
    for e in rd.flatten() {
        if *budget == 0 { break; }
        *budget -= 1;
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        if t.is_symlink() { continue; }
        if t.is_file() && candidate(&p) {
            if e.metadata().map(|m| m.len() <= 2*1024*1024).unwrap_or(false) { out.insert(p); }
        } else if t.is_dir() && !["content","paks","assets","mods","workshop","zone","logs","binaries","shadercache","screenshots","saves","savegames"].contains(&e.file_name().to_string_lossy().to_lowercase().as_str()) {
            #[cfg(windows)] {
                use std::os::windows::fs::MetadataExt;
                if e.metadata().map(|m| m.file_attributes() & 0x400 != 0).unwrap_or(true) { continue; }
            }
            walk(&p, depth-1, budget, out);
        }
    }
}
pub fn discover(g: &Game, extra: &str) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    roots.insert(g.dir.clone());
    for sub in ["players","cfg","Config","Saved/Config"] { roots.insert(g.dir.join(sub)); }
    let mut user_roots = Vec::new();
    for key in ["LOCALAPPDATA","APPDATA","USERPROFILE","OneDrive","OneDriveConsumer","OneDriveCommercial"] {
        if let Some(p) = env::var_os(key) {
            let p = PathBuf::from(p);
            if key == "LOCALAPPDATA" || key == "APPDATA" { user_roots.push(p); }
            else { user_roots.push(p.join("Documents")); if key == "USERPROFILE" { user_roots.push(p.join("Saved Games")); } }
        }
    }
    let aliases = match g.id.as_str() {
        "1938090" | "2519060" | "3595270" => vec!["Call of Duty", "Call of Duty MWIII", "Call of Duty Modern Warfare", "Activision/Call of Duty"],
        "2074920" => vec!["M1"],
        "730" => vec!["Counter-Strike 2"],
        _ => vec![],
    };
    let name = normalized(&g.name);
    let folder = normalized(&g.dir.file_name().unwrap_or_default().to_string_lossy());
    for root in user_roots {
        for alias in &aliases { roots.insert(root.join(alias)); }
        if let Ok(rd) = fs::read_dir(root) {
            for e in rd.flatten().take(4096) {
                let n = normalized(&e.file_name().to_string_lossy());
                if !n.is_empty() && (n == name || n == folder) { roots.insert(e.path()); }
            }
        }
    }
    let mut steam = steam_roots("");
    steam.insert(g.library.clone());
    for root in steam {
        if let Ok(rd) = fs::read_dir(root.join("userdata")) {
            for e in rd.flatten().take(128) { roots.insert(e.path().join(&g.id).join("local/cfg")); }
        }
    }
    if !extra.trim().is_empty() {
        let p = PathBuf::from(extra.trim());
        if p.is_file() { return vec![p]; }
        if p.is_dir() { roots.insert(p); }
    }
    let mut out = BTreeSet::new();
    let mut budget=22000;
    for r in roots {if budget==0{break;}let mut local=budget.min(3500);let initial=local;walk(&r,5,&mut local,&mut out);budget-=initial-local;}
    out.into_iter().take(500).collect()
}
pub fn level(s: &Specs, mode: Mode) -> u32 {
    let gpu = s.gpu.to_lowercase();
    let known_mid = ["rtx 3060","rtx 4060","rtx 5060","rx 6600","rx 7600","arc a750","arc b580"].iter().any(|x| gpu.contains(x));
    let known_high = ["rtx 4080","rtx 4090","rtx 5080","rtx 5090","rx 7900 xt","rx 9070 xt"].iter().any(|x| gpu.contains(x));
    let base: u32 = if s.ram >= 16 && s.threads >= 8 && (known_high || s.vram >= 12) { 3 } else if s.ram >= 12 && s.threads >= 6 && (known_mid || s.vram >= 6) { 2 } else { 1 };
    match mode { Mode::Performance => base.saturating_sub(1), Mode::Balanced => base, Mode::Quality => (base+1).min(3) }
}
fn adapter(g:&Game,p:&Path)->Option<Adapter> {
    let n=p.file_name()?.to_str()?.to_ascii_lowercase();
    if g.id=="311210" && n=="config.ini" && fs::canonicalize(p).ok()?==fs::canonicalize(g.dir.join("players/config.ini")).ok()? {return Some(Adapter::Bo3);}
    if ["1938090","2519060"].contains(&g.id.as_str()) && ["options.4.cod23.cst","options.br.4.cod23.cst","options.mp.4.cod23.cst","options.sp.4.cod23.cst"].contains(&n.as_str()) && p.parent()?.file_name()?.to_str()?.eq_ignore_ascii_case("players") {
        return Some(Adapter::Cod23);
    }
    if n=="gameusersettings.ini" {return Some(Adapter::Unreal);}
    None
}
fn make_rules(a:Adapter,s:&Specs,mode:Mode,g:Goals)->Vec<Rule> {
    let mut r=Vec::new(); let f=g.0;
    let l=level(s,mode);
    let gpu=if f[4] {l.saturating_sub(1).min(1)} else {l};
    let cpu=if f[3] {l.saturating_sub(1).min(1)} else {l};
    let tex=if f[5] {l.min(1)} else {l};
    let fps=s.fps.clamp(30,240);
    let boolean=&["true","false"];
    match a {
        Adapter::Cod23=>{
            if f[0] {rule(&mut r,"CapFps","true",boolean);rule(&mut r,"MaxFpsInGame",fps,&[]);}
            if f[1]||f[5] {rule(&mut r,"TextureQuality",3-tex,&[]);}
            if f[1]||f[4] {
                rule(&mut r,"ShadowQuality",["Very_Low","Low","Medium","High"][gpu as usize],&["Very_Low","Low","Medium","High","Very_High"]);
                rule(&mut r,"VolumetricQuality",["QUALITY_LOW","QUALITY_LOW","QUALITY_MEDIUM","QUALITY_HIGH"][gpu as usize],&["QUALITY_LOW","QUALITY_MEDIUM","QUALITY_HIGH"]);
                rule(&mut r,"SSRMode",if gpu>=3 {"Deferred HQ"} else if gpu>=2 {"Deferred LQ"} else {"Off"},&["Off","Deferred LQ","Deferred HQ"]);
                rule(&mut r,"ParticleQuality",["very low","low","medium","high"][gpu as usize],&["very low","low","medium","high"]);
            }
            if f[1]||f[3] {rule(&mut r,"ModelQuality",["Low Quality","Low Quality","Medium Quality","High Quality"][cpu as usize],&["Low Quality","Medium Quality","High Quality"]);}
            if f[2] && (s.gpu.to_ascii_lowercase().contains("nvidia") || s.gpu.to_ascii_lowercase().contains("rtx")) {rule(&mut r,"NvidiaReflex","Enabled",&["Disabled","Enabled","Enabled + boost"]);}
            if f[4] {rule(&mut r,"ResolutionMultiplier",if l==0 {75} else {85},&[]);}
            if f[5] {rule(&mut r,"VideoMemoryScale",if s.vram==0 || s.vram<=6 {"0.650000"} else {"0.750000"},&[]);}
            if f[6] {
                rule(&mut r,"DepthOfField","false",boolean);
                rule(&mut r,"EnableVelocityBasedBlur","false",boolean);
                rule(&mut r,"TextureFilter","TEXTURE_FILTER_ANISO16X",&["TEXTURE_FILTER_NEAREST","TEXTURE_FILTER_LINEAR","TEXTURE_FILTER_ANISO2X","TEXTURE_FILTER_ANISO4X","TEXTURE_FILTER_ANISO8X","TEXTURE_FILTER_ANISO16X","TEXTURE_FILTER_CMP"]);
            }
            if f[7] {rule(&mut r,"DisplayGamma","BT709_sRGB",&["BT709_sRGB","BT709_BT1886"]);}
            if f[8] {rule(&mut r,"MaxFpsInMenu",60,&[]);rule(&mut r,"MaxFpsOutOfFocus",30,&[]);}
            if f[9] {rule(&mut r,"VSync","disabled",&["disabled","100%","50%","33%","25%"]);}
            if f[10] {rule(&mut r,"DLSSFrameGeneration","false",boolean);rule(&mut r,"FSRFrameInterpolation","false",boolean);}
        }
        Adapter::Bo3=>{
            if f[0] {rule(&mut r,"MaxFPS",fps,&[]);}
            if f[1]||f[5] {rule(&mut r,"TextureQuality",3-tex,&[]);}
            if f[1]||f[4] {
                rule(&mut r,"ShadowFiltering",u32::from(gpu>=2),&[]);
                rule(&mut r,"SpotShadowTextureSize",512u32<<gpu.min(2),&[]);
                rule(&mut r,"OmniShadowTextureSize",128u32<<gpu.min(2),&[]);
                rule(&mut r,"VolumetricLightingEnabled",u32::from(gpu>=3),&[]);
            }
            if f[2] {rule(&mut r,"MaxFrameLatency",1,&[]);}
            if f[4] {rule(&mut r,"ResolutionPercent",if l==0 {75} else {85},&[]);}
            if f[6] {rule(&mut r,"MotionBlur","Off",&["Off","Auto","On"]);}
            if f[9] {rule(&mut r,"Vsync",0,&[]);}
        }
        Adapter::Unreal=>{
            if f[0] {rule(&mut r,"FrameRateLimit",format!("{fps}.000000"),&[]);}
            if f[1]||f[4] {
                rule(&mut r,"sg.ShadowQuality",gpu.saturating_sub(1),&[]);
                rule(&mut r,"sg.EffectsQuality",gpu,&[]);
                rule(&mut r,"sg.PostProcessQuality",gpu.saturating_sub(1),&[]);
            }
            if f[1]||f[3] {rule(&mut r,"sg.ViewDistanceQuality",cpu,&[]);rule(&mut r,"sg.FoliageQuality",cpu.saturating_sub(1),&[]);}
            if f[1]||f[5] {rule(&mut r,"sg.TextureQuality",tex,&[]);}
            if f[4] {rule(&mut r,"sg.ResolutionQuality","85.0",&[]);}
            if f[6] {rule(&mut r,"sg.AntiAliasingQuality",l.max(1),&[]);}
            if f[9] {rule(&mut r,"bUseVSync","False",boolean);}
        }
    }
    r
}
fn valid_override(r:&Rule,v:&str)->bool {
    if v.is_empty()||v.len()>64||v.contains(['\n','\r','"','\0',';']) {return false;}
    if !r.allowed.is_empty(){return r.allowed.contains(&v);}
    let Ok(n)=v.parse::<f64>() else {return false;};
    if !n.is_finite(){return false;}
    match r.key {
        "MaxFPS"|"MaxFpsInGame"|"FrameRateLimit" => (30.0..=240.0).contains(&n)&&n.fract()==0.0,
        "MaxFpsInMenu"|"MaxFpsOutOfFocus" => (30.0..=120.0).contains(&n)&&n.fract()==0.0,
        "ResolutionMultiplier"|"ResolutionPercent"|"sg.ResolutionQuality" => (50.0..=100.0).contains(&n)&&n.fract()==0.0,
        "VideoMemoryScale" => (0.50..=0.90).contains(&n),
        "TextureQuality"|"sg.TextureQuality"|"sg.ShadowQuality"|"sg.EffectsQuality"|"sg.PostProcessQuality"|"sg.ViewDistanceQuality"|"sg.FoliageQuality"|"sg.AntiAliasingQuality" => (0.0..=3.0).contains(&n)&&n.fract()==0.0,
        _ => v==r.target,
    }
}
fn key_base(k:&str,a:Adapter)->Option<&str> {
    if a!=Adapter::Cod23 {return Some(k);}
    let (base,version)=k.split_once(':')?;
    let (major,minor)=version.split_once('.')?;
    if major.is_empty()||minor.is_empty()||!major.bytes().all(|c|c.is_ascii_digit())||!minor.bytes().all(|c|c.is_ascii_digit()) {return None;}
    Some(base)
}
fn values_equal(old:&str,r:&Rule)->Result<bool,String> {
    if !r.allowed.is_empty() {
        if !r.allowed.iter().any(|x|x.eq_ignore_ascii_case(old)) {return Err(format!("Unsupported value for {}: {old}",r.key));}
        return Ok(old.eq_ignore_ascii_case(&r.target));
    }
    let a=old.parse::<f64>().map_err(|_|format!("Invalid number for {}",r.key))?;
    let b=r.target.parse::<f64>().map_err(|_|format!("Invalid target for {}",r.key))?;
    if !a.is_finite()||!b.is_finite()||a<0.0 {return Err(format!("Invalid numeric range for {}",r.key));}
    if !["VideoMemoryScale","FrameRateLimit","sg.ResolutionQuality"].contains(&r.key) && a.fract()!=0.0 {return Err(format!("Expected integer for {}",r.key));}
    Ok(a==b)
}
fn rewrite_audit(src:&str,a:Adapter,rules:&[Rule])->Result<(String,Vec<String>,Audit),String> {
    let mut section=String::new(); let mut output=String::with_capacity(src.len()); let mut changes=Vec::new(); let mut seen=HashSet::new();let mut matched=0;let mut rows=Vec::with_capacity(rules.len());
    for (index,line) in src.split_inclusive('\n').enumerate() {
        let body=line.trim_end_matches(['\r','\n']);let end=&line[body.len()..];let trimmed=body.trim().trim_start_matches('\u{feff}');
        if trimmed.starts_with('[')&&trimmed.ends_with(']') {section=trimmed.to_ascii_lowercase();}
        if !trimmed.starts_with([';','#','/']) {
            if let Some((left,right))=body.split_once('=') {
                let k=left.trim().trim_start_matches('\u{feff}');
                if let Some(base)=key_base(k,a) {
                    let valid=a!=Adapter::Unreal||if base.to_ascii_lowercase().starts_with("sg.") {section=="[scalabilitygroups]"} else {section=="[/script/engine.gameusersettings]"};
                    if let Some(r)=rules.iter().find(|r|valid&&base.eq_ignore_ascii_case(r.key)) {
                        if !seen.insert(r.key) {return Err(format!("Duplicate setting: {k}"));}
                        let raw=right.trim_start();let leading=&right[..right.len()-raw.len()];
                        let len=if a==Adapter::Unreal {raw.find(|c:char|c.is_whitespace()||c==';'||c=='/').unwrap_or(raw.len())} else {
                            if !raw.starts_with('"') {return Err(format!("Expected quoted value: {k}"));}
                            raw[1..].find('"').map(|i|i+2).ok_or_else(||format!("Unclosed value: {k}"))?
                        };
                        let old=&raw[..len];let suffix=&raw[len..];
                        if !suffix.trim().is_empty()&&!suffix.trim_start().starts_with(';')&&!suffix.trim_start().starts_with("//") {return Err(format!("Unexpected syntax: {k}"));}
                        let val=if a==Adapter::Unreal {old} else {&old[1..old.len()-1]};
                        let changed=!values_equal(val,r)?;
                        let new=if a==Adapter::Unreal {r.target.clone()} else {format!("\"{}\"",r.target)};
                        let replacement=if changed {format!("{left}={leading}{new}{suffix}")} else {body.to_owned()};
                        rows.push(Setting{key:k.to_owned(),section:section.clone(),line:index+1,current:val.to_owned(),recommended:r.target.clone(),original_line:body.trim_start_matches('\u{feff}').to_owned(),replacement_line:replacement.trim_start_matches('\u{feff}').to_owned(),changed,reason:explanation(r.key)});
                        if !changed {matched+=1;output.push_str(line);}
                        else {
                            changes.push(format!("{k}: {old} -> {new}"));
                            output.push_str(&replacement);output.push_str(end);
                        }
                        continue;
                    }
                }
            }
        }
        output.push_str(line);
    }
    let missing=rules.iter().filter(|r|!seen.contains(r.key)).map(|r|r.key.into()).collect();
    Ok((output,changes,Audit{matched,missing,total:rules.len(),rows}))
}
#[cfg(test)]
fn rewrite(src:&str,unreal:bool,rules:&[(&'static str,String)])->Result<(String,Vec<String>),String> {
    let rules:Vec<_>=rules.iter().map(|(key,target)|Rule{key,target:target.clone(),allowed:&[]}).collect();
    rewrite_audit(src,if unreal {Adapter::Unreal} else {Adapter::Bo3},&rules).map(|(a,b,_)|(a,b))
}
pub fn supported(g:&Game,p:&Path)->bool {adapter(g,p).is_some()}
pub fn preview_custom(g:&Game,p:&Path,s:&Specs,mode:Mode,goals:Goals,overrides:&[(String,String)])->Result<Plan,String> {
    if s.cpu.trim().is_empty()||s.gpu.trim().is_empty()||s.ram==0||s.threads==0||s.fps==0 {return Err("Complete hardware settings first.".into());}
    let p=fs::canonicalize(p).map_err(|e|e.to_string())?;
    let a=adapter(g,&p).ok_or("No safe write adapter for this file. Research only.")?;
    let mut rules=make_rules(a,s,mode,goals);
    for (key,value) in overrides { if let Some(r)=rules.iter_mut().find(|r|r.key.eq_ignore_ascii_case(key)) {if !valid_override(r,value){return Err(format!("Override outside supported range: {key}"));}r.target=value.clone();}else{return Err(format!("Override is not part of the selected goals for this adapter: {key}"));} }
    if rules.is_empty() {return Err("No supported settings for these goals and this file.".into());}
    let src=text_file(&p,2*1024*1024).map_err(|e|e.to_string())?;
    if src.contains('\0') {return Err("Binary or unsupported encoding.".into());}
    let (after,changes,audit)=rewrite_audit(&src,a,&rules)?;
    Ok(Plan{path:p,before:src.into_bytes(),after:after.into_bytes(),changes,audit})
}
pub(crate) fn digest(bytes:&[u8])->[u8;32] {
    use sha2::{Digest,Sha256};
    Sha256::digest(bytes).into()
}
pub(crate) fn read_bounded(p:&Path)->Result<Vec<u8>,String> {
    let f=fs::File::open(p).map_err(|e|e.to_string())?;
    let mut bytes=Vec::new();
    f.take(2*1024*1024+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>2*1024*1024 {return Err("Configuration exceeds size limit.".into());}
    Ok(bytes)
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
pub(crate) fn unique(p:&Path, tag:&str) -> PathBuf {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut n = p.as_os_str().to_owned(); n.push(format!(".{tag}.{}.{t}",std::process::id())); PathBuf::from(n)
}
pub(crate) fn write_new(p:&Path, data:&[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().create_new(true).write(true).open(p)?;
    f.write_all(data)?; f.sync_all()
}
pub(crate) fn replace(p:&Path, expected:&[u8], bytes:&[u8]) -> Result<(),String> {
    let tmp=unique(p,"ogtmp");
    let result=(|| -> io::Result<()> {
        write_new(&tmp,bytes)?;
        fs::set_permissions(&tmp,fs::metadata(p)?.permissions())?;
        if read_bounded(p).map_err(io::Error::other)? != expected { return Err(io::Error::other("File changed since preview")); }
        fs::rename(&tmp,p)
    })();
    if result.is_err() { let _=fs::remove_file(&tmp); }
    result.map_err(|e|e.to_string())
}
pub fn prepare_undo(plan:&Plan)->Result<Undo,String>{
    if plan.before==plan.after||plan.changes.is_empty(){return Err("No changes needed; file untouched.".into());}
    if read_bounded(&plan.path)?!=plan.before{return Err("File changed. Review again.".into());}
    let backup=unique(&plan.path,"ogbak");
    write_new(&backup,&plan.before).map_err(|e|e.to_string())?;
    let u=Undo{path:plan.path.clone(),backup,before_hash:digest(&plan.before),after_hash:digest(&plan.after)};
    if digest(&read_bounded(&u.backup)?)!=u.before_hash{return Err("Backup verification failed.".into());}
    Ok(u)
}
pub fn apply_prepared(plan:Plan,u:&Undo)->Result<(),String>{
    if plan.path!=u.path||digest(&plan.before)!=u.before_hash||digest(&plan.after)!=u.after_hash{return Err("Prepared journal does not match review.".into());}
    if digest(&read_bounded(&u.backup)?)!=u.before_hash{return Err("Prepared backup changed.".into());}
    replace(&u.path,&plan.before,&plan.after).map_err(|e|format!("{e}; backup: {}",u.backup.display()))?;
    if digest(&read_bounded(&u.path)?)!=u.after_hash{return Err(format!("Write verification failed; backup: {}",u.backup.display()));}
    Ok(())
}
#[cfg(test)]
pub fn apply(plan:Plan)->Result<Undo,String>{let u=prepare_undo(&plan)?;apply_prepared(plan,&u)?;Ok(u)}
pub fn check_restore(u:&Undo)->Result<(),String>{
    if digest(&read_bounded(&u.backup)?)!=u.before_hash{return Err("Backup changed; restore refused.".into());}
    let h=digest(&read_bounded(&u.path)?);
    if h!=u.before_hash&&h!=u.after_hash{return Err("Current config changed; restore refused.".into());}
    Ok(())
}
pub fn restore(u:&Undo)->Result<(),String>{
    let original=read_bounded(&u.backup)?;
    if digest(&original)!=u.before_hash{return Err("Backup changed; restore refused.".into());}
    let current=read_bounded(&u.path)?;let h=digest(&current);
    if h==u.before_hash{return Ok(());}
    if h!=u.after_hash{return Err("Current config changed; restore refused to avoid overwriting newer edits.".into());}
    replace(&u.path,&current,&original)?;
    if digest(&read_bounded(&u.path)?)!=u.before_hash{return Err("Restore verification failed; backup retained.".into());}
    Ok(())
}
pub fn lookup(name:&str) -> Result<String,String> {
    let agent=ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(10)).user_agent("Optimized-Games/2.0 (config research)").build();
    let url="https://www.pcgamingwiki.com/w/api.php";
    let search=agent.get(url).query("action","query").query("list","search").query("srsearch",name).query("srlimit","5").query("format","json").call().map_err(|e|e.to_string())?;
    let j:serde_json::Value=serde_json::from_reader(search.into_reader().take(512*1024)).map_err(|e|e.to_string())?;
    let titles=j["query"]["search"].as_array().ok_or("No search results")?;
    let mut out=String::new();
    for t in titles {
        if let Some(title)=t["title"].as_str() {
            out.push_str(title); out.push('\n');
            if let Some(id)=t["pageid"].as_u64() { out.push_str(&format!("https://www.pcgamingwiki.com/wiki/Special:Redirect/page/{id}\n")); }
        }
    }
    if let Some(title)=titles.first().and_then(|t|t["title"].as_str()) {
        let response=agent.get(url).query("action","parse").query("page",title).query("prop","sections").query("format","json").call();
        if let Ok(r)=response {
            if let Ok(j)=serde_json::from_reader::<_,serde_json::Value>(r.into_reader().take(512*1024)) {
                if let Some(secs)=j["parse"]["sections"].as_array() {
                    if let Some(idx)=secs.iter().find(|s|s["line"].as_str().unwrap_or("").to_lowercase().contains("configuration file")).and_then(|s|s["index"].as_str()) {
                        if let Ok(r)=agent.get(url).query("action","parse").query("page",title).query("section",idx).query("prop","wikitext").query("format","json").call() {
                            if let Ok(j)=serde_json::from_reader::<_,serde_json::Value>(r.into_reader().take(512*1024)) {
                                if let Some(t)=j["parse"]["wikitext"]["*"].as_str() { out.push_str("\nPossible config location (unverified wiki markup):\n"); out.extend(t.chars().take(5000)); }
                            }
                        }
                    }
                }
            }
        }
    }
    if out.is_empty() { Err("No wiki results. Use browser search.".into()) } else { Ok(out) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn vdf_paths() { let t=tokens(r#""libraryfolders" { "1" { "path" "D:\\SteamLibrary" } }"#); assert_eq!(value(&t,"path").unwrap(),r"D:\SteamLibrary"); }
    #[test] fn path_guard() { for bad in ["..","../a","C:bad","a/b",r"a\b"] { assert!(!safe_component(bad)); } assert!(safe_component("Call of Duty")); }
    #[test] fn preserves_lines() { let s="[ScalabilityGroups]\r\nsg.ShadowQuality=3 ; hi\r\n[Other]\r\nsg.ShadowQuality=3\r\n"; let (a,c)=rewrite(s,true,&[("sg.ShadowQuality","1".into())]).unwrap(); assert_eq!(a,"[ScalabilityGroups]\r\nsg.ShadowQuality=1 ; hi\r\n[Other]\r\nsg.ShadowQuality=3\r\n"); assert_eq!(c.len(),1); }
    #[test] fn bo3_comment() { let (a,c)=rewrite("MaxFPS = \"60\" // limit\nOther = 1",false,&[("MaxFPS","144".into())]).unwrap(); assert_eq!(a,"MaxFPS = \"144\" // limit\nOther = 1"); assert_eq!(c.len(),1); }
    #[test] fn duplicate_rejected() { assert!(rewrite("[ScalabilityGroups]\nsg.ShadowQuality=2\nsg.ShadowQuality=3",true,&[("sg.ShadowQuality","1".into())]).is_err()); }
    #[test] fn unsupported_value_rejected() { assert!(rewrite("[ScalabilityGroups]\nsg.ShadowQuality=abc",true,&[("sg.ShadowQuality","1".into())]).is_err()); }
    #[test] fn hardware_levels() { let s=Specs{gpu:"RTX 4060".into(),ram:32,threads:12,..Default::default()}; assert_eq!(level(&s,Mode::Performance),1); assert_eq!(level(&s,Mode::Balanced),2); assert_eq!(level(&s,Mode::Quality),3); }
    #[test] fn cod23_versioned_audit() {
        let rules=vec![Rule{key:"VSync",target:"disabled".into(),allowed:&["disabled","100%"]},Rule{key:"MaxFpsInGame",target:"144".into(),allowed:&[]},Rule{key:"VideoMemoryScale",target:"0.750000".into(),allowed:&[]},Rule{key:"CapFps",target:"true".into(),allowed:&["true","false"]}];
        let src="\u{feff}VSync:0.1 = \"100%\" // comment\r\nMaxFpsInGame:0.0 = \"144\"\r\nVideoMemoryScale:1.0 = \"0.75\"\r\nOther:0.0 = \"abc\"\r\n";
        let (out,changes,audit)=rewrite_audit(src,Adapter::Cod23,&rules).unwrap();
        assert_eq!((changes.len(),audit.matched,audit.missing.len(),audit.total),(1,2,1,4));
        assert!(out.starts_with("\u{feff}VSync:0.1 = \"disabled\" // comment\r\n"));
        assert!(out.contains("Other:0.0 = \"abc\"\r\n"));
        let (again,d,a)=rewrite_audit(&out,Adapter::Cod23,&rules).unwrap();assert_eq!(again,out);assert!(d.is_empty());assert_eq!(a.matched,3);
    }
    #[test] fn cod23_duplicate_rejected() {let r=vec![Rule{key:"MaxFpsInGame",target:"144".into(),allowed:&[]}];assert!(rewrite_audit("MaxFpsInGame:0.0=\"60\"\nMaxFpsInGame:1.0=\"90\"",Adapter::Cod23,&r).is_err());}
    #[test] fn cod23_enum_rejected() {let r=vec![Rule{key:"VSync",target:"disabled".into(),allowed:&["disabled","100%"]}];assert!(rewrite_audit("VSync:0.1=\"unknown\"",Adapter::Cod23,&r).is_err());}
    #[test] fn ue_section_isolation() {let r=vec![Rule{key:"FrameRateLimit",target:"144.0".into(),allowed:&[]}];let (o,d,a)=rewrite_audit("[Other]\nFrameRateLimit=60\n[/Script/Engine.GameUserSettings]\nFrameRateLimit=144.000000\n",Adapter::Unreal,&r).unwrap();assert!(d.is_empty());assert_eq!(a.matched,1);assert!(o.contains("[Other]\nFrameRateLimit=60"));}
    #[test] fn independent_goals() {let mut g=Goals([false;11]);g.0[7]=true;let r=make_rules(Adapter::Cod23,&Specs::default(),Mode::Balanced,g);assert_eq!(r.len(),1);assert_eq!(r[0].key,"DisplayGamma");assert!(make_rules(Adapter::Unreal,&Specs::default(),Mode::Balanced,g).is_empty());}
    #[test] fn no_op_rejected() {let p=Plan{path:PathBuf::from("never-write"),before:vec![1],after:vec![1],changes:vec![],audit:Audit::default()};assert!(apply(p).is_err());}
    #[test] fn manual_rows_and_report() {
        let src="\u{feff}MaxFPS = \"60\" // limit\r\nOther=\"7\"\r\n";
        let rules=[Rule{key:"MaxFPS",target:"144".into(),allowed:&[]}];
        let (out,changes,audit)=rewrite_audit(src,Adapter::Bo3,&rules).unwrap();
        assert_eq!(audit.rows[0].line,1);
        assert_eq!(audit.rows[0].original_line,"MaxFPS = \"60\" // limit");
        assert_eq!(audit.rows[0].replacement_line,"MaxFPS = \"144\" // limit");
        let p=Plan{path:PathBuf::from("config.ini"),before:src.as_bytes().to_vec(),after:out.into_bytes(),changes,audit};
        let report=p.manual_report();assert!(report.contains("Find: MaxFPS = \"60\" // limit"));assert!(report.contains("Replace with: MaxFPS = \"144\" // limit"));assert!(!report.contains("Other="));
    }
    #[test] fn restore_refuses_changed_config_and_backup() {
        let dir=std::env::temp_dir().join(format!("og-guard-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir(&dir).unwrap();
        let p=dir.join("config.ini");fs::write(&p,b"old").unwrap();
        let u=apply(Plan{path:p.clone(),before:b"old".to_vec(),after:b"new".to_vec(),changes:vec!["test".into()],audit:Audit::default()}).unwrap();
        fs::write(&p,b"external").unwrap();assert!(restore(&u).is_err());assert_eq!(fs::read(&p).unwrap(),b"external");
        fs::write(&p,b"new").unwrap();fs::write(&u.backup,b"tampered").unwrap();assert!(restore(&u).is_err());assert_eq!(fs::read(&p).unwrap(),b"new");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn override_bounds() {
        let r=Rule{key:"VideoMemoryScale",target:"0.75".into(),allowed:&[]};
        assert!(valid_override(&r,"0.80"));assert!(!valid_override(&r,"1.5"));assert!(!valid_override(&r,"NaN"));
        let r=Rule{key:"VSync",target:"disabled".into(),allowed:&["disabled","100%"]};
        assert!(valid_override(&r,"100%"));assert!(!valid_override(&r,"true"));assert!(!valid_override(&r,"disabled\nbad"));
    }
    #[test] fn prepared_backup_can_recover_unwritten_and_written_file(){
        let d=std::env::temp_dir().join(format!("og-prepare-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir(&d).unwrap();
        let p=d.join("config.ini");fs::write(&p,b"old").unwrap();
        let plan=Plan{path:p.clone(),before:b"old".to_vec(),after:b"new".to_vec(),changes:vec!["test".into()],audit:Audit::default()};
        let u=prepare_undo(&plan).unwrap();assert_eq!(fs::read(&p).unwrap(),b"old");check_restore(&u).unwrap();restore(&u).unwrap();
        apply_prepared(plan,&u).unwrap();assert_eq!(fs::read(&p).unwrap(),b"new");restore(&u).unwrap();assert_eq!(fs::read(&p).unwrap(),b"old");
        fs::remove_dir_all(d).unwrap();
    }
    #[test] fn parser_stress_roundtrip(){
        let r=vec![Rule{key:"MaxFpsInGame",target:"144".into(),allowed:&[]}];
        for i in 0..10_000u32{
            let value=30+i%211;
            let s=format!("// fixture {i}\r\nMaxFpsInGame:0.0 = \"{value}\" // comment\r\nUnrelated:0.0 = \"{i}\"\r\n");
            let (out,_,audit)=rewrite_audit(&s,Adapter::Cod23,&r).unwrap();assert_eq!(audit.rows.len(),1);assert!(out.contains(&format!("Unrelated:0.0 = \"{i}\"\r\n")));
            let (again,changes,_)=rewrite_audit(&out,Adapter::Cod23,&r).unwrap();assert_eq!(again,out);assert!(changes.is_empty());
        }
    }
    #[test] fn backup_roundtrip() { let dir=std::env::temp_dir().join(format!("og-test-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())); fs::create_dir(&dir).unwrap(); let p=dir.join("config.ini"); fs::write(&p,b"old").unwrap(); let plan=Plan{path:p.clone(),before:b"old".to_vec(),after:b"new".to_vec(),changes:vec!["fixture".into()],audit:Audit::default()}; let u=apply(plan).unwrap(); assert_eq!(fs::read(&p).unwrap(),b"new"); restore(&u).unwrap(); assert_eq!(fs::read(&p).unwrap(),b"old"); fs::remove_dir_all(dir).unwrap(); }
}
