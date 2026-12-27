(() => {
  'use strict';
  if (window.top !== window || location.protocol !== 'https:' ||
      !['scyrox.net','www.scyrox.net','scyrox.com','www.scyrox.com'].includes(location.hostname)) return;
  const session = crypto.randomUUID(), pending = new Map(), devices = new Map();
  let seq = 0, picking = false, connectHandler = null, disconnectHandler = null;
  const command = (op, args = {}) => new Promise((resolve,reject) => {
    const id = ++seq;
    const timeout = setTimeout(()=> { pending.delete(id); reject(new DOMException('Native HID request timed out','TimeoutError')); },15000);
    pending.set(id,{resolve,reject,timeout});
    try { window.ipc.postMessage(JSON.stringify({op,id,session,...args})); }
    catch(e){clearTimeout(timeout);pending.delete(id);reject(e);}
  });
  const bytes = x => Array.from(new Uint8Array(x instanceof ArrayBuffer ? x : x.buffer, x.byteOffset || 0, x.byteLength));
  const dv = x => new DataView(Uint8Array.from(x || []).buffer);
  const event = (type,properties) => {const e=new Event(type);for(const [k,v] of Object.entries(properties))Object.defineProperty(e,k,{value:v,enumerable:true});return e;};
  class NativeHIDDevice extends EventTarget {
    constructor(d){super();this._id=d.id;this._opened=false;this.oninputreport=null;this.update(d);}
    update(d){this.vendorId=d.vendorId;this.productId=d.productId;this.productName=d.productName;this.collections=d.collections.map(c=>({...c,children:[],type:1,inputReports:c.inputReports.map(r=>({...r,items:[]})),outputReports:c.outputReports.map(r=>({...r,items:[]})),featureReports:c.featureReports.map(r=>({...r,items:[]}))}));}
    get opened(){return this._opened;}
    async open(){if(this._opened)throw new DOMException('Device already open','InvalidStateError');await command('open',{device:this._id});this._opened=true;}
    async close(){if(this._opened)await command('close',{device:this._id});this._opened=false;}
    async forget(){await command('forget',{device:this._id});this._opened=false;devices.delete(this._id);}
    async sendReport(reportId,data){if(!this._opened)throw new DOMException('Device not open','InvalidStateError');await command('report',{device:this._id,reportId,data:bytes(data)});}
    async sendFeatureReport(reportId,data){if(!this._opened)throw new DOMException('Device not open','InvalidStateError');await command('feature',{device:this._id,reportId,data:bytes(data)});}
    async receiveFeatureReport(reportId){if(!this._opened)throw new DOMException('Device not open','InvalidStateError');return dv(await command('receiveFeature',{device:this._id,reportId}));}
  }
  function getDevice(d){let device=devices.get(d.id);if(!device){device=new NativeHIDDevice(d);devices.set(d.id,device);}else device.update(d);return device;}
  const hex = n => '0x'+Number(n).toString(16).toUpperCase().padStart(4,'0');
  function choose(initial,options){return new Promise(async(resolve)=>{
    const shade=document.createElement('div');shade.style.cssText='all:initial;position:fixed;inset:0;z-index:2147483647;display:grid;place-items:center;background:rgba(0,0,0,.68);font-family:Segoe UI,system-ui,sans-serif;color:#f3f4f6';
    const panel=document.createElement('div');panel.style.cssText='box-sizing:border-box;width:min(460px,95vw);padding:20px;background:#111216;border:1px solid #2a2d3a;border-radius:14px;box-shadow:0 12px 70px #08080b;display:flex;flex-direction:column;gap:12px;font-size:13px';
    const title=document.createElement('div');title.textContent='Подключение устройства Scyrox';title.style.cssText='font-size:17px;font-weight:600';
    const subtitle=document.createElement('div');subtitle.textContent='Выбери мышь или 8K-приёмник для доступа по WebHID';subtitle.style.color='#8b90a0';
    const list=document.createElement('div');list.style.cssText='display:flex;flex-direction:column;gap:8px;min-height:150px;max-height:300px;overflow:auto';
    const footer=document.createElement('div');footer.style.cssText='display:flex;justify-content:flex-end;gap:8px';
    const button=(t,primary=false)=>{const b=document.createElement('button');b.textContent=t;b.style.cssText='border:1px solid #2a2d3a;border-radius:8px;padding:9px 16px;cursor:pointer;background:'+(primary?'#e5ff00;color:#0e0e11':'#191b22;color:#f3f4f6')+';font:600 13px Segoe UI';return b;};
    const cancel=button('Отмена'), ok=button('Подключить',true);footer.append(cancel,ok);panel.append(title,subtitle,list,footer);shade.append(panel);(document.body||document.documentElement).append(shade);
    let current=initial, selected=initial.length===1?initial[0].id:null, done=false,busy=false,timer, signature='';
    const render=()=>{if(!current.some(d=>d.id===selected))selected=current.length===1?current[0].id:null;
      const sig=JSON.stringify([current,selected]);if(sig===signature)return;signature=sig;list.replaceChildren();
      if(!current.length){const empty=document.createElement('div');empty.textContent='Совместимые устройства не найдены. Подключи USB-кабель мыши или 8K-донгл.';empty.style.cssText='border:1px dashed #2a2d3a;padding:25px;border-radius:10px;text-align:center;color:#8b90a0';list.append(empty);}
      for(const d of current){const card=button('',false);card.style.cssText+=';text-align:left;display:flex;flex-direction:column;gap:4px;padding:11px 13px;border-color:'+(selected===d.id?'#e5ff00':'#2a2d3a')+';background:'+(selected===d.id?'#30351e':'#191b22');
        const name=document.createElement('span');name.textContent=d.productName+(d.config?'  · Config HID':'');const sub=document.createElement('span');sub.textContent='VID '+hex(d.vendorId)+' · PID '+hex(d.productId)+(d.serialNumber?' · SN '+d.serialNumber:'');sub.style.cssText='color:#8b90a0;font-size:11px;font-family:Consolas';card.append(name,sub);card.onclick=()=>{selected=d.id;render();};card.ondblclick=()=>finish(d.id);list.append(card);}
      ok.disabled=!selected;ok.style.opacity=selected?'1':'.35';};
    const finish=id=>{if(done)return;done=true;clearInterval(timer);window.removeEventListener('keydown',key,true);shade.remove();resolve(id||null);};
    const key=e=>{if(e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();finish(null);}if(e.key==='Enter'&&selected){e.preventDefault();e.stopImmediatePropagation();finish(selected);}};
    cancel.onclick=()=>finish(null);ok.onclick=()=>finish(selected);window.addEventListener('keydown',key,true);render();timer=setInterval(async()=>{if(done||busy)return;busy=true;try{const next=await command('list',options);if(!done){current=next;render();}}catch(e){}finally{busy=false;}},850);
  });}
  class NativeHID extends EventTarget {
    get onconnect(){return connectHandler;}set onconnect(v){connectHandler=v;}
    get ondisconnect(){return disconnectHandler;}set ondisconnect(v){disconnectHandler=v;}
    async getDevices(){return (await command('get')).map(getDevice);}
    async requestDevice(options){if(picking)throw new DOMException('A device request is pending','InvalidStateError');picking=true;
      try{const req={filters:options?.filters||[],exclusions:options?.exclusionFilters||[]};const list=await command('list',req);
        // Original selects the sole expected config HID automatically. Ambiguous devices use the visible chooser.
        const ranked=list.filter(d=>d.config);const id=ranked.length===1&&list.every(d=>d.vendorId===ranked[0].vendorId&&d.productId===ranked[0].productId&&d.serialNumber===ranked[0].serialNumber)?ranked[0].id:await choose(list,req);
        if(!id){await command('cancel');return [];}return [getDevice(await command('select',{device:id}))];
      }finally{picking=false;}}
  }
  const hid = new NativeHID();
  Object.defineProperty(navigator,'hid',{value:hid,configurable:false,enumerable:true});
  Object.defineProperty(window,'__scyrox_receive',{value:msg=>{
    if(msg.session!==session)return;
    if(msg.kind==='reply'){const p=pending.get(msg.id);if(!p)return;pending.delete(msg.id);clearTimeout(p.timeout);msg.error?p.reject(new DOMException(msg.error,'NetworkError')):p.resolve(msg.value);return;}
    if(msg.kind==='input'){const d=devices.get(msg.device);if(d?._opened){const e=event('inputreport',{device:d,reportId:msg.reportId,data:dv(msg.data)});d.dispatchEvent(e);if(typeof d.oninputreport==='function')d.oninputreport.call(d,e);}return;}
    if(msg.kind==='connect'||msg.kind==='disconnect'){const d=getDevice(msg.device);if(msg.kind==='disconnect')d._opened=false;const e=event(msg.kind,{device:d});hid.dispatchEvent(e);const fn=msg.kind==='connect'?connectHandler:disconnectHandler;if(typeof fn==='function')fn.call(hid,e);}
  },configurable:false});
  window.addEventListener('keydown',e=>{let action=null;
   if(e.key==='F11')action='fullscreen';else if(e.key==='F12')action='devtools';
   else if(e.ctrlKey&&!e.altKey&&!e.metaKey){if(e.key==='='||e.key==='+')action='zoomIn';else if(e.key==='-')action='zoomOut';else if(e.key==='0')action='zoomReset';else if(e.key.toLowerCase()==='r')action=e.shiftKey?'hardReload':'reload';else if(e.shiftKey&&e.key.toLowerCase()==='d')action='resetHid';}
   if(action){e.preventDefault();e.stopImmediatePropagation();window.ipc.postMessage(JSON.stringify({op:'window',action,session}));}
  },true);
  window.ipc.postMessage(JSON.stringify({op:'ready',session,webhid:typeof navigator.hid.requestDevice==='function'}));

  // Loading UI is independent of the site's Vue root, so a slow remote script never leaves a blank window.
  let loadOverlay=null, loaded=false, started=Date.now();
  function loadingTick(){
    if(loaded)return;
    const root=document.querySelector('#app');
    const nodes=root?.querySelectorAll('*').length||0;
    if(nodes>0 && (document.title.includes('Scyrox')||nodes>20)){
      loaded=true;loadOverlay?.remove();clearInterval(loadTimer);
      window.ipc.postMessage(JSON.stringify({op:'appReady',session,nodes,title:document.title}));return;
    }
    if(!document.documentElement)return;
    if(!loadOverlay){
      loadOverlay=document.createElement('div');loadOverlay.id='scyrox-rust-loading';
      loadOverlay.style.cssText='all:initial;position:fixed;inset:0;z-index:2147483646;display:grid;place-items:center;background:#111216;font:15px Segoe UI,system-ui;color:#f3f4f6';
      const box=document.createElement('div');box.style.cssText='text-align:center;max-width:420px;padding:25px';
      const mark=document.createElement('div');mark.textContent='SCYROX';mark.style.cssText='font-size:30px;font-weight:800;letter-spacing:5px;color:#e5ff00;margin-bottom:20px';
      const status=document.createElement('div');status.id='scyrox-load-status';status.textContent='Загрузка интерфейса…';status.style.cssText='margin-bottom:16px;color:#d0d2d7';
      const detail=document.createElement('div');detail.textContent='Подключение к scyrox.net';detail.style.cssText='font-size:12px;color:#8b90a0';
      const retry=document.createElement('button');retry.id='scyrox-load-retry';retry.textContent='Повторить';retry.style.cssText='display:none;margin:18px auto 0;padding:9px 20px;background:#e5ff00;color:#111;border:0;border-radius:7px;cursor:pointer;font-weight:600';retry.onclick=()=>window.ipc.postMessage(JSON.stringify({op:'window',action:'hardReload',session}));
      box.append(mark,status,detail,retry);loadOverlay.append(box);document.documentElement.append(loadOverlay);
    }
    if(Date.now()-started>22000){const t=document.getElementById('scyrox-load-status');if(t)t.textContent='Сайт загружается дольше обычного';const b=document.getElementById('scyrox-load-retry');if(b)b.style.display='block';}
  }
  const loadTimer=typeof document!=='undefined'&&typeof document.querySelector==='function'?setInterval(loadingTick,250):null;
  if(typeof document!=='undefined'&&typeof document.querySelector==='function')loadingTick();
  window.addEventListener('error',e=>{if(e.message){window.ipc.postMessage(JSON.stringify({op:'pageError',session,message:String(e.message).slice(0,250)}));}},true);
  window.addEventListener('unhandledrejection',e=>{window.ipc.postMessage(JSON.stringify({op:'pageError',session,message:String(e.reason?.message||e.reason||'unhandled rejection').slice(0,250)}));});

})();