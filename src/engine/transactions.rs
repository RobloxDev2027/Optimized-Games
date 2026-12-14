use crate::core::{self,Game,Undo};
use super::{Review,settings::{root,json_read,json_write}};
use serde::{Deserialize,Serialize};
use std::{fs,io::Write,path::PathBuf,time::{SystemTime,UNIX_EPOCH}};
#[derive(Clone,Serialize,Deserialize)]
pub struct History {pub game:Game,pub entries:Vec<Undo>,pub time:u64,#[serde(default)] pub pending:bool}
fn journal_path()->Result<PathBuf,String>{Ok(root()?.join("last-transaction.json"))}
pub fn last_history()->Option<History>{journal_path().ok().and_then(|p|json_read(&p).ok())}
fn seconds()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn game_closed(g:&Game)->Result<(),String>{
    let script=r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; ConvertTo-Json -InputObject @(Get-CimInstance Win32_Process | Select-Object Name,ExecutablePath) -Compress"#;
    let o=core::command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|e.to_string())?;
    if !o.status.success(){return Err("Unable to verify running processes; no config writes.".into());}
    let v:serde_json::Value=serde_json::from_slice(&o.stdout).map_err(|e|e.to_string())?;
    let rows=v.as_array().ok_or("Invalid process query result")?;
    let clean=|s:&str|s.trim_start_matches(r"\\?\").replace('/',"\\").to_ascii_lowercase();
    let dir=clean(&g.dir.to_string_lossy()).trim_end_matches('\\').to_owned()+"\\";
    let canonical=fs::canonicalize(&g.dir).ok().map(|p|clean(&p.to_string_lossy()).trim_end_matches('\\').to_owned()+"\\");
    let names:&[&str]=match g.id.as_str(){"1938090"|"2519060"|"3595270"=>&["cod.exe","cod23.exe","cod26.exe"],"311210"=>&["blackops3.exe"],"292730"=>&["iw7_ship.exe","iw7_ship_mp.exe","iw7_ship_sp.exe"],"730"=>&["cs2.exe"],_=>&[]};
    for row in rows {
        let name=row["Name"].as_str().unwrap_or("").to_ascii_lowercase();
        let path=clean(row["ExecutablePath"].as_str().unwrap_or(""));
        if path.starts_with(&dir)||canonical.as_ref().is_some_and(|p|path.starts_with(p))||names.contains(&name.as_str()){return Err(format!("Game-related process still running: {name}. Exit it normally."));}
    }
    Ok(())
}
pub fn apply_review(r:Review)->Result<History,String>{
    if r.plans.is_empty(){return Err("No changes to apply.".into());}
    game_closed(&r.game)?;
    let plans=r.rebuild()?;
    let jp=journal_path()?;
    let prior=if jp.exists(){Some(json_read::<History>(&jp).map_err(|e|format!("Recovery journal unreadable; preserve it and resolve before applying: {e}"))?)}else{None};
    if prior.as_ref().is_some_and(|h|h.pending){return Err("Unfinished transaction detected. Restore the last batch before applying new changes.".into());}
    // Back up and verify every file before modifying any configuration.
    let entries=plans.iter().map(core::prepare_undo).collect::<Result<Vec<_>,_>>()?;
    let mut h=History{game:r.game,entries,time:seconds(),pending:true};
    // Persist a recovery record BEFORE the first write. A partially applied batch is recoverable.
    let archive=root()?.join(format!("transaction-{}-{}.json",h.time,std::process::id()));
    let archive=core::unique(&archive,"record");
    core::write_new(&archive,&serde_json::to_vec_pretty(&h).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    json_write(&jp,&h)?;
    game_closed(&h.game)?;
    for (p,u) in plans.into_iter().zip(&h.entries) {
        if let Err(e)=core::apply_prepared(p,u){
            let errors=rollback(&h.entries);
            if errors=="complete"{if let Some(old)=prior{let _=json_write(&jp,&old);}else if jp.exists(){let _=fs::remove_file(&jp);}}
            return Err(format!("Apply failed: {e}. Verified rollback: {errors}. Backups and recovery record retained."));
        }
    }
    h.pending=false;
    json_write(&jp,&h).map_err(|e|format!("Configuration applied but completion journal failed: {e}. Restore the pending batch before new changes."))?;
    append_history(&format!("{} APPLY {} files {}",h.time,h.entries.len(),h.game.name));Ok(h)
}
fn rollback(entries:&[Undo])->String{
    let errors:Vec<_>=entries.iter().rev().filter_map(|u|core::restore(u).err().map(|e|format!("{}: {e}",u.path.display()))).collect();
    if errors.is_empty(){"complete".into()}else{errors.join("\n")}
}
pub fn restore_history(h:&History)->Result<(),String>{
    let current=last_history().ok_or("Recovery journal missing; no files changed.")?;
    if serde_json::to_vec(&current).map_err(|e|e.to_string())?!=serde_json::to_vec(h).map_err(|e|e.to_string())?{return Err("Recovery journal changed; reload history.".into());}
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
    if let Some(h)=last_history(){s.push_str(&format!("\nLast restorable batch: {}\nState: {}\n",h.game.name,if h.pending{"Pending recovery — restore before further optimization"}else{"Completed"}));for u in h.entries {s.push_str(&format!("{}\nBackup: {}\n",u.path.display(),u.backup.display()));}}s
}
