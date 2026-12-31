<div align="center">

<img src="src/assets/logo.png" width="120" alt="AntySnake" />

# AntySnake

**Local multi-account browser orchestration.**
Profiles, engines and exits — one window, nothing in the cloud.

<br />

![windows](https://img.shields.io/badge/windows-10%20%7C%2011-0d0d0d?style=flat-square&logo=windows11&logoColor=white)
![tauri](https://img.shields.io/badge/tauri-2-0d0d0d?style=flat-square&logo=tauri&logoColor=24c8d8)
![rust](https://img.shields.io/badge/rust-stable-0d0d0d?style=flat-square&logo=rust&logoColor=white)
![react](https://img.shields.io/badge/react-19-0d0d0d?style=flat-square&logo=react&logoColor=61dafb)
![license](https://img.shields.io/badge/license-AGPL--3.0-0d0d0d?style=flat-square&logo=gnu&logoColor=white)

<br />

`offline` · `no telemetry` · `no account` · `portable`

</div>

---

AntySnake runs isolated browser profiles as real, separate browsers — a different engine, fingerprint knobs, extensions, libraries and exit per profile, all stored locally. It is a launcher, not a hosted browser: profiles open in the actual browser binaries you already have, so what pages see is a real engine and a real machine, not a wrapped webview.

<br />

<table>
<tr><td width="50%" valign="top">

### Profiles

- One OS-style identity per profile: UA, screen, timezone, language, hardware profile
- Canvas, WebGL, WebGPU, client-rect and audio modes: `noise`, `real`, `off`
- WebRTC modes: `auto`, `disable`, `disable_udp`
- Per-profile proxy with provider change-IP support
- Notes, tags, folders, statuses, trash and archive import/export
- Optional AES-256-GCM encryption of the whole profile store

</td><td width="50%" valign="top">

### Operations

- Bulk create, bulk edit, mass launch and stop
- Per-profile and global RAM / CPU / bandwidth caps
- Cookie and localStorage export/import
- Local MCP server for external clients (Settings → MCP; bearer token, loopback only)
- Template capture for repeatable setups
- History of every launch, check and change
- Remote/RDP helper for boxes without a local browser

</td></tr>
<tr><td valign="top">

### Exit watchdog

The VPN side is opt-in and passive by design.

- Provider is **off** until you pick Mullvad (relay pin + repair) or Generic (check only)
- With a provider on, the default is an exit **check**, nothing else
- Two separate, independent repair toggles: re-pin the Mullvad relay, re-pin proxies
- 5-minute cooldown, relay re-pins wait until no profile runs

</td><td valign="top">

### Engines

- Mullvad Browser, Camoufox, Chrome, Chromium, Brave and Firefox (app-owned, pinned builds)
- Any custom Chromium/Firefox-compatible binary
- Chromium-family profiles start through their own proxy switch
- Firefox-family profiles receive a generated `user.js`

</td></tr>
</table>

---

<div align="center">

### Install

Grab the installer or the portable zip from **[Releases](https://github.com/comboss1/antysnake/releases)**.

The zip needs no installer — unpack, keep the folder, run the exe.

Offline engine packs are attached to every release for networks that block browser downloads (Settings → Engines → Import offline pack).

<sub>Windows 10/11 · x64 · browsers are self-provisioned per engine</sub>

</div>

<br />

<details>
<summary><b>Build from source</b></summary>

<br />

Requires Node 22+ and Rust stable.

```bash
npm ci
npm run exe
```

Windows additionally needs the WebView2 runtime. On Linux use the Makefile (`make deps`, `make release`); the bundle lands in `src-tauri/target/release/bundle/` (`deb`/`AppImage`). `npm run app` starts the dev shell on the Vite server.

</details>

<details>
<summary><b>Stack</b></summary>

<br />

Rust · Tauri 2 · React 19 · TypeScript · Vite · Tailwind CSS · SQLite

Tauri embeds the built React bundle into the exe — no local web server at runtime.

</details>

<details>
<summary><b>Storage</b></summary>

<br />

Everything lives under `%APPDATA%\com.antysnake.app` (profiles, proxies, history, keys). Browser data sits in `profiledata/`. Nothing leaves the machine unless a profile visits a site or you add a proxy.

</details>

---

<div align="center">
<sub>AGPL-3.0 · see <a href="LICENSE">LICENSE</a></sub>
</div>
