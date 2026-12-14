#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod core;
use core::{Game, Mode, Plan, Specs, Undo};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc::{self, Receiver, Sender}, thread, time::Instant};

enum Event { Games(Vec<Game>,usize,u128), Hardware(Result<Specs,String>), Files(Vec<PathBuf>,u128), Web(Result<String,String>), Preview(Result<Plan,String>), Applied(Result<Undo,String>), Restored(Result<(),String>) }
struct App {
    tx:Sender<Event>, rx:Receiver<Event>, busy:bool, games:Vec<Game>, selected:Option<usize>, filter:String,
    extra_steam:String, extra_config:String, specs:Specs, mode:Mode, files:Vec<PathBuf>, file:Option<usize>,
    plan:Option<Plan>, undo:Option<Undo>, closed:bool, web:String, status:String, settings:bool,
}
impl App {
    fn new(cc:&eframe::CreationContext<'_>)->Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (tx,rx)=mpsc::channel();
        let mut a=Self{tx,rx,busy:false,games:vec![],selected:None,filter:String::new(),extra_steam:String::new(),extra_config:String::new(),specs:Specs{fps:144,..Default::default()},mode:Mode::Balanced,files:vec![],file:None,plan:None,undo:None,closed:false,web:String::new(),status:String::new(),settings:false};
        a.scan(&cc.egui_ctx); a
    }
    fn task<F:FnOnce()->Event+Send+'static>(&mut self,ctx:&egui::Context,label:&str,f:F) {
        self.busy=true; self.status=label.into();
        let tx=self.tx.clone(); let ctx=ctx.clone();
        thread::spawn(move|| { let _=tx.send(f()); ctx.request_repaint(); });
    }
    fn scan(&mut self,ctx:&egui::Context) {
        self.selected=None; self.files.clear(); self.file=None; self.plan=None; self.web.clear(); self.closed=false;
        let p=self.extra_steam.clone();
        self.task(ctx,"Reading Steam manifests...",move||{let t=Instant::now();let(g,n)=core::scan(&p); Event::Games(g,n,t.elapsed().as_millis())});
    }
    fn game(&self)->Option<Game> { self.selected.and_then(|i|self.games.get(i)).cloned() }
    fn discover(&mut self,ctx:&egui::Context) {
        if let Some(g)=self.game() {
            self.files.clear(); self.file=None; self.plan=None; self.closed=false; self.web.clear();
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
                Event::Games(g,n,ms)=>{self.status=format!("{} entries across {n} Steam libraries in {ms} ms",g.len()); self.games=g;}
                Event::Hardware(Ok(mut s))=>{s.fps=self.specs.fps;self.specs=s;self.plan=None;self.status="Hardware detected. Review GPU and VRAM; enter missing values.".into();}
                Event::Hardware(Err(e))=>self.status=e,
                Event::Files(f,ms)=>{self.status=format!("{} candidates in {ms} ms. Select the correct file.",f.len());self.files=f;if self.files.is_empty(){self.web(ctx);}}
                Event::Web(Ok(w))=>{self.web=w;self.status="Research returned. Verify title and location; paste a local path and scan again.".into();}
                Event::Web(Err(e))=>self.status=format!("Online lookup failed: {e}. Use browser search."),
                Event::Preview(Ok(p))=>{self.status=format!("{} proposed changes. Review before applying.",p.changes.len());self.plan=Some(p);}
                Event::Preview(Err(e))=>{self.status=e;self.plan=None;}
                Event::Applied(Ok(u))=>{self.status=format!("Applied. Backup: {}",u.backup.display());self.undo=Some(u);self.plan=None;self.closed=false;}
                Event::Applied(Err(e))=>self.status=e,
                Event::Restored(Ok(()))=>{self.status="Original file restored.".into();self.undo=None;self.plan=None;self.closed=false;}
                Event::Restored(Err(e))=>self.status=e,
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame) {
        self.drain(ctx);
        egui::TopBottomPanel::top("header").show(ctx,|ui|{ui.horizontal(|ui|{
            ui.heading("OPTIMIZED GAMES"); ui.label("V1.0 • Experimental");
            if ui.button("Settings").clicked(){self.settings=!self.settings;}
            if self.busy {ui.spinner();}
        });ui.label(&self.status);});
        egui::SidePanel::left("library").default_width(290.0).show(ctx,|ui|{
            ui.heading("Steam library");
            ui.add_enabled_ui(!self.busy,|ui|{
                if ui.button("Refresh installed games").clicked(){self.scan(ctx);}
                ui.label("Extra Steam or library root (optional)");
                ui.text_edit_singleline(&mut self.extra_steam);
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Search games"));
                let filter=self.filter.to_lowercase();
                let mut select=None;
                egui::ScrollArea::vertical().show(ui,|ui|{
                    for (i,g) in self.games.iter().enumerate(){
                        if g.name.to_lowercase().contains(&filter) && ui.selectable_label(self.selected==Some(i),&g.name).clicked(){select=Some(i);}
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
                        ui.label("Verify the active gaming GPU on multi-GPU computers. Specs stay in memory in V1.");
                    });
                    ui.separator();
                }
                if let Some(g)=self.game(){
                    ui.heading(&g.name);ui.label(format!("Steam AppID {} • {}",g.id,g.dir.display()));
                    ui.add_enabled_ui(!self.busy,|ui|{
                        let old=self.mode;
                        ui.horizontal(|ui|{ui.selectable_value(&mut self.mode,Mode::Performance,"Performance");ui.selectable_value(&mut self.mode,Mode::Balanced,"Balanced");ui.selectable_value(&mut self.mode,Mode::Quality,"Quality");});
                        if old!=self.mode{self.plan=None;}
                        ui.label(format!("Estimated quality tier: {}/3",core::level(&self.specs,self.mode)));
                        ui.horizontal(|ui|{if ui.button("Find configurations").clicked(){self.discover(ctx);} if ui.button("Research online").clicked(){self.web(ctx);}
                            if ui.button("Search web in browser").clicked(){let q=format!("{} PC graphics configuration file location",g.name);let encoded:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().join("");ctx.open_url(egui::OpenUrl::new_tab(format!("https://www.google.com/search?q={encoded}"))); }
                        });
                        ui.label("Optional exact configuration file or game-specific folder");
                        ui.text_edit_singleline(&mut self.extra_config);
                        ui.separator();
                        ui.strong("Configuration candidates");
                        for (i,p) in self.files.iter().enumerate(){
                            if ui.selectable_label(self.file==Some(i),p.display().to_string()).clicked(){self.file=Some(i);self.plan=None;self.closed=false;}
                        }
                        if ui.add_enabled(self.file.is_some(),egui::Button::new("Optimize game • preview")).clicked(){
                            if let Some(p)=self.file.and_then(|i|self.files.get(i)).cloned(){
                                let s=self.specs.clone();let m=self.mode;self.plan=None;
                                self.task(ctx,"Preparing safe configuration preview...",move||Event::Preview(core::preview(&g,&p,&s,m)));
                            }
                        }
                        if let Some(p)=&self.plan {
                            ui.separator();ui.strong("Proposed changes");ui.label(p.path.display().to_string());
                            for c in &p.changes{ui.monospace(c);}
                        }
                        ui.checkbox(&mut self.closed,"I closed the game and confirmed the selected file belongs to it.");
                        if ui.add_enabled(self.closed && self.plan.is_some(),egui::Button::new("Apply with backup")).clicked(){
                            if let Some(p)=self.plan.clone(){self.task(ctx,"Saving backup and applying...",move||Event::Applied(core::apply(p)));}
                        }
                    });
                } else {ui.heading("Select a Steam game");ui.label("Open Settings to detect or enter your computer specifications.");}
                if let Some(u)=&self.undo {ui.separator();ui.label(format!("Last backup: {}",u.backup.display()));}
                if ui.add_enabled(!self.busy && self.closed && self.undo.is_some(),egui::Button::new("Restore last optimization")).clicked(){
                    if let Some(u)=self.undo.clone(){self.task(ctx,"Restoring backup...",move||Event::Restored(core::restore(&u)));}
                }
                if !self.web.is_empty(){ui.separator();ui.heading("Online research");ui.label("External evidence only. Never executed or applied automatically.");ui.add(egui::TextEdit::multiline(&mut self.web).desired_width(f32::INFINITY).desired_rows(14).interactive(false));}
                ui.separator();ui.small("No registry writes, game injection, executable modification, or system tweaks. Unknown formats are read-only.");
            });
        });
    }
}
fn main()->eframe::Result<()> {
    let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1120.0,760.0]).with_min_inner_size([800.0,540.0]),vsync:true,..Default::default()};
    eframe::run_native("Optimized Games",options,Box::new(|cc|Ok(Box::new(App::new(cc)))))
}
