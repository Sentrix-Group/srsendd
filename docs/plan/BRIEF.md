srsendd overnight brief. I am asleep until morning. Work through this without waiting for me.

Setup
- Save this brief unchanged as docs/plan/BRIEF.md. Keep docs/plan/STATUS.md (done, next, open questions) and update it after every merged PR so work survives auto-compact.
- mkdir -p ~/design && unzip -o ~/srsendd-web-design.zip -d ~/design. The design reference is ~/design/srsendd-web-design (SPEC.md and four screens).
- Create branch develop from main. Every change goes on its own branch with a PR into develop; merge into develop only when all checks pass. Never merge into main. No tags, no release, no crates.io publish, no website deploy, no server changes.
- Use CARGO_BUILD_JOBS=4; other work runs on this machine.

Rules
- Never in any repo or output: keys, tokens, passwords. No AI attribution in commits.
- Measure claims before writing them. Docs and the website say only what works today; anything else carries a "soon" tag and cannot be clicked.
- Keep the CLI output format in docs/cli-output.md. Update CHANGELOG, docs and the privacy policy whenever behaviour changes.
- Stop and write the reason in STATUS.md if a change needs a server, a secret or a paid account; a test cannot pass honestly; there is a security doubt; a decision would be hard to undo; or less than 10 GB disk is free (df -h /).

Phase 0, audit and plan: read main; report build pipeline, protocol and ticket versioning, test gaps (mobile data behind CGNAT, Windows paths and names, files over 4 GB, thousands of small files, resume after a drop), the open issues (33 s wait, n0 fallback), and what the web app needs from the core. Write the plan in STATUS.md, then continue.

Phase 1, core and CLI:
1. Make the n0 relay fallback opt-in (for example --relay n0). By default use only our relays and direct paths.
2. Cut the 33 s wait: start a relay-only dial in parallel after a few seconds. Measure before and after in the half-blocked UDP test.
3. Add a protocol version to the ticket and handshake; a mismatch gives a clear "update srsendd" message.
4. Add flags to turn off local network discovery (mDNS) and router port mapping (UPnP, NAT-PMP, PCP).
5. Close the test gaps. Run the fuzz targets on a schedule in CI.

Phase 2, core for the browser: split crates/srsendd-core so it builds for wasm32 with iroh 1.7.0 and wasm-bindgen; add crates/srsendd-wasm. In a browser iroh is relay-only. Use n0's iroh-examples (browser-echo, browser-chat) as reference. Do not use threads or SharedArrayBuffer (GitHub Pages cannot send COOP/COEP). Report whether X25519MLKEM768 is still negotiated in the wasm build. Interop tests through a local relay: CLI to browser, browser to CLI, browser to browser.

Phase 3, web app, receive first, then send. Follow the design reference.
- Routes: landing stays at /. App at /app with tabs Send files, Store files (soon, disabled), Receive files, SSH (soon, disabled). Receive link /r#<ticket>.
- The ticket lives only in the URL fragment: read it, then remove it with history.replaceState. Never send it to a server or log.
- Receive: show the offer and write nothing until the user accepts (N and Y keys work). Saving:
  - Chrome and Edge, desktop and Android: showSaveFilePicker / showDirectoryPicker, streaming to disk.
  - Firefox and Safari including iPhone: stream into the origin private file system from a dedicated Worker using createSyncAccessHandle (older Safari has no createWritable), then offer the finished file through a download link and delete it from OPFS afterwards. Check navigator.storage.estimate() before accepting and refuse with a clear message if space is short.
  Verify BLAKE3 and show RECEIVED and VERIFIED like the CLI. Pixel-square progress bar with speed and time left.
- Send: choose or drop files, or send text. Show the /r# link with Copy and a QR code (library bundled). Tell the user to keep the tab open.
- Always show "Path: relay" in the browser. Propose a per-transfer size limit for browser transfers to protect relay bandwidth, with numbers.
- CSP stays strict. Add only what is needed and list why: 'wasm-unsafe-eval' for WebAssembly, worker-src 'self', connect-src for our relays' wss URLs (read the hostnames from the code). No console CSP errors in any browser. Self-host JetBrains Mono. No analytics, nothing loaded from other sites.
- UX: plain words, every error says what happened and what to do next, big tap targets, one-handed on a phone, drag and drop on desktop, keyboard and screen reader friendly, reduced motion respected. English and Indonesian.
- Playwright end-to-end tests in Chromium, Firefox and WebKit. Measure throughput and memory for a 1 GB transfer.

Phase 4, build only: a release workflow that runs only on manual dispatch: Linux x86_64 and aarch64 (static musl), macOS x86_64 and arm64, Windows x86_64, Android/Termux aarch64, SHA256SUMS, GitHub artifact attestations. Do not run a publishing release. README: install, a two-command example.

Phase 5, repo only: SECURITY.md, Open Graph and Twitter tags with a 1200x630 image, canonical and full hreflang URLs, sitemap.xml, robots.txt, favicon.ico, font preload to stop the layout shift. Privacy page updated for every behaviour change above.

Docs: a device matrix: what works today on Linux, macOS, Windows, Android/Termux, and in browsers including iPhone Safari; which paths are direct or local network and which go through the relay.

Morning report at the top of STATUS.md: what is done with evidence and PR links, what is not, measured speed for CLI direct, CLI relay and browser relay, and questions for me.

Later, not tonight: short codes with PAKE, Android app (Flutter with flutter_rust_bridge), iOS, Store files, SSH.
