use hidapi::{HidApi,HidDevice,DeviceInfo};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{collections::{HashMap,HashSet,BTreeMap},hash::{Hash,Hasher},path::{Path,PathBuf},sync::mpsc::{self,Receiver,Sender},thread,time::{Duration,Instant}};
use tao::event_loop::EventLoopProxy;
use crate::AppEvent;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq,Hash)]
#[serde(rename_all="camelCase")]
struct Permission { vendor_id:u16, product_id:u16, usage_page:u16, usage:u16, serial:String }
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
struct Report { report_id:u8, bytes:usize }
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
struct Collection { usage_page:u16,usage:u16,input_reports:Vec<Report>,output_reports:Vec<Report>,feature_reports:Vec<Report> }
impl Collection {
 fn config(&self)->bool { self.usage_page>=0xff00 && self.input_reports.len()==1 && self.output_reports.len()==1 && self.output_reports[0].report_id==8 }
}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
struct Device { id:String, vendor_id:u16, product_id:u16, product_name:String, serial_number:String, collections:Vec<Collection>, config:bool }
struct Entry { info:DeviceInfo, permission:Permission, device:Device }
#[derive(Clone,Copy,Default)] struct Globals { id:u8,size:usize,count:usize }
fn parse_report_descriptor(desc:&[u8],usage_page:u16,usage:u16)->Result<Collection,String>{
 let mut i=0;let mut g=Globals::default();let mut stack=Vec::new();let mut reports:[BTreeMap<u8,usize>;3]=Default::default();
 while i<desc.len(){let p=desc[i];i+=1;if p==0xfe {if i+2>desc.len(){return Err("truncated long item".into())} let n=desc[i] as usize;i+=2;if i+n>desc.len(){return Err("truncated long data".into())}i+=n;continue}
 let n=match p&3 {3=>4,x=>x as usize};if i+n>desc.len(){return Err("truncated item".into())}
 let mut v=0u32;for j in 0..n{v|=(desc[i+j] as u32)<<(j*8)}i+=n;
 let typ=(p>>2)&3;let tag=p>>4;
 match (typ,tag){(1,7)=>g.size=v as usize,(1,8)=>{g.id=u8::try_from(v).map_err(|_|"invalid report id")?;if g.id==0{return Err("invalid report id zero".into())}},(1,9)=>g.count=v as usize,(1,10)=>stack.push(g),(1,11)=>g=stack.pop().ok_or("report stack underflow")?,
 (0,8)|(0,9)|(0,11)=>{let k=match tag{8=>0,9=>1,_=>2};let bits=g.size.checked_mul(g.count).ok_or("size overflow")?;let e=reports[k].entry(g.id).or_default();*e=e.checked_add(bits).ok_or("size overflow")?;if *e>32768{return Err("oversized report".into())}},_=>{}}
 }
 let conv=|m:&BTreeMap<u8,usize>| m.iter().map(|(&report_id,&bits)|Report{report_id,bytes:(bits+7)/8}).collect();
 Ok(Collection{usage_page,usage,input_reports:conv(&reports[0]),output_reports:conv(&reports[1]),feature_reports:conv(&reports[2])})
}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(rename_all="camelCase")]
struct Filter { vendor_id:Option<u16>,product_id:Option<u16>,usage_page:Option<u16>,usage:Option<u16> }
fn matches(f:&Filter,p:&Permission)->bool {
 // Never expose arbitrary keyboard, mouse or FIDO interfaces. Require exact VID + PID from the trusted site.
 p.usage_page>=0xff00 && f.vendor_id==Some(p.vendor_id) && f.product_id==Some(p.product_id)
 && f.usage_page.map_or(true,|v| v==p.usage_page) && f.usage.map_or(true,|v|v==p.usage)
}
fn permission(info:&DeviceInfo)->Permission {Permission{vendor_id:info.vendor_id(),product_id:info.product_id(),usage_page:info.usage_page(),usage:info.usage(),serial:info.serial_number().unwrap_or("").to_string()}}
fn id_for(info:&DeviceInfo)->String {let mut h=std::collections::hash_map::DefaultHasher::new();info.path().to_bytes().hash(&mut h);format!("{:016x}",h.finish())}
fn atomic_json(path:&Path,v:&impl Serialize){if let Ok(s)=serde_json::to_string_pretty(v){let _=std::fs::write(path,s);}}
fn send(proxy:&EventLoopProxy<AppEvent>,v:Value){let _=proxy.send_event(AppEvent::Hid(v));}
fn reply(proxy:&EventLoopProxy<AppEvent>,msg:&Value,result:Result<Value,String>){let mut r=json!({"kind":"reply","session":msg["session"],"id":msg["id"]});match result{Ok(v)=>r["value"]=v,Err(e)=>r["error"]=json!(e)}send(proxy,r)}
fn error<E:std::fmt::Display>(e:E)->String{e.to_string()}
fn list_devices(entries:&HashMap<String,Entry>,f:impl Fn(&Entry)->bool)->Vec<Device>{let mut a:Vec<_>=entries.values().filter(|e|f(e)).map(|e|e.device.clone()).collect();a.sort_by_key(|d|(!d.config,d.vendor_id,d.product_id,d.id.clone()));a}
fn read_descriptor(info:&DeviceInfo,api:&HidApi)->Result<Collection,String>{
 let d=info.open_device(api).map_err(error)?;let mut buf=[0u8;4096];let n=d.get_report_descriptor(&mut buf).map_err(error)?;parse_report_descriptor(&buf[..n],info.usage_page(),info.usage())
}
fn enumerate(api:&mut HidApi,entries:&mut HashMap<String,Entry>,filters:&[Filter],permitted:&HashSet<Permission>)->Result<(),String>{
 api.refresh_devices().map_err(error)?;
 let infos:Vec<_>=api.device_list().filter(|i|{let p=permission(i);p.usage_page>=0xff00&&(permitted.contains(&p)||filters.iter().any(|f|matches(f,&p)))}).cloned().collect();
 let live:HashSet<_>=infos.iter().map(id_for).collect();entries.retain(|id,_|live.contains(id));
 for info in infos {let id=id_for(&info);if entries.contains_key(&id){continue}let p=permission(&info);
 if let Ok(c)=read_descriptor(&info,api){if c.input_reports.is_empty()&&c.output_reports.is_empty()&&c.feature_reports.is_empty(){continue}
 let device=Device{id:id.clone(),vendor_id:p.vendor_id,product_id:p.product_id,product_name:info.product_string().unwrap_or("Scyrox HID").to_owned(),serial_number:p.serial.clone(),config:c.config(),collections:vec![c]};
 entries.insert(id,Entry{info,permission:p,device});}
 }
 Ok(())
}
fn load_legacy(path:&Path)->Vec<Filter>{
 let saved=path.with_file_name("imported-legacy-permissions.json");
 if let Ok(s)=std::fs::read_to_string(&saved){return serde_json::from_str(&s).unwrap_or_default()}
 if path.exists() || std::env::var_os("SCYROX_HUB_TEST_PROFILE").is_some(){return Vec::new()}
 let Some(roaming)=std::env::var_os("APPDATA")else{return Vec::new()};
 let source=PathBuf::from(roaming).join("scyrox-hub").join("permitted-devices.json");
 let rows:Vec<Value>=std::fs::read_to_string(source).ok().and_then(|s|serde_json::from_str(&s).ok()).unwrap_or_default();
 let pairs:Vec<Filter>=rows.iter().filter(|v|v["name"].as_str().is_some_and(|s|s.to_ascii_lowercase().contains("scyrox"))).filter_map(|v|Some(Filter{vendor_id:Some(u16::try_from(v["vendorId"].as_u64()?).ok()?),product_id:Some(u16::try_from(v["productId"].as_u64()?).ok()?),usage_page:Some(0xff02),usage:None})).collect();
 atomic_json(&saved,&pairs);pairs
}
fn scan(api:&mut HidApi,entries:&mut HashMap<String,Entry>,filters:&[Filter],permitted:&mut HashSet<Permission>,legacy:&[Filter],path:&Path)->Result<(),String>{
 let mut all=filters.to_vec();all.extend_from_slice(legacy);enumerate(api,entries,&all,permitted)?;
 let mut changed=false;
 for e in entries.values(){if e.device.config&&e.permission.usage_page==0xff02&&legacy.iter().any(|f|matches(f,&e.permission)){changed|=permitted.insert(e.permission.clone());}}
 if changed{atomic_json(path,&permitted.iter().cloned().collect::<Vec<_>>())}
 Ok(())
}
pub fn start(path:PathBuf,proxy:EventLoopProxy<AppEvent>)->Sender<Value>{
 let (tx,rx)=mpsc::channel();thread::spawn(move||worker(path,proxy,rx));tx
}
fn worker(path:PathBuf,proxy:EventLoopProxy<AppEvent>,rx:Receiver<Value>){
 let mut legacy=load_legacy(&path);
 let mut permissions:HashSet<Permission>=std::fs::read_to_string(&path).ok().and_then(|s|serde_json::from_str::<Vec<Permission>>(&s).ok()).unwrap_or_default().into_iter().filter(|p|p.usage_page>=0xff00).collect();
 let mut api=HidApi::new().ok();let mut entries:HashMap<String,Entry>=HashMap::new();let mut opened:HashMap<String,HidDevice>=HashMap::new();
 let mut filters:Vec<Filter>=Vec::new();let mut excluded:Vec<Filter>=Vec::new();let mut last_scan=Instant::now()-Duration::from_secs(2);let mut session=String::new();let mut visible:HashMap<String,Device>=HashMap::new();
 loop {
   let msg=match rx.recv_timeout(Duration::from_millis(if opened.is_empty(){100}else{8})){Ok(v)=>Some(v),Err(mpsc::RecvTimeoutError::Timeout)=>None,Err(_)=>break};
   if let Some(msg)=msg{
    let op=msg["op"].as_str().unwrap_or("");let current=msg["session"].as_str().unwrap_or("");
    if op=="shutdown"{break}
    if op=="reset"{opened.clear();legacy.clear();atomic_json(&path.with_file_name("imported-legacy-permissions.json"),&legacy);permissions.clear();filters.clear();excluded.clear();visible.clear();entries.clear();atomic_json(&path,&Vec::<Permission>::new());continue}
    if current.is_empty()||current.len()>100{continue}
    if current!=session {opened.clear();filters.clear();excluded.clear();visible.clear();session=current.to_owned();}
    let result=(||->Result<Value,String>{
      if api.is_none(){api=HidApi::new().ok()}let api=api.as_mut().ok_or("Windows HID unavailable")?;
      let id=msg["device"].as_str().unwrap_or("").to_owned();
      match op {
       "list"|"get"=>{
        if op=="list"{let f:Vec<Filter>=serde_json::from_value(msg["filters"].clone()).map_err(error)?;if f.is_empty()||f.len()>256||f.iter().any(|x|x.vendor_id.is_none()||x.product_id.is_none()){return Err("Exact VID/PID filters required".into())}filters=f;
          excluded=serde_json::from_value(msg["exclusions"].clone()).unwrap_or_default();
        }
        scan(api,&mut entries,&filters,&mut permissions,&legacy,&path)?;
        let devices=list_devices(&entries,|e|if op=="get"{permissions.contains(&e.permission)}else{filters.iter().any(|f|matches(f,&e.permission))&&!excluded.iter().any(|f|matches(f,&e.permission))});
        if op=="get"{for d in &devices{visible.insert(d.id.clone(),d.clone());}}
        Ok(json!(devices))
       }
       "select"=>{
         let e=entries.get(&id).ok_or("Device disconnected")?;
         if !filters.iter().any(|f|matches(f,&e.permission))||excluded.iter().any(|f|matches(f,&e.permission)){return Err("Device not in current request".into())}
         permissions.insert(e.permission.clone());visible.insert(id.clone(),e.device.clone());atomic_json(&path,&permissions.iter().cloned().collect::<Vec<_>>());
         Ok(json!(e.device))
       }
       "cancel"=>{filters.clear();excluded.clear();Ok(Value::Null)}
       "open"=>{
        let e=entries.get(&id).filter(|e|permissions.contains(&e.permission)).ok_or("No device permission")?;
        if !opened.contains_key(&id){opened.insert(id,e.info.open_device(api).map_err(error)?);}
        Ok(Value::Null)
       }
       "close"=>{opened.remove(&id);Ok(Value::Null)}
       "forget"=>{if let Some(e)=entries.get(&id){permissions.remove(&e.permission);legacy.retain(|f|!matches(f,&e.permission));atomic_json(&path.with_file_name("imported-legacy-permissions.json"),&legacy);}visible.remove(&id);opened.remove(&id);atomic_json(&path,&permissions.iter().cloned().collect::<Vec<_>>());Ok(Value::Null)}
       "report"|"feature"|"receiveFeature"=>{
        let e=entries.get(&id).filter(|e|permissions.contains(&e.permission)).ok_or("No device permission")?;
        let hid=opened.get(&id).ok_or("Device not open")?;
        let rid=u8::try_from(msg["reportId"].as_u64().ok_or("Missing report ID")?).map_err(error)?;
        let c=&e.device.collections[0];let allowed=if op=="report"{&c.output_reports}else{&c.feature_reports};
        let spec=allowed.iter().find(|r|r.report_id==rid).ok_or("Invalid report ID")?;
        if op=="receiveFeature"{let mut data=vec![0u8;spec.bytes+1];data[0]=rid;let n=hid.get_feature_report(&mut data).map_err(error)?;return Ok(json!(data[1..n.max(1).min(data.len())]));}
        let data:Vec<u8>=serde_json::from_value(msg["data"].clone()).map_err(error)?;
        if data.len()>spec.bytes||data.len()>4096{return Err("Invalid report length".into())}
        let mut buf=vec![0u8;spec.bytes+1];buf[0]=rid;buf[1..1+data.len()].copy_from_slice(&data);
        if op=="report"{hid.write(&buf).map_err(error)?;}else{hid.send_feature_report(&buf).map_err(error)?;}
        Ok(Value::Null)
       }
       _=>Err("Unknown HID operation".into())
      }
    })();
    reply(&proxy,&msg,result);
   }
   if last_scan.elapsed()>=Duration::from_millis(700){
    last_scan=Instant::now();if let Some(a)=api.as_mut(){let _=scan(a,&mut entries,&filters,&mut permissions,&legacy,&path);}
    let next:HashMap<_,_>=entries.iter().filter(|(_,e)|permissions.contains(&e.permission)).map(|(id,e)|(id.clone(),e.device.clone())).collect();
    for(id,d)in &visible{if !next.contains_key(id){opened.remove(id);send(&proxy,json!({"kind":"disconnect","session":session,"device":d}));}}
    for(id,d)in &next{if !visible.contains_key(id){send(&proxy,json!({"kind":"connect","session":session,"device":d}));}}
    visible=next;
   }
   let mut dead=Vec::new();
   for(id,hid) in &opened{
    let Some(e)=entries.get(id)else{dead.push(id.clone());continue};let c=&e.device.collections[0];let mut buf=[0u8;4097];
    for _ in 0..8{match hid.read_timeout(&mut buf,0){
     Ok(0)=>break,Ok(n)=>{let numbered=c.input_reports.iter().any(|r|r.report_id!=0);let rid=if numbered{buf[0]}else{0};let off=usize::from(numbered);if c.input_reports.iter().any(|r|r.report_id==rid)&&n>=off{send(&proxy,json!({"kind":"input","session":session,"device":id,"reportId":rid,"data":buf[off..n]}));}},
     Err(_)=>{dead.push(id.clone());break}
    }}
   }
   for id in dead{opened.remove(&id);if let Some(d)=visible.remove(&id){send(&proxy,json!({"kind":"disconnect","session":session,"device":d}));}}
 }
}
#[cfg(test)]mod tests{use super::*;#[test]fn config_report(){let d=[0x06,0x02,0xff,0x09,0x01,0xa1,0x01,0x85,0x08,0x75,0x08,0x95,0x10,0x81,0x02,0x91,0x02,0xc0];let c=parse_report_descriptor(&d,0xff02,1).unwrap();assert!(c.config());assert_eq!(c.output_reports[0].bytes,16);assert_eq!(c.input_reports[0].report_id,8);}
#[test]fn refuse_nonvendor(){let p=Permission{vendor_id:1,product_id:2,usage_page:1,usage:2,serial:"".into()};let f=Filter{vendor_id:Some(1),product_id:Some(2),usage_page:None,usage:None};assert!(!matches(&f,&p));let p=Permission{usage_page:0xff02,..p};assert!(matches(&f,&p));assert!(!matches(&Filter{product_id:None,..f},&p));}
#[test]fn malformed(){assert!(parse_report_descriptor(&[0x76,0x01],0xff02,1).is_err());}}

#[cfg(test)]mod hardware_test{
 use super::*;
 #[test]#[ignore]fn inspect_known_scyrox_only(){
  let api=HidApi::new().unwrap();let mut count=0;
  for i in api.device_list().filter(|i|i.vendor_id()==13652&&matches!(i.product_id(),62966|62967)&&i.usage_page()>=0xff00){
   match read_descriptor(i,&api){Ok(c)=>{println!("SCYROX {:04X}:{:04X} usage {:04X} config={} input={:?} output={:?} feature={:?}",i.vendor_id(),i.product_id(),i.usage_page(),c.config(),c.input_reports,c.output_reports,c.feature_reports);if c.config(){count+=1;}},Err(e)=>println!("SCYROX descriptor unavailable: {e}")}
  }
  println!("Read-only matching config interfaces: {count}; no reports written or input captured.");
 }
}