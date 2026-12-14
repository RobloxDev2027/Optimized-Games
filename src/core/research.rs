use std::io::Read;
pub fn lookup(name:&str) -> Result<String,String> {
    let agent=ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(5)).timeout(std::time::Duration::from_secs(10)).user_agent("Optimized-Games/2.1 (config research)").build();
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
