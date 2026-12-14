#![cfg_attr(all(windows,not(debug_assertions)), windows_subsystem="windows")]
mod core;
mod engine;
#[cfg(windows)]
mod native;
#[cfg(windows)]
fn main(){if let Err(e)=native::run(){native_windows_gui::error_message("Optimized Games", &e);}}
#[cfg(not(windows))]
fn main(){println!("Optimized Games requires Windows 10/11.");}
