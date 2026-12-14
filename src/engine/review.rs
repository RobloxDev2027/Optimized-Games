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
            plans.push(plan);
        }
        Ok(plans)
    }
}
pub fn review(game:Game,paths:Vec<PathBuf>,prefs:Preferences,overrides:Vec<(String,String)>)->Result<Review,String>{
    if paths.is_empty()||paths.len()>8{return Err("Select 1–8 files for review.".into());}
    let mut prefs=prefs;if prefs.profile==7{prefs.specs.fps=prefs.specs.fps.min(60);}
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
            Ok(plan)=>{
                let _=writeln!(report,"MATCH: {} | CHANGE: {} | UNAVAILABLE: {} | REQUESTED: {}\n{}",plan.audit.matched,plan.changes.len(),plan.audit.missing.len(),plan.audit.total,plan.manual_report());
                for row in plan.audit.rows.iter().filter(|r|!r.changed){let _=writeln!(report,"Already matching: {} = {}",row.key,row.current);}
                report.push('\n');
                changed+=plan.changes.len();
                if !plan.changes.is_empty(){plans.push(ReviewedFile{path:plan.path,before:core::digest(&plan.before),after:core::digest(&plan.after)});}
            }
            Err(e)=>{return Err(format!("Review stopped at {}: {e}. No files modified.",p.display()));}
        }
    }
    if changed==0{report.push_str("\nNo supported differences found. No write is necessary, or the selected format is read-only.");}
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
