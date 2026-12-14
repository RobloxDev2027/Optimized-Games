use crate::core::{self,Game,Plan};
use super::Preferences;
use std::{collections::BTreeSet,fs,path::{Path,PathBuf}};
pub struct ReviewedFile {path:PathBuf,before:[u8;32],after:[u8;32]}
pub struct Review {pub game:Game,pub plans:Vec<ReviewedFile>,pub report:String,pub changed:usize,prefs:Preferences,overrides:Vec<(String,String)>}
impl Review {
    pub(super) fn rebuild(&self)->Result<Vec<Plan>,String>{
        let mut plans=Vec::with_capacity(self.plans.len());
        for p in &self.plans{
            let plan=core::preview_custom(&self.game,&p.path,&self.prefs.specs,self.prefs.mode,self.prefs.goals,&self.overrides)?;
            if core::digest(&plan.before)!=p.before||core::digest(&plan.after)!=p.after{return Err(format!("{} changed since review; no writes made. Review again.",p.path.display()));}
            let mut plan=plan;plan.audit.rows=Vec::new();plans.push(plan);
        }
        Ok(plans)
    }
}
pub fn review(game:Game,paths:Vec<PathBuf>,prefs:Preferences,overrides:Vec<(String,String)>)->Result<Review,String>{
    if paths.is_empty()||paths.len()>8{return Err("Select 1–8 files for review.".into());}
    let mut prefs=prefs;if prefs.profile==7{prefs.specs.fps=prefs.specs.fps.min(60);for (k,v) in &overrides{if ["maxfps","maxfpsingame","frameratelimit"].contains(&k.to_ascii_lowercase().as_str())&&v.parse::<f64>().ok().is_some_and(|n|n>60.0){return Err("Power efficiency profile caps gameplay at 60 FPS; choose another profile for higher overrides.".into());}}}
    let mut seen=BTreeSet::new();let mut plans=Vec::new();let mut report=String::new();let mut changed=0;let mut matched=0;let mut unavailable=0;let mut read_only=0;
    use std::fmt::Write as _;
    let _=writeln!(report,"CONFIGURATION AUDIT — {}\nOnly selected files. Exit the game before editing. Steam Cloud may overwrite local changes. No unknown keys are added.\n",game.name);
    for p in paths {
        let p=fs::canonicalize(&p).map_err(|e|e.to_string())?;
        if !seen.insert(p.clone()){continue;}
        if report.encode_utf16().count()>240_000{return Err("Report exceeds safe display limit; review fewer files.".into());}
        if !core::supported(&game,&p){
            read_only+=1;
            let _=writeln!(report,"READ-ONLY: {}\n{}\n",p.display(),inspect(&p).unwrap_or_else(|e|e));continue;
        }
        match core::preview_custom(&game,&p,&prefs.specs,prefs.mode,prefs.goals,&overrides) {
            Ok(plan)=>{
                let _=writeln!(report,"MATCH: {} | CHANGE: {} | UNAVAILABLE: {} | REQUESTED: {}\n{}",plan.audit.matched,plan.changes.len(),plan.audit.missing.len(),plan.audit.total,plan.manual_report());
                for row in plan.audit.rows.iter().filter(|r|!r.changed){let _=writeln!(report,"Already matching: {} = {}",row.key,row.current);}
                report.push('\n');
                changed+=plan.changes.len();matched+=plan.audit.matched;unavailable+=plan.audit.missing.len();
                if game.id=="292730"{let _=writeln!(report,"IW7 partial adapter: only tessellation, high-quality depth of field, and opt-in AA reduction are covered. FPS, refresh, resolution, VSync, GPU IDs, input, colors and unknown Dvars are not optimized.");}
                if !plan.changes.is_empty(){plans.push(ReviewedFile{path:plan.path,before:core::digest(&plan.before),after:core::digest(&plan.after)});}
            }
            Err(e)=>{return Err(format!("Review stopped at {}: {e}. No files modified.",p.display()));}
        }
    }
    let status=if changed>0{"NEEDS OPTIMIZATION — reviewed supported changes available."}
    else if matched==0{"NOT OPTIMIZED — no supported settings verified."}
    else if unavailable>0||read_only>0{"PARTIAL MATCH — found supported values match; other settings/files unavailable."}
    else{"PROFILE MATCH — all requested supported keys match. Not proof of actual FPS improvement."};
    let _=writeln!(report,"\n{status}\nMatching: {matched} | Proposed changes: {changed} | Missing keys: {unavailable} | Read-only files: {read_only}");
    if report.encode_utf16().count()>240_000{return Err("Report exceeds safe display limit; review fewer files.".into());}
    Ok(Review{game,plans,report,changed,prefs,overrides})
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

#[cfg(test)]
mod regression{
    use super::*;
    use crate::core::{Goals,Mode,Specs};
    #[test]fn stale_review_rejected(){
        let dir=std::env::temp_dir().join(format!("og-review-{}",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let p=dir.join("GameUserSettings.ini");
        fs::write(&p,"[/Script/Engine.GameUserSettings]\nFrameRateLimit=60.0\n").unwrap();
        let game=Game{id:"1".into(),name:"Fixture".into(),dir:dir.clone(),library:dir.clone()};
        let prefs=Preferences{specs:Specs{cpu:"CPU".into(),gpu:"GPU".into(),ram:16,threads:8,vram:8,fps:144},profile:0,mode:Mode::Balanced,goals:Goals([true,false,false,false,false,false,false,false,false,false,false]),steam:String::new()};
        let rev=review(game,vec![p.clone()],prefs,vec![]).unwrap();
        assert_eq!(rev.changed,1);assert_eq!(rev.rebuild().unwrap().len(),1);
        fs::write(&p,"[/Script/Engine.GameUserSettings]\nFrameRateLimit=90.0\n").unwrap();
        assert!(rev.rebuild().is_err());assert!(fs::read_to_string(&p).unwrap().contains("90.0"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn power_cap_override_rejected(){
        let p=Preferences{profile:7,..Default::default()};
        let g=Game{id:"1".into(),name:"Fixture".into(),dir:PathBuf::new(),library:PathBuf::new()};
        assert!(review(g,vec![PathBuf::from("unused")],p,vec![("MaxFPS".into(),"144".into())]).err().unwrap().contains("60 FPS"));
    }
}
