#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod core;
use core::{Game, Goals, Mode, Plan, Specs, Undo};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc::{self, Receiver, Sender}, thread, time::Instant};

enum Event { Games(Vec<Game>,usize,u128), Hardware(Result<Specs,String>), Files(Vec<PathBuf>,u128), Web(Result<String,String>), Preview(Result<Plan,String>), Applied(Result<Undo,String>), Restored(Result<(),String>) }
struct App {
    tx:Sender<Event>, rx:Receiver<Event>, busy:bool, games:Vec<Game>, selected:Option<usize>, filter:String,
    extra_steam:String, extra_config:String, specs:Specs, mode:Mode, goals:Goals, files:Vec<PathBuf>, file:Option<usize>,
    plan:Option<Plan>, undo:Option<Undo>, closed:bool, web:String, status:String, settings:bool, names:Vec<String>, visible:Vec<usize>, startup:Option<Instant>, first_frame_ms:Option<u128>, page:Page, manual_all:bool, memory:Option<(usize,usize)>, restore_closed:bool, defer_scan:bool,
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Page { Setup, Review, Research }
impl App {
    fn new(cc:&eframe::CreationContext<'_>,start:Instant)->Self {
        let mut style=(*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing=egui::vec2(10.0,9.0);
        style.spacing.button_padding=egui::vec2(12.0,7.0);
        style.visuals=egui::Visuals::dark();
        style.visuals.selection.bg_fill=egui::Color32::from_rgb(32,95,117);
        style.visuals.panel_fill=egui::Color32::from_rgb(21,25,32);
        style.visuals.window_fill=egui::Color32::from_rgb(27,32,40);
        cc.egui_ctx.set_style(style);
        let (tx,rx)=mpsc::channel();
        let a=Self{tx,rx,busy:false,games:vec![],selected:None,filter:String::new(),extra_steam:String::new(),extra_config:String::new(),specs:Specs{fps:144,..Default::default()},mode:Mode::Balanced,goals:Goals::default(),files:vec![],file:None,plan:None,undo:None,closed:false,web:String::new(),status:String::new(),settings:false,names:vec![],visible:vec![],startup:Some(start),first_frame_ms:None,page:Page::Setup,manual_all:false,memory:None,restore_closed:false,defer_scan:true};
        cc.egui_ctx.request_repaint(); a
    }
    fn refilter(&mut self){let f=self.filter.to_lowercase();self.visible=self.names.iter().enumerate().filter_map(|(i,n)|n.contains(&f).then_some(i)).collect();}
    fn task<F:FnOnce()->Event+Send+'static>(&mut self,ctx:&egui::Context,label:&str,f:F) {
        self.busy=true; self.status=label.into();
        let tx=self.tx.clone(); let ctx=ctx.clone();
        thread::spawn(move|| { let _=tx.send(f()); ctx.request_repaint(); });
    }
    fn scan(&mut self,ctx:&egui::Context) {
        self.selected=None; self.files=Vec::new(); self.file=None; self.plan=None; self.web=String::new(); self.closed=false;self.page=Page::Setup;
        let p=self.extra_steam.clone();
        self.task(ctx,"Reading Steam manifests...",move||{let t=Instant::now();let(g,n)=core::scan(&p); Event::Games(g,n,t.elapsed().as_millis())});
    }
    fn game(&self)->Option<Game> { self.selected.and_then(|i|self.games.get(i)).cloned() }
    fn discover(&mut self,ctx:&egui::Context) {
        if let Some(g)=self.game() {
            self.files=Vec::new(); self.file=None; self.plan=None; self.closed=false; self.web=String::new();self.page=Page::Setup;
            let p=self.extra_config.clone();
            self.task(ctx,"Looking for configuration files...",move||{let t=Instant::now(); let f=core::discover(&g,&p); Event::Files(f,t.elapsed().as_millis())});
        }
    }
    fn web(&mut self,ctx:&egui::Context) {
        if let Some(g)=self.game() { self.task(ctx,"Querying PCGamingWiki (game title only)...",move||Event::Web(core::lookup(&g.name))); }
    }
    fn drain(&mut self,ctx:&egui::Context) {
        while let Ok(event)=self.rx.try_recv() {
            self.busy=false;
            match event {
                Event::Games(g,n,ms)=>{self.status=format!("{} entries across {n} Steam libraries in {ms} ms",g.len()); self.games=g;self.names=self.games.iter().map(|g|g.name.to_lowercase()).collect();self.refilter();}
                Event::Hardware(Ok(mut s))=>{s.fps=self.specs.fps;self.specs=s;self.plan=None;self.status="Hardware detected. Review GPU and VRAM; enter missing values.".into();}
                Event::Hardware(Err(e))=>self.status=e,
                Event::Files(f,ms)=>{self.status=format!("{} candidates in {ms} ms. Select the correct file.",f.len());self.files=f;if self.files.is_empty(){self.page=Page::Research;self.web(ctx);}else if self.files.len()==1{self.file=Some(0);}}
                Event::Web(Ok(w))=>{self.web=w;self.status="Research returned. Verify title and location; paste a local path and scan again.".into();}
                Event::Web(Err(e))=>self.status=format!("Online lookup failed: {e}. Use browser search."),
                Event::Preview(Ok(p))=>{
                    self.status=if !p.changes.is_empty(){format!("{} settings differ from selected profile.",p.changes.len())}else if p.audit.matched==0{"No requested keys found; not verified.".into()}else if p.audit.missing.is_empty(){"Already matches profile. No write needed.".into()}else{"Present settings match; some keys unavailable.".into()};
                    self.plan=Some(p);self.page=Page::Review;
                }
                Event::Preview(Err(e))=>{self.status=e;self.plan=None;}
                Event::Applied(Ok(u))=>{self.status=format!("Applied. Backup: {}",u.backup.display());self.undo=Some(u);self.plan=None;self.closed=false;self.restore_closed=false;}
                Event::Applied(Err(e))=>self.status=e,
                Event::Restored(Ok(()))=>{self.status="Original file restored.".into();self.undo=None;self.plan=None;self.closed=false;self.restore_closed=false;}
                Event::Restored(Err(e))=>self.status=e,
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame) {
        self.drain(ctx);
        if let Some(t)=self.startup.take(){self.first_frame_ms=Some(t.elapsed().as_millis());ctx.request_repaint();}
        else if self.defer_scan{self.defer_scan=false;self.scan(ctx);}
        egui::TopBottomPanel::top("header").show(ctx,|ui|{ui.horizontal(|ui|{
            ui.heading("Optimized Games"); ui.label("V1.2");
            if ui.button("Hardware & diagnostics").clicked(){self.settings=!self.settings;}
            if self.busy {ui.spinner();} if let Some(ms)=self.first_frame_ms{ui.small(format!("First UI update: {ms} ms"));}
        });ui.label(&self.status);});
        egui::SidePanel::left("library").default_width(290.0).show(ctx,|ui|{
            ui.heading("Steam library");
            ui.add_enabled_ui(!self.busy,|ui|{
                if ui.button("Refresh installed games").clicked(){self.scan(ctx);}
                ui.label("Extra Steam or library root (optional)");
                ui.text_edit_singleline(&mut self.extra_steam);
                ui.separator();
                if ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Search games")).changed(){self.refilter();}
                ui.small(format!("{} installed entries",self.games.len()));
                let mut select=None;
                egui::ScrollArea::vertical().show_rows(ui,30.0,self.visible.len(),|ui,range|{
                    for row in range {
                        let i=self.visible[row]; let g=&self.games[i];
                        if ui.selectable_label(self.selected==Some(i),&g.name).clicked(){select=Some(i);}
                    }
                });
                if let Some(i)=select {self.selected=Some(i);self.extra_config.clear();self.discover(ctx);}
            });
        });
        egui::CentralPanel::default().show(ctx,|ui|{
            egui::ScrollArea::vertical().show(ui,|ui|{
                if self.settings {
                    ui.heading("Hardware settings");
                    ui.add_enabled_ui(!self.busy,|ui|{
                        if ui.button("Detect my PC specs").clicked(){self.task(ctx,"Detecting CPU, GPU and RAM...",||Event::Hardware(core::detect()));}
                        egui::Grid::new("specs").num_columns(2).show(ui,|ui|{
                            ui.label("CPU model"); if ui.text_edit_singleline(&mut self.specs.cpu).changed(){self.plan=None;} ui.end_row();
                            ui.label("GPU model"); if ui.text_edit_singleline(&mut self.specs.gpu).changed(){self.plan=None;} ui.end_row();
                            ui.label("RAM (GB)"); if ui.add(egui::DragValue::new(&mut self.specs.ram).range(0..=1024)).changed(){self.plan=None;} ui.end_row();
                            ui.label("Logical CPU threads"); if ui.add(egui::DragValue::new(&mut self.specs.threads).range(0..=256)).changed(){self.plan=None;} ui.end_row();
                            ui.label("GPU VRAM (GB, 0 unknown)"); if ui.add(egui::DragValue::new(&mut self.specs.vram).range(0..=128)).changed(){self.plan=None;} ui.end_row();
                            ui.label("Target FPS (not guaranteed)"); if ui.add(egui::DragValue::new(&mut self.specs.fps).range(30..=240)).changed(){self.plan=None;} ui.end_row();
                        });
                        ui.label("Verify the active gaming GPU on multi-GPU computers. Specs stay in memory.");
                        if ui.button("Measure app memory").clicked(){self.memory=core::memory_snapshot();}
                        if let Some((ws,private))=self.memory{ui.label(format!("Working set: {:.1} MiB | Private committed: {:.1} MiB",ws as f64/1048576.0,private as f64/1048576.0));}
                        ui.small("Snapshot only. Task Manager can show a different memory metric. No periodic polling or forced memory trimming.");
                    });
                    ui.separator();
                }
                if let Some(g)=self.game(){
                    ui.heading(&g.name);ui.small(format!("Steam AppID {} • {}",g.id,g.dir.display()));
                    ui.horizontal(|ui|{
                        ui.selectable_value(&mut self.page,Page::Setup,"1  Setup");
                        ui.selectable_value(&mut self.page,Page::Review,"2  Review & manual");
                        ui.selectable_value(&mut self.page,Page::Research,"3  Research");
                    });
                    ui.separator();
                    ui.add_enabled_ui(!self.busy,|ui|{
                    if self.page==Page::Setup {
                        let old=self.mode;
                        ui.horizontal(|ui|{ui.selectable_value(&mut self.mode,Mode::Performance,"Performance");ui.selectable_value(&mut self.mode,Mode::Balanced,"Balanced");ui.selectable_value(&mut self.mode,Mode::Quality,"Quality");});
                        if old!=self.mode{self.plan=None;}
                        ui.label(format!("Hardware quality tier: {}/3",core::level(&self.specs,self.mode)));
                        if self.specs.cpu.is_empty(){ui.label("Hardware not configured. Open Hardware & diagnostics before checking.");}
                        ui.horizontal(|ui|{ui.label("Gameplay FPS target");if ui.add(egui::DragValue::new(&mut self.specs.fps).range(30..=240)).changed(){self.plan=None;self.closed=false;}});
                        ui.separator();
                        ui.heading("01  Optimization goals");
                        ui.horizontal(|ui|{
                            if ui.button("Competitive").clicked(){self.goals=Goals([true,true,true,true,true,true,true,false,true,true,true]);self.mode=Mode::Performance;self.plan=None;}
                            if ui.button("Balanced").clicked(){self.goals=Goals::default();self.mode=Mode::Balanced;self.plan=None;}
                            if ui.button("Visual quality").clicked(){self.goals=Goals([true,true,false,false,false,false,true,false,true,false,false]);self.mode=Mode::Quality;self.plan=None;}
                            if ui.button("Clear").clicked(){self.goals=Goals([false;11]);self.plan=None;}
                        });
                        let previous=self.goals;
                        for (i,(title,desc)) in core::GOALS.iter().enumerate(){
                            ui.group(|ui|{
                                ui.checkbox(&mut self.goals.0[i],egui::RichText::new(*title).strong());
                                ui.label(egui::RichText::new(*desc).small().weak());
                            });
                        }
                        if previous!=self.goals{self.plan=None;self.closed=false;}
                        ui.small("Some goals have no adapter for this game. Only existing supported settings are changed. Workload goals override shared quality settings.");
                        ui.separator();ui.heading("02  Configuration files");
                        ui.horizontal(|ui|{if ui.button("Find configurations").clicked(){self.discover(ctx);} if ui.button("Research online").clicked(){self.page=Page::Research;self.web(ctx);}
                            if ui.button("Search web in browser").clicked(){let q=format!("{} PC graphics configuration file location",g.name);let encoded:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().join("");ctx.open_url(egui::OpenUrl::new_tab(format!("https://www.google.com/search?q={encoded}"))); }
                        });
                        ui.label("Optional exact configuration file or game-specific folder");
                        ui.text_edit_singleline(&mut self.extra_config);
                        ui.separator();
                        ui.strong("Configuration candidates");
                        for (i,p) in self.files.iter().enumerate(){
                            if ui.selectable_label(self.file==Some(i),p.file_name().unwrap_or_default().to_string_lossy()).on_hover_text(p.display().to_string()).clicked(){self.file=Some(i);self.plan=None;self.closed=false;}
                        }
                        if let Some(p)=self.file.and_then(|i|self.files.get(i)){ui.small(p.display().to_string());}
                        ui.separator();ui.heading("03  Configuration health");
                        if ui.add_enabled(self.file.is_some(),egui::Button::new("Check / optimize game")).clicked(){
                            if let Some(p)=self.file.and_then(|i|self.files.get(i)).cloned(){
                                let s=self.specs.clone();let m=self.mode;let goals=self.goals;self.plan=None;self.closed=false;
                                self.task(ctx,"Preparing safe configuration preview...",move||Event::Preview(core::preview(&g,&p,&s,m,goals)));
                            }
                        }
                                            } else if self.page==Page::Review {
                        ui.heading("Configuration review");
                        if let Some(p)=&self.plan {
                            ui.small(p.path.display().to_string());
                            ui.horizontal_wrapped(|ui|{
                                if ui.button("Copy file path").clicked(){ctx.copy_text(p.path.display().to_string());}
                                if ui.button("Copy manual guide").clicked(){ctx.copy_text(p.manual_report());}
                                if ui.button("Open configuration folder").clicked(){
                                    if let Some(parent)=p.path.parent(){match core::command("explorer.exe").arg(parent).spawn(){Ok(_)=>{},Err(e)=>self.status=format!("Explorer error: {e}")}}
                                }
                            });
                            ui.separator();ui.strong("Profile comparison");
                            let present=p.audit.matched+p.changes.len();
                            ui.label(format!("{} matching  |  {} different  |  {} unavailable  |  {} requested",p.audit.matched,p.changes.len(),p.audit.missing.len(),p.audit.total));
                            if present>0 {ui.add(egui::ProgressBar::new(p.audit.matched as f32/present as f32).text("Present settings matching profile"));}
                            if !p.audit.missing.is_empty(){ui.collapsing("Unavailable settings (left untouched)",|ui|{for k in &p.audit.missing{ui.monospace(k);}});}
                            ui.heading("Manual optimization guide");
                            ui.label("Close the game, make a separate backup, then replace only the specified line or change the equivalent in-game setting. Recheck before editing; never add unavailable keys.");
                            ui.checkbox(&mut self.manual_all,"Also show settings that already match");
                            for r in &p.audit.rows {
                                if !r.changed&&!self.manual_all{continue;}
                                ui.group(|ui|{
                                    ui.horizontal_wrapped(|ui|{
                                        ui.strong(&r.key);
                                        ui.colored_label(if r.changed{egui::Color32::from_rgb(234,179,92)}else{egui::Color32::from_rgb(105,195,152)},if r.changed{"Change suggested"}else{"Already matching"});
                                        ui.small(format!("Line {} {}",r.line,r.section));
                                    });
                                    ui.label(r.reason);
                                    ui.horizontal_wrapped(|ui|{ui.label("Current:");ui.monospace(&r.current);ui.label("Recommended:");ui.monospace(&r.recommended);});
                                    if r.changed{
                                        ui.label("Find this line:");ui.monospace(&r.original_line);
                                        ui.label("Replace with:");ui.monospace(&r.replacement_line);
                                        if ui.small_button("Copy replacement line").clicked(){ctx.copy_text(r.replacement_line.clone());}
                                    }
                                });
                            }
                            if p.changes.is_empty(){ui.label("No changes to apply for the supported values found.");}
                            ui.small("Configuration compliance is not measured FPS, latency or hardware utilization.");
                        }else{ui.label("No active review. Select a file and check it in Setup.");if ui.button("Back to setup").clicked(){self.page=Page::Setup;}}
                        ui.checkbox(&mut self.closed,"I closed the game and confirmed the selected file belongs to it.");
                        if ui.add_enabled(self.closed && self.plan.as_ref().is_some_and(|p|!p.changes.is_empty()),egui::Button::new("Apply with backup")).clicked(){
                            if let Some(p)=self.plan.take(){self.task(ctx,"Saving backup and applying...",move||Event::Applied(core::apply(p)));}
                        }
                    }else{
                        ui.heading("Configuration research");
                        ui.label("Search public config documentation. Only the game title is sent; results are not applied automatically.");
                        if ui.button("Search PCGamingWiki").clicked(){self.web(ctx);}
                        if !self.web.is_empty(){ui.add(egui::TextEdit::multiline(&mut self.web).desired_width(f32::INFINITY).desired_rows(14).interactive(false));}
                    }
                    });
                } else {ui.heading("Select a Steam game");ui.label("Open Settings to detect or enter your computer specifications.");}
                if let Some(u)=self.undo.clone() {
                    ui.separator();ui.collapsing("Restore last optimization",|ui|{
                        ui.small(format!("Target: {}",u.path.display()));
                        ui.small(format!("Backup: {}",u.backup.display()));
                        ui.checkbox(&mut self.restore_closed,"I closed the game associated with this backup.");
                        if ui.add_enabled(!self.busy&&self.restore_closed,egui::Button::new("Restore verified backup")).clicked(){
                            let u=u.clone();self.task(ctx,"Restoring backup...",move||Event::Restored(core::restore(&u)));
                        }
                    });
                }
                ui.separator();ui.small("No registry writes, game injection, executable modification, or system tweaks. Unknown formats are read-only.");
            });
        });
    }
}
fn main()->eframe::Result<()> {
    let start=Instant::now();
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1120.0,760.0]).with_min_inner_size([800.0,540.0]),vsync:true,..Default::default()};
    eframe::run_native("Optimized Games",options,Box::new(move|cc|Ok(Box::new(App::new(cc,start)))))
}
