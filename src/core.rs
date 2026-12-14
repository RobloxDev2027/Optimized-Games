use std::{collections::{BTreeSet, HashSet}, env, fs, io::{self, Read, Write}, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game { pub id: String, pub name: String, pub dir: PathBuf, pub library: PathBuf }
#[derive(Clone, Debug, Default)]
pub struct Specs { pub cpu: String, pub gpu: String, pub ram: u32, pub threads: u32, pub vram: u32, pub fps: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Performance, Balanced, Quality }
#[derive(Clone, Debug)]
pub struct Plan { pub path: PathBuf, pub before: Vec<u8>, pub after: Vec<u8>, pub changes: Vec<String> }
#[derive(Clone, Debug)]
pub struct Undo { pub plan: Plan, pub backup: PathBuf }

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
    if !["ini","cfg","cst","txt","vdf","json","xml","toml","yaml","yml"].contains(&ext.as_str()) { return false; }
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
        "1938090" | "2519060" | "3595270" => vec!["Call of Duty", "Call of Duty MWIII", "Call of Duty Modern Warfare"],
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
    for r in roots { let mut budget = 3500; walk(&r, 5, &mut budget, &mut out); }
    out.into_iter().take(500).collect()
}
pub fn level(s: &Specs, mode: Mode) -> u32 {
    let gpu = s.gpu.to_lowercase();
    let known_mid = ["rtx 3060","rtx 4060","rtx 5060","rx 6600","rx 7600","arc a750","arc b580"].iter().any(|x| gpu.contains(x));
    let known_high = ["rtx 4080","rtx 4090","rtx 5080","rtx 5090","rx 7900 xt","rx 9070 xt"].iter().any(|x| gpu.contains(x));
    let base: u32 = if s.ram >= 16 && s.threads >= 8 && (known_high || s.vram >= 12) { 3 } else if s.ram >= 12 && s.threads >= 6 && (known_mid || s.vram >= 6) { 2 } else { 1 };
    match mode { Mode::Performance => base.saturating_sub(1), Mode::Balanced => base, Mode::Quality => (base+1).min(3) }
}
fn rules(g: &Game, p: &Path, s: &Specs, mode: Mode) -> Option<(bool, Vec<(&'static str, String)>)> {
    let n = p.file_name()?.to_str()?.to_ascii_lowercase();
    let l = level(s, mode);
    let fps = s.fps.clamp(30, 240);
    if g.id == "311210" && n == "config.ini" && fs::canonicalize(p).ok()? == fs::canonicalize(g.dir.join("players/config.ini")).ok()? {
        return Some((false, vec![("MaxFPS",fps.to_string()),("TextureQuality",(3-l).to_string()),("ShadowFiltering",if l>=2 {"1"} else {"0"}.into()),("SpotShadowTextureSize",(512u32 << l.min(2)).to_string()),("OmniShadowTextureSize",(128u32 << l.min(2)).to_string()),("VolumetricLightingEnabled",if l>=3 {"1"} else {"0"}.into())]));
    }
    if n == "gameusersettings.ini" {
        return Some((true, vec![("sg.ShadowQuality",l.saturating_sub(1).to_string()),("sg.EffectsQuality",l.to_string()),("sg.PostProcessQuality",l.saturating_sub(1).to_string()),("sg.TextureQuality",l.to_string()),("sg.FoliageQuality",l.saturating_sub(1).to_string()),("sg.ViewDistanceQuality",l.max(1).to_string())]));
    }
    None
}
fn rewrite(src: &str, unreal: bool, rules: &[(&str,String)]) -> Result<(String,Vec<String>),String> {
    let mut section = String::new();
    let mut output = String::with_capacity(src.len());
    let mut changes = Vec::new();
    let mut seen = HashSet::new();
    for line in src.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r','\n']);
        let end = &line[body.len()..];
        let trimmed = body.trim().trim_start_matches('\u{feff}');
        if trimmed.starts_with('[') && trimmed.ends_with(']') { section = trimmed.to_ascii_lowercase(); }
        if (!unreal || section == "[scalabilitygroups]") && !trimmed.starts_with([';', '#', '/']) {
            if let Some((left,right)) = body.split_once('=') {
                let k = left.trim().trim_start_matches('\u{feff}');
                if let Some((_,new)) = rules.iter().find(|(key,_)| k.eq_ignore_ascii_case(key)) {
                    if !seen.insert(k.to_ascii_lowercase()) { return Err(format!("Duplicate setting: {k}")); }
                    let leading = &right[..right.len()-right.trim_start().len()];
                    let raw = right.trim_start();
                    let len = if unreal { raw.find(|c:char| !c.is_ascii_digit()).unwrap_or(raw.len()) } else {
                        if !raw.starts_with('"') { return Err(format!("Unrecognized value for {k}")); }
                        raw[1..].find('"').map(|i| i+2).ok_or_else(|| format!("Unclosed value for {k}"))?
                    };
                    let old = &raw[..len];
                    let suffix = &raw[len..];
                    if old.trim_matches('"').is_empty() || !old.trim_matches('"').chars().all(|c| c.is_ascii_digit()) || (!suffix.trim().is_empty() && !suffix.trim_start().starts_with(';') && !suffix.trim_start().starts_with("//")) { return Err(format!("Unexpected syntax for {k}")); }
                    let new = if unreal { new.clone() } else { format!("\"{new}\"") };
                    if old != new { changes.push(format!("{k}: {old} -> {new}")); }
                    output.push_str(&format!("{left}={leading}{new}{suffix}{end}"));
                    continue;
                }
            }
        }
        output.push_str(line);
    }
    Ok((output,changes))
}
pub fn preview(g: &Game, p: &Path, s: &Specs, mode: Mode) -> Result<Plan,String> {
    if s.cpu.trim().is_empty() || s.gpu.trim().is_empty() || s.ram == 0 || s.threads == 0 || s.fps == 0 { return Err("Complete CPU, GPU, RAM, threads and FPS settings first.".into()); }
    let p = fs::canonicalize(p).map_err(|e|e.to_string())?;
    let (ue,rules) = rules(g,&p,s,mode).ok_or("Discovered file, but no safe write adapter yet. Research only.")?;
    let src = text_file(&p,2*1024*1024).map_err(|e|e.to_string())?;
    if src.contains('\0') { return Err("Binary or unsupported encoding.".into()); }
    let (after,changes) = rewrite(&src,ue,&rules)?;
    if changes.is_empty() { return Err("No supported settings need changing, or none were found.".into()); }
    Ok(Plan { path:p,before:src.into_bytes(),after:after.into_bytes(),changes })
}
fn unique(p:&Path, tag:&str) -> PathBuf {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut n = p.as_os_str().to_owned(); n.push(format!(".{tag}.{}.{t}",std::process::id())); PathBuf::from(n)
}
fn write_new(p:&Path, data:&[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().create_new(true).write(true).open(p)?;
    f.write_all(data)?; f.sync_all()
}
fn replace(p:&Path, expected:&[u8], bytes:&[u8]) -> Result<(),String> {
    let tmp=unique(p,"ogtmp");
    let result=(|| -> io::Result<()> {
        write_new(&tmp,bytes)?;
        fs::set_permissions(&tmp,fs::metadata(p)?.permissions())?;
        if fs::read(p)? != expected { return Err(io::Error::other("File changed since preview")); }
        fs::rename(&tmp,p)
    })();
    if result.is_err() { let _=fs::remove_file(&tmp); }
    result.map_err(|e|e.to_string())
}
pub fn apply(plan:Plan) -> Result<Undo,String> {
    if fs::read(&plan.path).map_err(|e|e.to_string())? != plan.before { return Err("File changed. Preview again.".into()); }
    let backup=unique(&plan.path,"ogbak");
    write_new(&backup,&plan.before).map_err(|e|e.to_string())?;
    replace(&plan.path,&plan.before,&plan.after).map_err(|e|format!("{e}; backup: {}",backup.display()))?;
    Ok(Undo{plan,backup})
}
pub fn restore(u:&Undo) -> Result<(),String> {
    if fs::read(&u.backup).map_err(|e|e.to_string())? != u.plan.before { return Err("Backup changed.".into()); }
    replace(&u.plan.path,&u.plan.after,&u.plan.before)
}
pub fn lookup(name:&str) -> Result<String,String> {
    let agent=ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(10)).user_agent("Optimized-Games/1.0 (user-initiated config research)").build();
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
    #[test] fn backup_roundtrip() { let dir=std::env::temp_dir().join(format!("og-test-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())); fs::create_dir(&dir).unwrap(); let p=dir.join("config.ini"); fs::write(&p,b"old").unwrap(); let plan=Plan{path:p.clone(),before:b"old".to_vec(),after:b"new".to_vec(),changes:vec![]}; let u=apply(plan).unwrap(); assert_eq!(fs::read(&p).unwrap(),b"new"); restore(&u).unwrap(); assert_eq!(fs::read(&p).unwrap(),b"old"); fs::remove_dir_all(dir).unwrap(); }
}
