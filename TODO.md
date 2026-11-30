# TODO

## Later / blocked
- **macOS port** — blocked until Mac hardware is available. Reuse the Unix `cfg` branches (process scan/kill/renice, PATH discovery, FreeRDP opener); replace WebView2 specifics, window controls/drag regions, DPAPI fallback with Keychain, mstsc with Microsoft Remote Desktop URL, no AUMID equivalent (dock grouping differs), `.app`/`.dmg` bundling, signing + notarisation. Do not ship until actually testable on a Mac.
- Publish flow: re-add remote, tag, let the release workflow build; then disconnect again.

## Engines
- **Linux managed Mullvad archive** — launch currently always provisions the Windows archive; add the Linux tarball (and macOS .dmg) with their signed checksums, or fall back to the system build with a warning on non-Windows until then.

- Managed builds for every engine, not just Mullvad: pinned Chromium/Chrome for Testing/Edge/Brave/Camoufox archives, SHA-256 pinning, safe extraction, version cache, concurrency guard, rollback/update channel. Drop system discovery once each engine is managed; keep "custom exe" as the escape hatch.
- Size/update policy for managed engines (keep-last-N versions, background update, explicit pin per profile optional).
- Codecs/DRM check per managed Chromium build (Widevine/H.264) before making it default.
- Full Chromium launch-parity so it isn't a vanilla fingerprint: per-profile `--user-agent`, `--window-size`, `--lang`, device scale factor matched to the spoofed screen, `--disable-blink-features=AutomationControlled`, no `--enable-automation`, WebRTC off, persistent profile per identity.

## Platform polish
- AUMID/launch path without any shell invocation (in-process ShellExecuteEx + precomputed per-profile shortcut). Track by PID set, not the launcher handle.
- Launch warning: only when watchdog is fresh and actually reports drift/leak; never when the integration is off.
- Auto-update for the app (Tauri updater) and signed builds.
- Add an automated passkey/WebAuthn smoke test against the managed build (headless profile + local page checking `PublicKeyCredential` and `isUserVerifyingPlatformAuthenticatorAvailable`).
- macOS: Keychain-backed RDP passwords, menu-bar/dock behaviour, notarisation pipeline.

## Housekeeping
- Keep the release workflow draft→publish review; delete stray `untagged-*` draft on GitHub.
- Re-run the leak sweep before every push (no local paths, noreply author, no environment files).
