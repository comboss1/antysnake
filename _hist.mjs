import { chromium } from 'playwright';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const hist = await page.evaluate(async()=>await window.__TAURI_INTERNALS__.invoke('history_list'));
for (const h of hist.slice(0,12)) console.log(h.kind,h.profileId,h.detail);
const notes=await page.evaluate(async()=>await window.__TAURI_INTERNALS__.invoke('notifications_list'));
for(const n of notes.slice(-6)) console.log('NOTE',n.level,n.title,n.detail.slice(0,300));
await browser.close();
