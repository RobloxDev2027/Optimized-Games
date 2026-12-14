use crate::core::{self,Goals,Mode,Specs};
use serde::{Deserialize,Serialize};
use std::{collections::HashSet,env,fs,path::{Path,PathBuf}};
pub const PROFILES:[&str;10]=["Automatic","Competitive","Maximum FPS","Balanced","Ultra quality","Streaming","Low resource","Power efficiency","Manual","Adaptive (measured)"];
pub fn profile(i:usize)->(Mode,Goals) {
    let a=match i {
        1=>(Mode::Performance,[true,true,true,true,true,false,true,false,true,true,true]),
        2=>(Mode::Performance,[true,true,true,true,true,true,true,false,true,true,true]),
        4=>(Mode::Quality,[true,true,false,false,false,false,true,false,true,false,false]),
        5=>(Mode::Performance,[true,true,true,true,true,true,true,false,true,false,true]),
        6=>(Mode::Performance,[true,true,false,true,true,true,false,false,true,false,false]),
        7=>(Mode::Performance,[true,true,false,false,true,true,false,false,true,false,false]),
        8=>(Mode::Balanced,[false;11]),
        3=>(Mode::Balanced,[true,true,false,false,false,false,true,false,false,false,false]),
        9=>(Mode::Balanced,[true,false,true,false,false,false,false,false,true,false,false]),
        _=>(Mode::Balanced,[true,true,false,false,false,false,false,false,true,false,false])
    };(a.0,Goals(a.1))
}
#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Preferences {pub specs:Specs,pub profile:usize,pub mode:Mode,pub goals:Goals,pub steam:String}
impl Default for Preferences {
    fn default()->Self {let (mode,goals)=profile(0);Self{specs:Specs{fps:144,..Default::default()},profile:0,mode,goals,steam:String::new()}}
}
pub(super) fn root()->Result<PathBuf,String> {
    let p=env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?;
    let d=PathBuf::from(p).join("OptimizedGames");fs::create_dir_all(&d).map_err(|e|e.to_string())?;Ok(d)
}
pub(super) fn json_read<T:serde::de::DeserializeOwned>(p:&Path)->Result<T,String>{
    let b=core::read_bounded(p)?;serde_json::from_slice(&b).map_err(|e|e.to_string())
}
pub(super) fn json_write<T:Serialize>(p:&Path,v:&T)->Result<(),String>{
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

pub fn instance_lock()->Result<fs::File,String>{
    let file=fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root()?.join("instance.lock")).map_err(|e|e.to_string())?;
    file.try_lock().map_err(|e|format!("Another Optimized Games instance may be active: {e}"))?;
    Ok(file)
}
