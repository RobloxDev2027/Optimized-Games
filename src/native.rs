use crate::{core::{self,Game,Goals,Specs},engine::{self,Bench,History,Preferences,Review}};
use native_windows_gui as nwg;
use std::{cell::RefCell,collections::HashMap,path::PathBuf,rc::Rc,sync::mpsc::{self,Receiver,Sender},thread,time::{Duration,Instant}};

enum ResultEvent {
    Games(Vec<Game>,usize,u128), Files(Game,Vec<PathBuf>,u128),
    Hardware(Result<Specs,String>), Reviewed(Result<Review,String>),
    Applied(Result<History,String>), Restored(Result<(),String>),
    Text(String), Research(String,String), Benchmark(bool,Result<Bench,String>), Saved(Result<(),String>), Failed(String),
}
struct State {
    tx:Sender<ResultEvent>,rx:Receiver<ResultEvent>,busy:bool,
    games:Vec<Game>,shown:Vec<usize>,files:Vec<PathBuf>,game:Option<Game>,
    cache:HashMap<PathBuf,(Instant,Vec<PathBuf>)>,research:HashMap<String,String>,
    prefs:Preferences,review:Option<Review>,before:Option<Bench>,after:Option<Bench>,
    history:Option<History>,start_ms:u128,restore_armed:bool,
}
#[derive(Default)]
struct Ui {
    window:nwg::Window,layout:nwg::GridLayout,notice:nwg::Notice,
    title:nwg::Label,library_label:nwg::Label,search:nwg::TextInput,steam:nwg::TextInput,scan:nwg::Button,games:nwg::ListBox<String>,
    game_label:nwg::Label,extra:nwg::TextInput,discover:nwg::Button,files:nwg::ListBox<String>,file_hint:nwg::Label,
    hardware_label:nwg::Label,cpu:nwg::TextInput,gpu:nwg::TextInput,ram:nwg::TextInput,threads:nwg::TextInput,vram:nwg::TextInput,fps:nwg::TextInput,
    detect:nwg::Button,save:nwg::Button,profile_label:nwg::Label,profile:nwg::ComboBox<&'static str>,
    goals:nwg::ListBox<String>,goal_hint:nwg::Label,help:nwg::Button,overrides:nwg::TextInput,override_label:nwg::Label,
    review:nwg::Button,apply:nwg::Button,confirm:nwg::CheckBox,restore:nwg::Button,
    report_label:nwg::Label,report:nwg::TextBox,copy:nwg::Button,history:nwg::Button,research:nwg::Button,diagnostics:nwg::Button,
    bench_label:nwg::Label,bench_path:nwg::TextInput,bench_exe:nwg::TextInput,before:nwg::Button,after:nwg::Button,compare:nwg::Button,
    status:nwg::Label, capture_before:nwg::Button,capture_after:nwg::Button,updates:nwg::Button,
}
impl Ui {
    fn build(p:&Preferences)->Result<Self,nwg::NwgError>{
        let mut u=Self::default();
        nwg::Window::builder().flags(nwg::WindowFlags::WINDOW|nwg::WindowFlags::VISIBLE).size((1240,880)).position((40,40)).title("Optimized Games 2.1.1 | Native engine").build(&mut u.window)?;
        macro_rules! label {($id:ident,$text:expr)=>{nwg::Label::builder().parent(&u.window).text($text).build(&mut u.$id)?;};}
        macro_rules! button {($id:ident,$text:expr)=>{nwg::Button::builder().parent(&u.window).text($text).build(&mut u.$id)?;};}
        macro_rules! input {($id:ident,$text:expr)=>{nwg::TextInput::builder().parent(&u.window).text($text).build(&mut u.$id)?;};}
        label!(title,"OPTIMIZED GAMES  /  2.1.1  —  SELECT  ·  AUDIT  ·  OPTIMIZE  ·  VERIFY");
        label!(library_label,"01   STEAM LIBRARY");
        input!(search,"");input!(steam,&p.steam);button!(scan,"Scan Steam");
        nwg::ListBox::builder().parent(&u.window).build(&mut u.games)?;
        label!(game_label,"02   CONFIGURATION FILES");
        input!(extra,"");button!(discover,"Find / refresh");
        nwg::ListBox::builder().parent(&u.window).flags(nwg::ListBoxFlags::VISIBLE|nwg::ListBoxFlags::MULTI_SELECT|nwg::ListBoxFlags::TAB_STOP).build(&mut u.files)?;
        label!(file_hint,"Click files to select (up to 8). Extra path optional.");
        label!(hardware_label,"03   HARDWARE   CPU / GPU / RAM GiB / threads / VRAM GiB / target FPS");
        input!(cpu,&p.specs.cpu);input!(gpu,&p.specs.gpu);input!(ram,&p.specs.ram.to_string());input!(threads,&p.specs.threads.to_string());input!(vram,&p.specs.vram.to_string());input!(fps,&p.specs.fps.to_string());
        button!(detect,"Detect hardware");button!(save,"Save preferences");
        label!(profile_label,"04   PROFILE / GOALS   (click to toggle each)");
        nwg::ComboBox::builder().parent(&u.window).collection(engine::PROFILES.to_vec()).selected_index(Some(p.profile)).build(&mut u.profile)?;
        nwg::ListBox::builder().parent(&u.window).flags(nwg::ListBoxFlags::VISIBLE|nwg::ListBoxFlags::MULTI_SELECT|nwg::ListBoxFlags::TAB_STOP).collection(core::GOALS.iter().map(|(n,_)|n.to_string()).collect()).multi_selection(p.goals.0.iter().enumerate().filter_map(|(i,b)|b.then_some(i)).collect()).build(&mut u.goals)?;
        label!(goal_hint,"Workload reduction overrides conflicting quality settings.");
        button!(help,"Goal explanations");
        label!(override_label,"Optional overrides (selected keys): Key=Value; Key2=Value");
        input!(overrides,"");
        button!(review,"Check / review selected files");button!(apply,"Apply reviewed changes");
        nwg::CheckBox::builder().parent(&u.window).text("I closed the game, verified file ownership and accept Steam Cloud risk").build(&mut u.confirm)?;
        button!(restore,"Restore last batch");
        label!(report_label,"05   AUDIT / MANUAL GUIDE / RESULTS   —   read-only, selectable text");
        nwg::TextBox::builder().parent(&u.window).readonly(true).limit(262144).text("Select an installed game and a profile. Click Find / refresh if you need an exact path. Check selected files to see current values, recommended values, reasons and exact replacement lines. No config is edited until you confirm and apply.").build(&mut u.report)?;
        button!(copy,"Copy report");button!(history,"History / backups");button!(research,"Config research");button!(diagnostics,"System snapshot");
        label!(bench_label,"06   BENCHMARK   CSV (Import) or trusted PresentMon.exe (Capture) + game executable name");
        input!(bench_path,"");input!(bench_exe,"");button!(before,"Import BEFORE");button!(after,"Import AFTER");button!(compare,"Compare / advice");button!(capture_before,"Capture BEFORE (30s)");button!(capture_after,"Capture AFTER (30s)");button!(updates,"Check release");
        label!(status,"Starting native interface...");
        nwg::Notice::builder().parent(&u.window).build(&mut u.notice)?;
        let mut l=nwg::GridLayout::builder().parent(&u.window).spacing(5).min_size([980,680]);
        macro_rules! item {($id:ident,$x:expr,$y:expr,$w:expr,$h:expr)=>{l=l.child_item(nwg::GridLayoutItem::new(&u.$id,$x,$y,$w,$h));};}
        item!(title,0,0,12,1);
        item!(library_label,0,1,3,1);item!(hardware_label,3,1,9,1);
        item!(search,0,2,3,1);item!(cpu,3,2,4,1);item!(gpu,7,2,5,1);
        item!(steam,0,3,2,1);item!(scan,2,3,1,1);item!(ram,3,3,1,1);item!(threads,4,3,1,1);item!(vram,5,3,1,1);item!(fps,6,3,1,1);item!(detect,7,3,2,1);item!(save,9,3,3,1);
        item!(games,0,4,3,7);item!(profile_label,3,4,5,1);item!(profile,8,4,4,1);
        item!(goals,3,5,3,6);item!(report_label,6,5,6,1);item!(report,6,6,6,12);
        item!(game_label,0,11,3,1);item!(goal_hint,3,11,3,1);
        item!(extra,0,12,2,1);item!(discover,2,12,1,1);item!(help,3,12,3,1);
        item!(files,0,13,3,5);item!(override_label,3,13,3,1);item!(overrides,3,14,3,1);
        item!(review,3,15,3,1);item!(apply,3,16,3,1);item!(restore,3,17,3,1);
        item!(file_hint,0,18,3,1);item!(confirm,3,18,9,1);
        item!(copy,0,19,3,1);item!(history,3,19,3,1);item!(research,6,19,3,1);item!(diagnostics,9,19,3,1);
        item!(bench_label,0,20,12,1);item!(bench_path,0,21,7,1);item!(bench_exe,7,21,5,1);
        item!(before,0,22,4,1);item!(after,4,22,4,1);item!(compare,8,22,4,1);item!(capture_before,0,23,4,1);item!(capture_after,4,23,4,1);item!(updates,8,23,4,1);item!(status,0,24,12,1);
        l.build(&u.layout)?;
        Ok(u)
    }
    fn set_busy(&self,busy:bool){
        let enabled=!busy;
        for b in [&self.scan,&self.discover,&self.detect,&self.save,&self.help,&self.review,&self.apply,&self.restore,&self.copy,&self.history,&self.research,&self.diagnostics,&self.before,&self.after,&self.compare,&self.capture_before,&self.capture_after,&self.updates]{b.set_enabled(enabled);}
        for x in [&self.search,&self.steam,&self.extra,&self.cpu,&self.gpu,&self.ram,&self.threads,&self.vram,&self.fps,&self.overrides,&self.bench_path,&self.bench_exe]{x.set_enabled(enabled);}
        self.games.set_enabled(enabled);self.files.set_enabled(enabled);self.goals.set_enabled(enabled);self.profile.set_enabled(enabled);self.confirm.set_enabled(enabled);
    }
    fn status(&self,s:&str){self.status.set_text(s);}
    fn text(&self,s:&str){self.report.set_text(&s.replace("\r\n","\n").replace('\n',"\r\n"));}
    fn clear_confirm(&self){self.confirm.set_check_state(nwg::CheckBoxState::Unchecked);}
    fn confirmed(&self)->bool{self.confirm.check_state()==nwg::CheckBoxState::Checked}
    fn capture(&self,p:&Preferences)->Result<Preferences,String>{
        let parse=|input:&nwg::TextInput,name:&str,max:u32|->Result<u32,String>{
            let n=input.text().trim().parse::<u32>().map_err(|_|format!("{name} must be an integer."))?;
            if n>max{return Err(format!("{name} exceeds supported range."));}Ok(n)
        };
        let fps=parse(&self.fps,"FPS",240)?;if fps<30{return Err("FPS target must be 30–240.".into());}
        let specs=Specs{cpu:self.cpu.text(),gpu:self.gpu.text(),ram:parse(&self.ram,"RAM",2048)?,threads:parse(&self.threads,"Threads",512)?,vram:parse(&self.vram,"VRAM",256)?,fps};
        let mut goals=[false;11];for i in self.goals.multi_selection(){if i<11{goals[i]=true;}}
        let idx=self.profile.selection().unwrap_or(p.profile).min(engine::PROFILES.len()-1);
        Ok(Preferences{specs,profile:idx,mode:engine::profile(idx).0,goals:Goals(goals),steam:self.steam.text()})
    }
    fn hardware(&self,s:&Specs){self.cpu.set_text(&s.cpu);self.gpu.set_text(&s.gpu);self.ram.set_text(&s.ram.to_string());self.threads.set_text(&s.threads.to_string());self.vram.set_text(&s.vram.to_string());}
    fn invalidate(&self,s:&mut State){s.review=None;s.restore_armed=false;self.clear_confirm();self.apply.set_enabled(false);}
    fn action_state(&self,s:&State){self.apply.set_enabled(!s.busy&&s.review.as_ref().is_some_and(|r|r.changed>0));self.restore.set_enabled(!s.busy&&s.history.is_some());}
    fn task<F:FnOnce()->ResultEvent+Send+'static>(&self,s:&mut State,label:&str,f:F){
        s.busy=true;self.set_busy(true);self.status(label);
        let tx=s.tx.clone();let notice=self.notice.sender();
        thread::spawn(move||{
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_|ResultEvent::Failed("Worker panicked; no further automatic action.".into()));
            let _=tx.send(result);notice.notice();
        });
    }
    fn filter(&self,s:&mut State){
        let q=self.search.text().to_lowercase();
        s.shown=s.games.iter().enumerate().filter_map(|(i,g)|g.name.to_lowercase().contains(&q).then_some(i)).collect();
        self.games.set_collection(s.shown.iter().map(|i|s.games[*i].name.clone()).collect());
        if let Some(g)=&s.game{let index=s.shown.iter().position(|i|s.games[*i].dir==g.dir);self.games.set_selection(index);if index.is_none(){self.invalidate(s);s.game=None;s.before=None;s.after=None;s.files.clear();self.files.clear();self.game_label.set_text("02   CONFIGURATION FILES");self.text("Select a visible game.");}}
    }
    fn scan(&self,s:&mut State){
        self.invalidate(s);s.game=None;s.files.clear();s.cache.clear();s.before=None;s.after=None;self.game_label.set_text("02   CONFIGURATION FILES");self.text("Scanning installed games...");self.files.clear();self.games.clear();s.shown.clear();s.games.clear();
        let path=self.steam.text();self.task(s,"Reading Steam manifests...",move||{let t=Instant::now();let (g,n)=core::scan(&path);ResultEvent::Games(g,n,t.elapsed().as_millis())});
    }
    fn show_files(&self,s:&mut State,g:Game,files:Vec<PathBuf>){
        s.files=files;s.game=Some(g.clone());self.game_label.set_text(&format!("02   {}",g.name));
        self.files.set_collection(s.files.iter().map(|p|format!("[{}] {}",if core::supported(&g,p){"EDIT"}else{"VIEW"},p.file_name().unwrap_or_default().to_string_lossy())).collect());
        // Require explicit per-file selection if multiple candidates are present.
        if s.files.len()==1{self.files.multi_add_selection(0);}
        self.text(&format!("{}\nSteam AppID {}\nInstall: {}\n\nSelect one or more file rows. EDIT means a known adapter; VIEW is read-only. Exact paths:\n{}",g.name,g.id,g.dir.display(),s.files.iter().enumerate().map(|(i,p)|format!("{}: {}",i+1,p.display())).collect::<Vec<_>>().join("\n")));
    }
    fn discover(&self,s:&mut State,g:Game,refresh:bool){
        self.invalidate(s);if s.game.as_ref().is_none_or(|old|old.id!=g.id||old.dir!=g.dir){s.before=None;s.after=None;}s.game=Some(g.clone());s.files.clear();self.files.clear();
        let extra=self.extra.text();
        if !refresh&&extra.trim().is_empty(){
            if let Some((t,files))=s.cache.get(&g.dir){if t.elapsed()<Duration::from_secs(180){let f=files.clone();self.show_files(s,g,f);self.status("Cached config paths; contents are re-read for every review.");return;}}
        }
        self.task(s,"Searching bounded game configuration roots...",move||{let t=Instant::now();let f=core::discover(&g,&extra);ResultEvent::Files(g,f,t.elapsed().as_millis())});
    }
    fn research_game(&self,s:&mut State,g:Game){
        self.invalidate(s);
        if let Some(t)=s.research.get(&g.id){self.text(t);self.status("Research cached for this session; verify sources.");}
        else{self.task(s,"Searching PCGamingWiki (game title only)...",move||{let t=engine::research(&g);ResultEvent::Research(g.id,t)});}
    }
    fn finish(&self,s:&mut State){
        while let Ok(e)=s.rx.try_recv(){
            s.busy=false;self.set_busy(false);
            match e {
                ResultEvent::Games(g,n,ms)=>{s.games=g;self.filter(s);self.status(&format!("{} installed entries | {} libraries | scan {} ms | UI construction {} ms",s.games.len(),n,ms,s.start_ms));}
                ResultEvent::Files(g,f,ms)=>{
                    if self.extra.text().trim().is_empty(){if s.cache.len()>=12{s.cache.clear();}s.cache.insert(g.dir.clone(),(Instant::now(),f.clone()));}
                    self.status(&format!("{} candidates in {} ms. Select up to eight files.",f.len(),ms));self.show_files(s,g,f);
                    if s.files.is_empty(){let game=s.game.clone();if let Some(g)=game{self.research_game(s,g);}}
                }
                ResultEvent::Hardware(Ok(mut h))=>{h.fps=self.fps.text().parse().unwrap_or(144);self.hardware(&h);s.prefs.specs=h;self.invalidate(s);self.status("Hardware detected; verify GPU and VRAM. Save preferences to retain.");}
                ResultEvent::Hardware(Err(e))|ResultEvent::Reviewed(Err(e))|ResultEvent::Applied(Err(e))|ResultEvent::Restored(Err(e))|ResultEvent::Saved(Err(e))|ResultEvent::Failed(e)=>{self.text(&e);self.status("Operation stopped. See results.");s.history=engine::last_history();}
                ResultEvent::Reviewed(Ok(r))=>{self.text(&r.report);self.status(&format!("{} proposed changes across {} writable files. Review first.",r.changed,r.plans.len()));s.review=Some(r);self.clear_confirm();}
                ResultEvent::Applied(Ok(h))=>{self.status(&format!("Applied and verified {} files. Backups retained.",h.entries.len()));self.text(&engine::history_report());s.history=Some(h);s.restore_armed=true;self.clear_confirm();}
                ResultEvent::Restored(Ok(()))=>{s.history=None;self.clear_confirm();self.status("Verified original configuration restored.");self.text(&engine::history_report());}
                ResultEvent::Text(t)=>{self.text(&t);self.status("Report ready. No settings changed.");}
                ResultEvent::Research(id,t)=>{self.text(&t);if s.research.len()>=12{s.research.clear();}s.research.insert(id,t);self.status("Research results ready; verify paths before use.");}
                ResultEvent::Benchmark(is_after,Ok(b))=>{self.text(&engine::bench_report(&b));if is_after{s.after=Some(b);}else{s.before=Some(b);}self.status("Benchmark imported. Compare after both captures are loaded.");}
                ResultEvent::Benchmark(_,Err(e))=>{self.text(&e);self.status("Benchmark import failed.");}
                ResultEvent::Saved(Ok(()))=>self.status("Preferences saved locally."),
            }
            self.action_state(s);
        }
    }
}
pub fn run()->Result<(),String>{
    let start=Instant::now();let _instance=engine::instance_lock()?;nwg::init().map_err(|e|e.to_string())?;nwg::Font::set_global_family("Segoe UI").map_err(|e|e.to_string())?;
    let prefs=engine::load_prefs();
    let ui=Rc::new(Ui::build(&prefs).map_err(|e|e.to_string())?);
    let (tx,rx)=mpsc::channel();let state=Rc::new(RefCell::new(State{tx,rx,busy:false,games:vec![],shown:vec![],files:vec![],game:None,cache:HashMap::new(),research:HashMap::new(),prefs,review:None,before:None,after:None,history:engine::last_history(),start_ms:start.elapsed().as_millis(),restore_armed:false}));
    let u=ui.clone();let st=state.clone();
    let handler=nwg::full_bind_event_handler(&ui.window.handle,move|evt,data,handle|{
        use nwg::Event as E;
        let Ok(mut s)=st.try_borrow_mut() else{return;};
        if evt==E::OnWindowClose&&handle==u.window.handle{
            if s.busy{if let nwg::EventData::OnWindowClose(d)=data{d.close(false);}u.status("Operation in progress; close after it finishes.");}else{nwg::stop_thread_dispatch();}return;
        }
        if evt==E::OnNotice&&handle==u.notice.handle{u.finish(&mut s);return;}
        if s.busy{return;}
        if evt==E::OnTextInput {
            if handle==u.search.handle{u.filter(&mut s);}
            else if [&u.cpu,&u.gpu,&u.ram,&u.threads,&u.vram,&u.fps,&u.overrides,&u.extra,&u.steam].iter().any(|x|handle==x.handle){u.invalidate(&mut s);}
        }else if evt==E::OnComboxBoxSelection&&handle==u.profile.handle{
            let i=u.profile.selection().unwrap_or(0);let (_,g)=engine::profile(i);u.goals.unselect_all();for (i,b) in g.0.iter().enumerate(){if *b{u.goals.multi_add_selection(i);}}u.invalidate(&mut s);
        }else if evt==E::OnListBoxSelect{
            if handle==u.games.handle{
                let game=u.games.selection().and_then(|i|s.shown.get(i)).and_then(|i|s.games.get(*i)).cloned();
                if let Some(g)=game{u.extra.set_text("");u.discover(&mut s,g,false);}else{u.invalidate(&mut s);s.game=None;s.files.clear();u.files.clear();}
            }else if handle==u.files.handle||handle==u.goals.handle{u.invalidate(&mut s);}
        }else if evt==E::OnButtonClick{
            if handle==u.scan.handle{u.scan(&mut s);}
            else if handle==u.discover.handle{if let Some(g)=s.game.clone(){u.discover(&mut s,g,true);}else{u.status("Select a Steam game first.");}}
            else if handle==u.detect.handle{u.invalidate(&mut s);u.task(&mut s,"Detecting hardware...",||ResultEvent::Hardware(core::detect()));}
            else if handle==u.save.handle{
                match u.capture(&s.prefs){Ok(p)=>{s.prefs=p.clone();u.task(&mut s,"Saving preferences...",move||ResultEvent::Saved(engine::save_prefs(&p)));},Err(e)=>u.status(&e)}
            }
            else if handle==u.help.handle{
                u.invalidate(&mut s);u.text(&core::GOALS.iter().map(|(n,d)|format!("{n}\n{d}")).collect::<Vec<_>>().join("\n\n"));
                u.status("Goal descriptions. A profile may not be supported by every adapter.");
            }
            else if handle==u.review.handle{
                u.invalidate(&mut s);
                let Some(g)=s.game.clone() else{u.status("Select a game.");return;};
                let paths=u.files.multi_selection().into_iter().filter_map(|i|s.files.get(i).cloned()).collect();
                match (u.capture(&s.prefs),engine::overrides(&u.overrides.text())){
                    (Ok(p),Ok(o))=>{s.prefs=p.clone();u.task(&mut s,"Checking selected files without writing...",move||ResultEvent::Reviewed(engine::review(g,paths,p,o)));},
                    (Err(e),_)|(_,Err(e))=>u.status(&e)
                }
            }
            else if handle==u.apply.handle{
                if !u.confirmed(){u.status("Confirm the game is closed and the reviewed files belong to it.");return;}
                if let Some(r)=s.review.take(){u.clear_confirm();u.task(&mut s,"Rechecking reviewed hashes, game processes and backups...",move||ResultEvent::Applied(engine::apply_review(r)));}
            }
            else if handle==u.restore.handle{
                // Require the exact backup target to be displayed and separately confirmed.
                if let Some(h)=s.history.clone(){
                    let shown=engine::history_report();
                    if !s.restore_armed{u.invalidate(&mut s);u.text(&shown);s.restore_armed=true;u.status("Review the backup target, confirm its game is closed, then click Restore again.");return;}
                    if !u.confirmed(){u.status("Confirm the backup's game is closed.");return;}
                    u.invalidate(&mut s);u.task(&mut s,"Verifying and restoring the last batch...",move||ResultEvent::Restored(engine::restore_history(&h)));
                }
            }
            else if handle==u.copy.handle{let _=nwg::Clipboard::set_data_text(&u.window,&u.report.text());u.status("Clipboard copy requested; Ctrl+C also works on selected report text.");}
            else if handle==u.history.handle{u.invalidate(&mut s);u.text(&engine::history_report());s.restore_armed=true;u.status("Local history and last restorable batch.");}
            else if handle==u.research.handle{
                if let Some(g)=s.game.clone(){u.research_game(&mut s,g);}else{u.status("Select a game first.");}
            }
            else if handle==u.diagnostics.handle{u.invalidate(&mut s);u.task(&mut s,"Reading Windows hardware counters...",||ResultEvent::Text(engine::diagnostics().unwrap_or_else(|e|e)));}
            else if handle==u.updates.handle{u.invalidate(&mut s);u.task(&mut s,"Checking official GitHub release...",||ResultEvent::Text(engine::update_report()));}
            else if handle==u.capture_before.handle||handle==u.capture_after.handle{
                u.invalidate(&mut s);let after=handle==u.capture_after.handle;let p=PathBuf::from(u.bench_path.text().trim().trim_matches('"'));let exe=u.bench_exe.text();
                if after{s.after=None;}else{s.before=None;}
                u.task(&mut s,"Capture starts in 5 seconds; switch to the running game. Capturing for 30 seconds...",move||ResultEvent::Benchmark(after,engine::capture(&p,&exe)));
            }
            else if handle==u.before.handle||handle==u.after.handle{
                u.invalidate(&mut s);let after=handle==u.after.handle;let p=PathBuf::from(u.bench_path.text().trim().trim_matches('"'));let exe=u.bench_exe.text();
                if after{s.after=None;}else{s.before=None;}
                u.task(&mut s,"Importing bounded PresentMon CSV...",move||ResultEvent::Benchmark(after,engine::benchmark(&p,&exe)));
            }
            else if handle==u.compare.handle{
                u.invalidate(&mut s);if let (Some(a),Some(b))=(&s.before,&s.after){u.text(&engine::compare(a,b));u.status("Measured comparison; validate with repeatable captures.");}
                else{u.status("Import BEFORE and AFTER CSV captures first.");}
            }
        }
        u.action_state(&s);
    });
    {let mut s=state.borrow_mut();ui.scan(&mut s);}
    nwg::dispatch_thread_events();nwg::unbind_event_handler(&handler);Ok(())
}
