const vm=require('vm'),fs=require('fs'),assert=require('assert/strict'),crypto=require('crypto');
const source=fs.readFileSync(require('path').join(__dirname,'src','bridge.js'),'utf8');
const candidate={id:"test-config",vendorId:0x1234,productId:0x5678,productName:"Synthetic Mouse",serialNumber:"test",config:true,collections:[{usagePage:0xff02,usage:1,inputReports:[{reportId:8,bytes:16}],outputReports:[{reportId:8,bytes:16}],featureReports:[{reportId:6,bytes:16}]}]};
async function run(){
 const ctx={EventTarget,Event,DOMException,ArrayBuffer,Uint8Array,DataView,crypto,setTimeout,clearTimeout,setInterval,clearInterval,location:new URL("https://scyrox.net/"),navigator:{},console,addEventListener(){},removeEventListener(){}};
 ctx.window=ctx;ctx.top=ctx;let ready, calls=[];
 ctx.ipc={postMessage(raw){const m=JSON.parse(raw);calls.push(m);if(m.op==="ready"){ready=m;return;}let value=null;if(m.op==="list"||m.op==="get")value=[candidate];if(m.op==="select")value=candidate;if(m.op==="receiveFeature")value=[11,22];queueMicrotask(()=>ctx.__scyrox_receive({kind:"reply",session:m.session,id:m.id,value}));}};
 vm.createContext(ctx);vm.runInContext(source,ctx);assert(ready.webhid);
 const [d]=await ctx.navigator.hid.requestDevice({filters:[{vendorId:0x1234,productId:0x5678}]});assert.equal(d.productName,"Synthetic Mouse");assert.equal(d.opened,false);assert.equal(d.collections[0].outputReports[0].reportId,8);await d.open();assert(d.opened);
 await d.sendReport(8,Uint8Array.of(1,2,3));assert.deepEqual(calls.at(-1).data,[1,2,3]);await d.sendFeatureReport(6,Uint8Array.of(4,5));assert.equal(calls.at(-1).op,"feature");
 const feat=await d.receiveFeatureReport(6);assert.equal(feat.getUint8(1),22);
 let input; d.oninputreport=e=>input=e; ctx.__scyrox_receive({kind:"input",session:ready.session,device:d._id,reportId:8,data:[14,21]});assert.equal(input.reportId,8);assert.equal(input.data.getUint8(0),14);
 const [same]=await ctx.navigator.hid.getDevices();assert.equal(same,d);await d.close();assert.equal(d.opened,false);let blocked=false;try{await d.sendReport(8,Uint8Array.of(1));}catch(e){blocked=true;}assert(blocked);
 const untrusted={...ctx,navigator:{},location:new URL("https://evil.example/"),ipc:{postMessage(){throw Error("untrusted IPC");}}};untrusted.window=untrusted;untrusted.top=untrusted;vm.createContext(untrusted);vm.runInContext(source,untrusted);assert.equal(untrusted.navigator.hid,undefined);
 console.log('PASS: request/auto-selection, WebHID reports, feature read/write, input event, identity, close, origin guard (synthetic only)');
}
run().catch(e=>{console.error(e);process.exit(1);});