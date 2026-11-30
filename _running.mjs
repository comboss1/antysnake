import { chromium } from 'playwright';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const list = await page.evaluate(async()=>await window.__TAURI_INTERNALS__.invoke('profiles_list'));
console.log(JSON.stringify(list.filter(p=>p.engine!=='mullvad').map(p=>[p.engine,p.name,p.running])));
await browser.close();
