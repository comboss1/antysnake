import { chromium } from 'playwright';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const id='acbda39e';
console.log('stop', await page.evaluate(async id=>await window.__TAURI_INTERNALS__.invoke('profiles_stop',{id}), id));
await page.waitForTimeout(1500);
console.log('start', await page.evaluate(async id=>{try{return await window.__TAURI_INTERNALS__.invoke('profiles_start',{id})}catch(e){return String(e)}}, id));
for (let i=0;i<8;i++){ await page.waitForTimeout(1000); console.log(i, await page.evaluate(async id=>{const l=await window.__TAURI_INTERNALS__.invoke('profiles_list');return l.find(p=>p.id===id).running}, id)); }
await browser.close();
