use crate::core::{self,Game};
use std::io::Read;
pub fn research(g:&Game)->String{
    let q=format!("{} PC graphics configuration file location",g.name);
    let enc:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().join("");
    format!("CONFIG RESEARCH (unverified evidence; no remote rules executed)\n{}\nSteam community: https://steamcommunity.com/app/{}/guides/\nWeb search: https://www.google.com/search?q={}\n",core::lookup(&g.name).unwrap_or_else(|e|format!("PCGamingWiki unavailable: {e}")),g.id,enc)
}

pub fn update_report()->String{
    let url="https://api.github.com/repos/RobloxDev2027/Optimized-Games/releases/latest";
    let agent=ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(8)).user_agent("Optimized-Games/2.1").build();
    let result=(||->Result<String,String>{
        let r=agent.get(url).call().map_err(|e|e.to_string())?;
        let j:serde_json::Value=serde_json::from_reader(r.into_reader().take(256*1024)).map_err(|e|e.to_string())?;
        let tag=j["tag_name"].as_str().ok_or("No release tag")?;
        Ok(format!("Installed version: {}\nPublished GitHub release tag: {}\nCompare versions on the official release page. No executable automatically downloaded.",env!("CARGO_PKG_VERSION"),tag))
    })();
    format!("UPDATE CHECK\n{}\nhttps://github.com/RobloxDev2027/Optimized-Games/releases\nCI builds: https://github.com/RobloxDev2027/Optimized-Games/actions\n",result.unwrap_or_else(|e|format!("Release query unavailable: {e}. CI artifacts are separate from published releases.")))
}
