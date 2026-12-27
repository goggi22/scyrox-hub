#![cfg_attr(not(debug_assertions),windows_subsystem="windows")]
mod hid;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{path::{Path,PathBuf},time::Duration};
use tao::{dpi::{LogicalSize,PhysicalPosition},event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoopBuilder},window::{WindowBuilder,Fullscreen}};
use wry::{WebViewExtWindows,WebViewBuilder,WebContext,NewWindowResponse,PermissionResponse,PageLoadEvent};
const URL:&str="https://scyrox.net/";
const TITLE:&str="Scyrox Hub — Rust";
#[derive(Debug)] enum AppEvent { Ipc(Value),Hid(Value),Navigate(String),Page(String,bool), Offline, Probe, Action(String) }
fn allowed(s:&str)->bool {url::Url::parse(s).ok().is_some_and(|u|u.scheme()=="https"&&u.username().is_empty()&&u.password().is_none()&&u.port_or_known_default()==Some(443)&&matches!(u.host_str(),Some("scyrox.net"|"www.scyrox.net"|"scyrox.com"|"www.scyrox.com")))}
fn external(s:&str){if url::Url::parse(s).ok().is_some_and(|u|matches!(u.scheme(),"http"|"https")&&u.username().is_empty()&&u.password().is_none()){let _=open::that_detached(s);}}
#[derive(Serialize,Deserialize,Clone)]struct Settings{width:u32,height:u32,x:Option<i32>,y:Option<i32>,maximized:bool,zoom:f64}
impl Default for Settings{fn default()->Self{Self{width:1720,height:980,x:None,y:None,maximized:false,zoom:1.0}}}
fn settings(path:&Path)->Settings{let mut s:Settings=std::fs::read_to_string(path).ok().and_then(|x|serde_json::from_str(&x).ok()).unwrap_or_default();s.width=s.width.clamp(960,3840);s.height=s.height.clamp(640,2160);s.zoom=s.zoom.clamp(0.75,2.0);s}
fn save(path:&Path,s:&Settings){if let Ok(j)=serde_json::to_string_pretty(s){let _=std::fs::write(path,j);}}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
#[link(name="kernel32")]extern "system"{fn CreateMutexW(attributes:*const std::ffi::c_void,owner:i32,name:*const u16)->isize;fn GetLastError()->u32;fn CloseHandle(h:isize)->i32;}
#[link(name="user32")]extern "system"{fn FindWindowW(class:*const u16,title:*const u16)->isize;fn ShowWindow(hwnd:isize,cmd:i32)->i32;fn SetForegroundWindow(hwnd:isize)->i32;fn GetKeyState(key:i32)->i16;fn MessageBoxW(hwnd:isize,text:*const u16,caption:*const u16,typ:u32)->i32;}
struct Lock(isize);impl Drop for Lock{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn lock(test:bool)->Option<Lock>{let name=if test{format!("Local\\ScyroxHubRust-test-{}",std::process::id())}else{"Local\\ScyroxHubRust-1".into()};unsafe{let h=CreateMutexW(std::ptr::null(),0,wide(&name).as_ptr());if h==0{return None}if GetLastError()==183{CloseHandle(h);let hwnd=FindWindowW(std::ptr::null(),wide(TITLE).as_ptr());if hwnd!=0{ShowWindow(hwnd,9);SetForegroundWindow(hwnd);}return None}Some(Lock(h))}}
fn log(root:&Path,text:&str){use std::io::Write;if let Ok(mut f)=std::fs::OpenOptions::new().create(true).append(true).open(root.join("startup.log")){let _=writeln!(f,"{}",text);}}
fn main(){if let Err(e)=run(){unsafe{MessageBoxW(0,wide(&format!("Не удалось запустить Scyrox Hub:\n{e}")).as_ptr(),wide(TITLE).as_ptr(),0x10);}}}
fn run()->Result<(),Box<dyn std::error::Error>>{
 let test=std::env::var_os("SCYROX_HUB_TEST_PROFILE").map(PathBuf::from);
 let _lock=match lock(test.is_some()){Some(x)=>x,None=>return Ok(())};
 let root=test.clone().unwrap_or_else(||PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(||".".into())).join("ScyroxHubRust"));
 std::fs::create_dir_all(&root)?;let state_path=root.join("window-state.json");let mut state=settings(&state_path);if test.is_none()&&!state_path.exists(){if let Some(roaming)=std::env::var_os("APPDATA"){if let Ok(raw)=std::fs::read_to_string(PathBuf::from(roaming).join("scyrox-hub/window-state.json")){if let Ok(v)=serde_json::from_str::<Value>(&raw){state.width=v["width"].as_u64().unwrap_or(1720).clamp(960,3840) as u32;state.height=v["height"].as_u64().unwrap_or(980).clamp(640,2160) as u32;state.x=v["x"].as_i64().and_then(|x|i32::try_from(x).ok());state.y=v["y"].as_i64().and_then(|x|i32::try_from(x).ok());state.zoom=v["zoomFactor"].as_f64().unwrap_or(1.0).clamp(0.75,2.0);state.maximized=v["isMaximized"].as_bool().unwrap_or(false);}}}}
 let event_loop=EventLoopBuilder::<AppEvent>::with_user_event().build();let proxy=event_loop.create_proxy();
 let mut b=WindowBuilder::new().with_title(TITLE).with_min_inner_size(LogicalSize::new(960,640)).with_inner_size(LogicalSize::new(state.width,state.height)).with_visible(false).with_maximized(state.maximized);
 if let (Some(x),Some(y))=(state.x,state.y){b=b.with_position(PhysicalPosition::new(x,y));}
 let window=b.build(&event_loop)?;
 if let Some(m)=window.current_monitor(){let size=m.size();let factor=m.scale_factor();if state.width> (size.width as f64/factor) as u32||state.height>(size.height as f64/factor) as u32{window.set_inner_size(LogicalSize::new((size.width as f64/factor-40.0).max(960.0),(size.height as f64/factor-60.0).max(640.0)));}}
 let worker=hid::start(root.join("permitted-devices.json"),proxy.clone());
 let mut context=WebContext::new(Some(root.join("webview")));
 let ipc=proxy.clone();let nav=proxy.clone();let popup=proxy.clone();let ready=proxy.clone();
 let webview=WebViewBuilder::new_with_web_context(&mut context)
  .with_background_color((14,14,17,255)).with_devtools(true).with_hotkeys_zoom(false)
  .with_permission_handler(|_|PermissionResponse::Deny)
  .with_initialization_script_for_main_only(include_str!("bridge.js"),true)
  .with_ipc_handler(move|req|{if allowed(&req.uri().to_string())&&req.body().len()<65536{if let Ok(v)=serde_json::from_str::<Value>(req.body()){let _=ipc.send_event(AppEvent::Ipc(v));}}})
  .with_navigation_handler(move|s|{if allowed(&s)||s=="about:blank"{true}else{external(&s);let _=&nav;false}})
  .with_new_window_req_handler(move|s,_|{if allowed(&s){let _=popup.send_event(AppEvent::Navigate(s));}else{external(&s)}NewWindowResponse::Deny})
  .with_on_page_load_handler(move|ev,s|{let _=ready.send_event(AppEvent::Page(s,matches!(ev,PageLoadEvent::Finished)));})
  .with_url("about:blank").build(&window)?;
 let offline_proxy=proxy.clone(); let mut nav_token=0i64;
 unsafe { webview.webview().add_NavigationCompleted(&webview2_com::NavigationCompletedEventHandler::create(Box::new(move |_,args| {
   if let Some(a)=args{let mut success=windows_core::BOOL(0);a.IsSuccess(&mut success)?;if !success.as_bool(){let mut error=webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS(0);a.WebErrorStatus(&mut error)?;if error!=webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED{let _=offline_proxy.send_event(AppEvent::Offline);}}}Ok(())
 })),&mut nav_token)?; }
 let keyboard_proxy=proxy.clone();let mut kb_token=0i64;
 unsafe{
  use webview2_com::Microsoft::Web::WebView2::Win32::*;
  webview.controller().add_AcceleratorKeyPressed(&webview2_com::AcceleratorKeyPressedEventHandler::create(Box::new(move|_,args|{
   if let Some(a)=args{let mut kind=COREWEBVIEW2_KEY_EVENT_KIND(0);a.KeyEventKind(&mut kind)?;if kind==COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN||kind==COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN{
    let mut vk=0u32;a.VirtualKey(&mut vk)?;let ctrl=GetKeyState(0x11)<0;let shift=GetKeyState(0x10)<0;let alt=GetKeyState(0x12)<0;
    let action=match (vk,ctrl,shift,alt){(0x7A,false,_,false)=>Some("fullscreen"),(0x7B,false,_,false)=>Some("devtools"),(0xBB|0x6B,true,_,false)=>Some("zoomIn"),(0xBD|0x6D,true,_,false)=>Some("zoomOut"),(0x30|0x60,true,_,false)=>Some("zoomReset"),(0x52,true,true,false)=>Some("hardReload"),(0x52,true,false,false)=>Some("reload"),(0x44,true,true,false)=>Some("resetHid"),_=>None};if let Some(a_name)=action{a.SetHandled(true)?;let _=keyboard_proxy.send_event(AppEvent::Action(a_name.into()));}
   }}Ok(())
  })),&mut kb_token)?;
 }
 {let p=proxy.clone();std::thread::spawn(move||{for wait in [4,6,10,15,20]{std::thread::sleep(Duration::from_secs(wait));let _=p.send_event(AppEvent::Probe);}});}
 let _=webview.load_url(URL);
 let _=webview.zoom(state.zoom);window.set_visible(true);log(&root,"Rust window created; WebView2 initialized.");
 let mut online=false;let mut session=String::new();let mut last_window_update=std::time::Instant::now();
 event_loop.run(move|event,_,flow|{
  *flow=ControlFlow::Wait;
  match event{
   Event::UserEvent(AppEvent::Offline)=>{if webview.url().ok().is_some_and(|s|allowed(&s)){let html=wide(r#"<!doctype html><meta charset=utf-8><title>Scyrox Hub</title><style>body{background:#0e0e11;color:#f3f4f6;display:grid;place-items:center;height:100vh;margin:0;font:15px Segoe UI}main{background:#16181f;border:1px solid #2a2d3a;padding:28px;border-radius:14px;text-align:center}a{display:inline-block;background:#e5ff00;color:#111;padding:10px 24px;border-radius:8px;text-decoration:none;font-weight:bold}</style><main><h2>Не удалось загрузить Scyrox Hub</h2><p>Проверь интернет-соединение.</p><a href=https://scyrox.net/>Повторить</a></main>"#);unsafe{let _=webview.webview().NavigateToString(windows_core::PCWSTR(html.as_ptr()));}}}
   Event::UserEvent(AppEvent::Probe)=>{{let r=root.clone();let _=webview.evaluate_script_with_callback("({title:document.title,origin:location.origin,appNodes:document.querySelector('#app')?.querySelectorAll('*').length||0,readyState:document.readyState,resources:performance.getEntriesByType('resource').length,webhid:typeof navigator.hid?.requestDevice==='function'})",move|s|log(&r,&format!("Page probe: {s}")));}}
   Event::UserEvent(AppEvent::Action(action))=>{match action.as_str(){
     "fullscreen"=>{if window.fullscreen().is_some(){window.set_fullscreen(None)}else{window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())))}},
     "zoomIn"=>{state.zoom=(state.zoom+0.1).min(2.0);let _=webview.zoom(state.zoom);},
     "zoomOut"=>{state.zoom=(state.zoom-0.1).max(0.75);let _=webview.zoom(state.zoom);},
     "zoomReset"=>{state.zoom=1.0;let _=webview.zoom(1.0);},
     "reload"=>{let _=webview.reload();},
     "hardReload"=>{unsafe{let _=webview.webview().CallDevToolsProtocolMethod(windows_core::w!("Page.reload"),windows_core::w!(r#"{"ignoreCache":true}"#),&webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_,_|Ok(()))));}},
     "resetHid"=>{let _=worker.send(json!({"op":"reset"}));let _=webview.reload();},
     "devtools"=>{if webview.is_devtools_open(){webview.close_devtools()}else{webview.open_devtools()}}, _=>{}
    }}
   Event::UserEvent(AppEvent::Navigate(s))=>{let _=webview.load_url(&s);}
   Event::UserEvent(AppEvent::Page(s,finished))=>{if !finished{online=false;session.clear();let _=worker.send(json!({"op":"cancel","session":"navigation"}));}else if allowed(&s){log(&root,"Allowed site navigation completed.");}}
   Event::UserEvent(AppEvent::Ipc(v))=>{
    if !webview.url().ok().is_some_and(|s|allowed(&s)){return;}
    let op=v["op"].as_str().unwrap_or("");
    if op=="ready"{session=v["session"].as_str().unwrap_or("").to_owned();online=true;log(&root,&format!("WebHID bridge ready: {}",v["webhid"]==true));return;}
    if !online||v["session"].as_str()!=Some(session.as_str()){return;}
    if op=="appReady"{log(&root,&format!("UI mounted: {} nodes; title {}",v["nodes"],v["title"]));return;}if op=="pageError"{log(&root,&format!("Page runtime error: {}",v["message"]));return;}if op=="window"{if let Some(a)=v["action"].as_str(){let _=proxy.send_event(AppEvent::Action(a.to_owned()));}}else{if matches!(op,"get"|"list"|"open"|"close"|"select"){log(&root,&format!("HID operation: {op}"));}let _=worker.send(v);}
   }
   Event::UserEvent(AppEvent::Hid(v))=>{if online&&v["session"].as_str()==Some(session.as_str())&&webview.url().ok().is_some_and(|s|allowed(&s)){if v["kind"]=="reply"&&v.get("error").is_some(){log(&root,&format!("HID reply error: {}",v["error"]));}if let Ok(j)=serde_json::to_string(&v){let _=webview.evaluate_script(&format!("window.__scyrox_receive?.({j})"));}}}
   Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>{let _=worker.send(json!({"op":"shutdown"}));state.maximized=window.is_maximized();save(&state_path,&state);*flow=ControlFlow::Exit;}
   Event::WindowEvent{event:WindowEvent::Moved(_)|WindowEvent::Resized(_),..}=>{
    if !window.is_maximized()&&window.fullscreen().is_none()&&!window.is_minimized(){let size=window.inner_size().to_logical::<u32>(window.scale_factor());state.width=size.width;state.height=size.height;if let Ok(p)=window.outer_position(){state.x=Some(p.x);state.y=Some(p.y);}}
    if last_window_update.elapsed()>Duration::from_secs(2){last_window_update=std::time::Instant::now();save(&state_path,&state);}
   } _=>{}
  }
 });
}
#[cfg(test)]mod tests{use super::*;#[test]fn origin(){assert!(allowed("https://scyrox.net/"));assert!(allowed("https://www.scyrox.com/"));for v in ["http://scyrox.net","https://evil.scyrox.net","https://scyrox.net.evil.org","https://scyrox.net:8080","https://scyrox.net@evil.org","https://a@scyrox.net"]{assert!(!allowed(v),"{v}");}}}
