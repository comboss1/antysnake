# TODO

## Later / blocked
- **macOS port** — blocked until Mac hardware is available. Reuse the Unix `cfg` branches (process scan/kill/renice, PATH discovery, FreeRDP opener); replace WebView2 specifics, window controls/drag regions, DPAPI fallback with Keychain, mstsc with Microsoft Remote Desktop URL, no AUMID equivalent (dock grouping differs), `.app`/`.dmg` bundling, signing + notarisation. Do not ship until actually testable on a Mac.
- Publish flow: re-add remote, tag, verify the signed release + `latest.json`, then disconnect again.

## Engines
- **Linux**: managed recipes now pinned for all engines (tar.xz/zip, published or locally computed SHA-256), but the Linux target itself is unbuilt/unverified here — first task on a Linux box is `make check` plus one real provision/launch per engine.
- **macOS**: no managed recipes yet (system fallback); needs `.dmg`/`.pkg` handling and hashes.
- **Managed engines verified on Windows**: Brave, Chrome, Firefox, Chromium (headless render) and Camoufox (binary runs, version prints). Mullvad verified earlier incl. passkeys.
- **DRM**: CfT Chrome/Chromium ship no Widevine — the engines UI shows "no DRM"; Brave is the DRM-capable Chromium option.
- **Microsoft Edge removed**; stored profiles migrate to Chrome on load and are persisted. `msedge.exe` remains only in custom-executable family detection.
- Size/update policy for managed engines (keep-last-N versions, background update, optional per-profile pin).
- Full Chromium launch-parity so it isn't a vanilla fingerprint: done for UA/window/lang/DNT/WebRTC/AutomationControlled; still missing timezone injection and per-profile device-scale matching.
- Automated passkey/WebAuthn smoke test against the managed Mullvad build (headless profile + local page checking `PublicKeyCredential` / UVPAA).

## Platform polish
- MCP: token rests in plaintext `settings.json` (consider DPAPI); add streamable-HTTP session teardown if a client needs it.
- macOS: Keychain-backed RDP passwords, menu-bar/dock behaviour, notarisation pipeline.

## Housekeeping
- Delete the stray `untagged-*` draft release on GitHub.
- Re-run the leak sweep before every push (no local paths, noreply author, no environment files, no scratch scripts).
