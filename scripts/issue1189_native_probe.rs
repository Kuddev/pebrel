extern crate pebrel_terminal as nebula_terminal;
use std::{collections::HashMap,fs,io::{Read,Write},path::{Path,PathBuf},sync::{Arc,Mutex},thread,time::{Duration,Instant}};
use pebrel_terminal::{event::{Event,EventListener,WindowSize},grid::Dimensions,index::{Line,Column},term::{Config,Term,TermMode,test::TermSize},tty::{self,EventedReadWrite},vte::ansi};
mod runtime_api { include!(concat!(env!("CARGO_MANIFEST_DIR"),"/runtime.rs")); }
mod ai_agents { include!(concat!(env!("CARGO_MANIFEST_DIR"),"/agents.rs")); }
mod terminal_input { include!(concat!(env!("CARGO_MANIFEST_DIR"),"/input.rs")); }
#[derive(Clone,Default)]struct Replies(Arc<Mutex<Vec<String>>>);
impl EventListener for Replies {fn send_event(&self,e:Event){if let Event::PtyWrite(s)=e{self.0.lock().unwrap().push(s);}}}
struct Session {pty:tty::Pty,term:Term<Replies>,parser:ansi::Processor,replies:Replies,raw:Vec<u8>,reply_enabled:bool}
impl Session {
 fn send(&mut self,mut data:&[u8]){let end=Instant::now()+Duration::from_secs(5);while !data.is_empty(){match self.pty.writer().write(data){Ok(n)=>data=&data[n..],Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(5)),Err(e)=>panic!("write: {e}")};assert!(Instant::now()<end);}}
 fn pump(&mut self,ms:u64){let end=Instant::now()+Duration::from_millis(ms);let mut buf=[0;65536];while Instant::now()<end{match self.pty.reader().read(&mut buf){Ok(n) if n>0=>{self.raw.extend_from_slice(&buf[..n]);self.parser.advance(&mut self.term,&buf[..n]);let replies:Vec<_>=self.replies.0.lock().unwrap().drain(..).collect();for s in replies {if self.reply_enabled {self.send(s.as_bytes());}}},Ok(_)=>(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>(),Err(_)=>break};thread::sleep(Duration::from_millis(5));}}
 fn screen(&self)->String{(0..self.term.screen_lines()).map(|r|(0..self.term.columns()).map(|c|self.term.grid()[Line(r as i32)][Column(c)].c).collect::<String>()).collect::<Vec<_>>().join("\n")}
 fn save(&self,out:&Path,label:&str){fs::write(out.join(format!("{label}.raw")),&self.raw).unwrap();fs::write(out.join(format!("{label}.screen.txt")),self.screen()).unwrap();}
}
fn session(program:String,args:Vec<String>,home:&Path)->Session {
 fs::create_dir_all(home).unwrap();let mut env:HashMap<String,String>=std::env::vars().filter(|(k,_)|["SystemRoot","WINDIR","PATH","TEMP","TMP","COMSPEC","PATHEXT"].iter().any(|n|k.eq_ignore_ascii_case(n))).collect();
 for (k,v) in [("HOME",home.to_string_lossy().into_owned()),("USERPROFILE",home.to_string_lossy().into_owned()),("APPDATA",home.join("AppData/Roaming").to_string_lossy().into_owned()),("LOCALAPPDATA",home.join("AppData/Local").to_string_lossy().into_owned()),("GEMINI_API_KEY","offline-fixture-key".into()),("HTTPS_PROXY","http://127.0.0.1:9".into()),("HTTP_PROXY","http://127.0.0.1:9".into()),("ALL_PROXY","http://127.0.0.1:9".into()),("NO_PROXY","".into()),("TERM","xterm-256color".into())]{env.insert(k.into(),v);}
 let options=tty::Options{shell:Some(tty::Shell::new(program,args)),working_directory:Some(home.to_path_buf()),env,env_is_complete:true,escape_args:true,..Default::default()};
 let pty=tty::new(&options,WindowSize{num_cols:110,num_lines:30,cell_width:8,cell_height:16},0).unwrap();let replies=Replies::default();let config=Config{kitty_keyboard:false,conpty_resize:true,suppress_bringup_da1:tty::conpty_sideload_enabled(),..Default::default()};
 Session{pty,term:Term::new(config,&TermSize::new(110,30),replies.clone()),parser:ansi::Processor::new(),replies,raw:Vec::new(),reply_enabled:true}
}
fn sequence(program:&str,mode:TermMode)->Vec<u8>{terminal_input::build_runtime_sequence_for_program(runtime_api::RuntimeKey::Enter,runtime_api::RuntimeKeyModifiers{shift:true,..Default::default()},1,mode,Some(program))}
fn main(){
 let args:Vec<_>=std::env::args().collect();
 if args.get(1).map(String::as_str)==Some("--reader") {use windows_sys::Win32::System::Console::{GetStdHandle,SetConsoleMode,STD_INPUT_HANDLE};unsafe{assert_ne!(SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE),0x200|0x80),0)};let mut b=[0;3];std::io::stdin().read_exact(&mut b).unwrap();fs::write(&args[2],format!("{:02x?}",b)).unwrap();return;}
 let fixed=args.get(3).map(String::as_str)==Some("fixed");let out=PathBuf::from(&args[1]);let agy=args[2].clone();fs::create_dir_all(&out).unwrap();
 let native=sequence("antigravity",TermMode::WIN32_INPUT_MODE);fs::write(out.join("production-shift-enter.hex"),format!("{:02x?}",native)).unwrap();
 for (label,key) in [("native-record",native.clone()),("lf",b"\n".to_vec())]{let path=out.join(format!("reader-{label}.txt"));let mut s=session(std::env::current_exe().unwrap().to_string_lossy().into_owned(),vec!["--reader".into(),path.to_string_lossy().into_owned()],&out.join(format!("reader-home-{label}")));s.reply_enabled=false;s.pump(500);s.send(b"A");s.send(&key);s.send(b"B");s.pump(1500);let received=fs::read_to_string(path).unwrap();println!("reader {label}={received}");assert_eq!(received,if label=="native-record" && !fixed {"[41, 0d, 42]"}else{"[41, 0a, 42]"});}
 for (label,key) in [("production-shift",native),("control-j",b"\n".to_vec())]{
  let home=out.join(format!("agy-home-{label}"));fs::create_dir_all(home.join(".gemini/antigravity-cli/cache")).unwrap();fs::write(home.join(".gemini/antigravity-cli/cache/onboarding.json"),r#"{"onboardingComplete":true,"consumerOnboardingComplete":true,"enterpriseOnboardingComplete":true}"#).unwrap();fs::write(home.join(".gemini/antigravity-cli/settings.json"),r#"{"modelProvider":"gemini"}"#).unwrap();
  let mut s=session(agy.clone(),vec!["--settings".into(),r#"{"modelProvider":"gemini"}"#.into()],&home);
  s.pump(2500);s.save(&out,&format!("{label}-startup"));if s.screen().contains("Do you trust"){s.send(b"\r");s.pump(2000);}s.save(&out,&format!("{label}-ready"));assert!(s.screen().contains("Gemini API key"),"actual prompt not ready: {}",s.screen());
  assert!(s.term.mode().contains(TermMode::WIN32_INPUT_MODE),"9001 not negotiated: {:?}",s.term.mode());assert!(!s.term.mode().intersects(TermMode::KITTY_KEYBOARD_PROTOCOL));
  s.send(b"FIRST1189");s.pump(500);s.send(&key);s.pump(1200);s.save(&out,&format!("{label}-after-key"));s.send(b"SECOND1189");s.pump(600);s.save(&out,&format!("{label}-after-text"));
  let screen=s.screen();let multiline=screen.lines().any(|line|line.starts_with("  SECOND1189")) && !screen.contains("esc to cancel");
  assert_eq!(multiline,label=="control-j" || fixed,"actual agy edit/submit state: {label}: {screen}");
  println!("AGY {label} multiline={multiline} mode={:?}\n{}",s.term.mode(),screen);
 }
 fs::write(out.join("acceptance.json"),format!(r#"{{"expected_fixed":{fixed},"native_byte_reader":true,"actual_agy_1_5_26":true}}"#)).unwrap();
}
