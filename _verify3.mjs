import { chromium } from 'playwright';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const out = {};
for (const [engine,name] of [['chrome','verify chrome'],['firefox','verify firefox'],['brave','verify brave']]) {
  const p = await page.evaluate(async ({engine,name})=>await window.__TAURI_INTERNALS__.invoke('profiles_create',{data:{name,engine}}), {engine,name});
  out[engine]=p.id;
  const r = await page.evaluate(async (id)=>{try{return await window.__TAURI_INTERNALS__.invoke('profiles_start',{id})}catch(e){return String(e)}}, p.id);
  console.log(engine, p.id, r);
  await page.waitForTimeout(1500);
}
await page.waitForTimeout(4000);
const list = await page.evaluate(async()=>await window.__TAURI_INTERNALS__.invoke('profiles_list'));
console.log('running', JSON.stringify(list.filter(p=>p.id in Object.values(out)).map(p=>[p.id,p.engine,p.running])));
const hist = await page.evaluate(async()=>await window.__TAURI_INTERNALS__.invoke('history_list'));
for (const h of hist.filter(h=>h.kind==='start'||h.kind==='start-fail').slice(-8)) console.log('HIST',h.kind,h.detail);
console.log('IDS', JSON.stringify(out));
await browser.close();
