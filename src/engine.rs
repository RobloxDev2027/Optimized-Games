mod settings;
mod review;
mod transactions;
mod diagnostics;
mod benchmark;
mod research;
pub use settings::{PROFILES,Preferences,profile,load_prefs,save_prefs,overrides,instance_lock};
pub use review::{Review,review};
pub use transactions::{History,last_history,apply_review,restore_history,history_report};
pub use diagnostics::diagnostics;
pub use benchmark::{Bench,benchmark,bench_report,compare,capture};
pub use research::{research,update_report};
#[cfg(test)]
use review::inspect;
#[cfg(test)]
use std::fs;
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn profiles_valid(){for i in 0..10{let (_,g)=profile(i);assert_eq!(g.0.len(),11);}assert!(!profile(8).1.0.iter().any(|x|*x));}
    #[test]fn override_parser(){assert_eq!(overrides("MaxFPS=144; VSync=disabled").unwrap().len(),2);assert!(overrides("a=1; A=2").is_err());assert!(overrides("noequal").is_err());}
    #[test]fn benchmark_fixture(){
        let p=std::env::temp_dir().join(format!("og-v2-bench-{}",std::process::id()));let mut s=String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents,MsCPUBusy,MsGPUBusy\n");
        for _ in 0..1000{s.push_str("cod.exe,1,abc,10,3,6\n");}fs::write(&p,s).unwrap();let b=benchmark(&p,"cod.exe").unwrap();assert_eq!(b.avg,100.0);assert_eq!(b.low1,100.0);assert_eq!(b.low01,Some(100.0));assert!(compare(&b,&b).contains("+0.00%"));fs::remove_file(p).unwrap();
    }
    #[test]fn rejects_mixed_benchmark_streams(){
        let p=std::env::temp_dir().join(format!("og-v2-mixed-{}",std::process::id()));let mut s=String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents\n");
        for i in 0..100{s.push_str(&format!("cod.exe,1,{},10\n",i%2));}fs::write(&p,s).unwrap();assert!(benchmark(&p,"cod.exe").is_err());fs::remove_file(p).unwrap();
    }
    #[test]fn format_validation(){let p=std::env::temp_dir().join(format!("og-v2-{}.json",std::process::id()));fs::write(&p,b"{bad").unwrap();assert!(inspect(&p).is_err());fs::write(&p,b"{\"graphics\":1}").unwrap();assert!(inspect(&p).is_ok());fs::remove_file(p).unwrap();}
}
