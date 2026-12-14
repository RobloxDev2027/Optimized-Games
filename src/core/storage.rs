use super::{Plan,Undo};
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf},process::Command,time::{SystemTime,UNIX_EPOCH}};
pub fn command(name: &str) -> Command {
    let mut c = Command::new(name);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    c
}
pub(super) fn text_file(p: &Path, limit: u64) -> io::Result<String> {
    let mut s = String::new();
    let f = fs::File::open(p)?;
    f.take(limit + 1).read_to_string(&mut s)?;
    if s.len() as u64 > limit { return Err(io::Error::new(io::ErrorKind::InvalidData, "File exceeds limit")); }
    Ok(s)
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
