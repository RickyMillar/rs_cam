import {spawn} from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os';
export async function open(url,w=1920,h=1080,port=9400+Math.floor(Math.random()*400)){
  const dir=fs.mkdtempSync(os.tmpdir()+'/lead-');
  const p=spawn('google-chrome',['--headless=new',`--remote-debugging-port=${port}`,`--user-data-dir=${dir}`,'--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-first-run',`--window-size=${w},${h}`,'about:blank'],{stdio:'ignore'});
  let t; for(let i=0;i<60;i++){try{t=(await(await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==='page');if(t)break}catch{} await new Promise(r=>setTimeout(r,150))}
  const ws=new WebSocket(t.webSocketDebuggerUrl); await new Promise(r=>ws.onopen=r);
  let n=0;const m=new Map(),errs=[];
  ws.onmessage=e=>{const d=JSON.parse(e.data);if(d.id){m.get(d.id)?.(d);m.delete(d.id)}else if(d.method==='Runtime.exceptionThrown')errs.push(d.params.exceptionDetails.exception?.description||d.params.exceptionDetails.text);else if(d.method==='Runtime.consoleAPICalled'&&d.params.type==='error')errs.push(d.params.args.map(a=>a.value).join(' '))};
  const S=(method,params={})=>new Promise(r=>{const id=++n;m.set(id,r);ws.send(JSON.stringify({id,method,params}))});
  await S('Runtime.enable');await S('Page.enable');await S('Emulation.setDeviceMetricsOverride',{width:w,height:h,deviceScaleFactor:1,mobile:false});
  await S('Page.navigate',{url}); const sleep=x=>new Promise(r=>setTimeout(r,x)); await sleep(2500);
  const ev=async e=>{const r=await S('Runtime.evaluate',{expression:e,returnByValue:true,awaitPromise:true});return r.result.exceptionDetails?'ERR '+r.result.exceptionDetails.exception?.description:r.result.result.value};
  const mouse=(type,x,y,o={})=>S('Input.dispatchMouseEvent',{type,x,y,button:'none',...o});
  const api={S,ev,sleep,errs,mouse,
    shot:async f=>{const r=await S('Page.captureScreenshot',{format:'png'});fs.writeFileSync(f,Buffer.from(r.result.data,'base64'))},
    at:async(text,sel='button,[role=button],[role=tab],a,summary,label,[data-act],[tabindex]')=>ev(`(()=>{const q=${JSON.stringify(text)};const c=[...document.querySelectorAll(${JSON.stringify(sel)})].filter(e=>{const r=e.getBoundingClientRect();return r.width&&r.height&&getComputedStyle(e).visibility!=='hidden'});const t=e=>(e.innerText||e.getAttribute('aria-label')||e.title||'').trim();const e=c.find(e=>t(e)===q)||c.find(e=>t(e).startsWith(q))||c.find(e=>t(e).includes(q));if(!e)return null;e.scrollIntoView({block:'nearest'});const r=e.getBoundingClientRect();return[r.x+r.width/2,r.y+r.height/2]})()`),
    click:async(x,y,c=1)=>{await mouse('mouseMoved',x,y);for(let i=1;i<=c;i++){await mouse('mousePressed',x,y,{button:'left',buttons:1,clickCount:i});await mouse('mouseReleased',x,y,{button:'left',clickCount:i})}await sleep(350)},
    press:async(t,sel)=>{const p=await api.at(t,sel);if(!p){console.log('NOT FOUND',t);return false}await api.click(...p);return p},
    type:async s=>{for(const c of s)await S('Input.insertText',{text:c})},
    key:async(key,code=key,vk=0,mod=0)=>{await S('Input.dispatchKeyEvent',{type:key.length===1&&!mod?'keyDown':'rawKeyDown',key,code,windowsVirtualKeyCode:vk,modifiers:mod,...(key.length===1&&!mod?{text:key}:{})});await S('Input.dispatchKeyEvent',{type:'keyUp',key,code,windowsVirtualKeyCode:vk,modifiers:mod});await sleep(200)},
    close:()=>{ws.close();p.kill();setTimeout(()=>{try{fs.rmSync(dir,{recursive:true,force:true})}catch{}},400)}};
  return api}
export const R3='file:///home/ricky/personal_repos/rs_cam/planning/web_ui_design_2026-12-22/r3.html';
