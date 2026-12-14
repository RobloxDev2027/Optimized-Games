use super::{Game,command,text_file};
use std::{collections::{BTreeSet,HashSet},env,fs,path::{Path,PathBuf}};
pub(super) fn tokens(s: &str) -> Vec<String> {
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
pub(super) fn value(t: &[String], key: &str) -> Option<String> {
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
pub(super) fn safe_component(s: &str) -> bool {
    !s.is_empty() && s.trim_end_matches([' ','.'])==s && !s.contains(['/', '\\', ':','\0','<','>','"','|','?','*']) && !s.chars().any(char::is_control) && !["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9","LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"].contains(&s.split('.').next().unwrap_or("").to_ascii_uppercase().as_str())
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
            let Some(manifest_id)=n.strip_prefix("appmanifest_").and_then(|n|n.strip_suffix(".acf")) else {continue;};
            let Ok(s) = text_file(&e.path(), 1024*1024) else { continue };
            let t = tokens(&s);
            let (Some(id), Some(name), Some(folder)) = (value(&t, "appid"), value(&t, "name"), value(&t, "installdir")) else { continue };
            if !safe_component(&folder) || id.parse::<u32>().is_err() || id!=manifest_id { continue; }
            let dir = lib.join("steamapps/common").join(folder);
            if dir.is_dir() && seen.insert((id.clone(), fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone()))) {
                games.push(Game { id, name, dir, library: lib.clone() });
            }
        }
    }
    games.sort_by_cached_key(|g| g.name.to_lowercase());
    (games, libs.len())
}
fn normalized(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect() }
fn candidate(p: &Path) -> bool {
    let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if n.contains("backup") || n.contains("default") || n.contains("ogbak") || n.contains("ogtmp") { return false; }
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !["ini","cfg","cst","txt","txt0","txt1","vdf","json","xml","toml","yaml","yml"].contains(&ext.as_str()) { return false; }
    if n.starts_with("s.1.0.cod") {return true;}
    ["config","setting","graphic","video","option","render","display","prefs"].iter().any(|x| n.contains(x))
}
fn walk(root: &Path, depth: u8, budget: &mut usize, out: &mut BTreeSet<PathBuf>, visited:&mut HashSet<PathBuf>) {
    if depth == 0 || *budget == 0 || out.len()>=500 { return; }
    let Ok(root)=fs::canonicalize(root) else{return;};
    if !visited.insert(root.clone()){return;}
    let Ok(rd) = fs::read_dir(&root) else { return };
    for e in rd.flatten() {
        if *budget == 0 || out.len()>=500 { break; }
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
            walk(&p, depth-1, budget, out,visited);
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
    let mut visited=HashSet::new();
    let mut ordered:Vec<_>=roots.into_iter().collect();
    ordered.sort_by_key(|p| (p==&g.dir, p.components().count()));
    for r in ordered {if budget==0{break;}let Ok(r)=fs::canonicalize(r) else {continue;};let mut local=budget.min(3500);let initial=local;walk(&r,5,&mut local,&mut out,&mut visited);budget-=initial-local;}
    out.into_iter().take(500).collect()
}
