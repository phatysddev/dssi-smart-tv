# AGENTS.md — AI Agent Development Guide

เอกสารนี้กำหนดบริบท สถาปัตยกรรม และกฎเหล็กสำหรับการพัฒนาโปรเจกต์ **DSSI Smart TV Launcher** เพื่อให้ AI Coding Agents ทำงานได้สอดคล้องกับความต้องการของระบบโดยไม่เกิดบั๊กด้าน Process Lifecycle, Window Focus, Mobile Remote Routing, Security หรือ UX บนโหมดทีวี

ก่อนเริ่มเขียนโค้ดหรือแก้ไขฟีเจอร์ใดๆ **ให้อ่านเอกสารต้นฉบับที่ [`docs/REQUIREMENT.md`](docs/REQUIREMENT.md) และต้นแบบ UI ใน [`docs/prototype/`](docs/prototype/) เสมอ**

---

## 1. Project Summary & Stack

- **เป้าหมาย:** แอปพลิเคชัน Smart TV Launcher (Big Picture Mode / 10-foot UI) บน Ubuntu Linux (พร้อมรองรับ macOS Apple Silicon) สำหรับเปิดใช้งาน YouTube TV, Netflix และ DSSI Music Jukebox แบบเต็มจอเสมือนสมาร์ททีวี พร้อมระบบ **สแกน QR Code ใช้สมาร์ทโฟนเป็นรีโมท (Mobile Web Remote)** ผ่านวง Wi-Fi / LAN เดียวกัน
- **Frontend:** **Lit** (`LitElement` + Reactive Controllers) + **TypeScript** + **Vite** (และหน้าเว็บ Mobile Remote แบบ Self-contained HTML/CSS/JS เสิร์ฟจาก Rust)
- **Backend:** **Tauri v2** + **Rust** (รวม Embedded Local HTTP + WebSocket Server ผ่าน `axum` + `tokio`)
- **Target OS:** Ubuntu Linux เป็นหลัก (`google-chrome-stable` + optional `brave-browser`, PipeWire `wpctl` / fallback `pactl`, NetworkManager `nmcli`, BlueZ `bluetoothctl` + `rfkill`, `systemd-inhibit`, `libxdo`/`xdotool`) และรองรับ macOS Apple Silicon (`aarch64-apple-darwin` ด้วย `osascript`, CoreGraphics FFI, `caffeinate`, `SwitchAudioSource`)

---

## 2. Modular Clean Architecture

ให้ยึดโครงสร้างโมดูลตามหน้าที่ (Single Responsibility) ดังนี้:

```text
dssi-smart-tv/
├── .env.example                    # แม่แบบตัวแปรคอนฟิก Backend (DSSI_*) และ Frontend (VITE_*)
├── .gitignore                      # ป้องกันการ commit .env, คีย์/ใบรับรอง และ chrome-profile/
├── docs/
│   ├── REQUIREMENT.md              # Source of Truth ของ SRS, IPC & WebSocket Contract
│   └── prototype/
│       ├── index.html              # ต้นแบบ UI หน้าจอ TV Launcher + แผ่น QR Code จับคู่รีโมท
│       └── remote.html             # ต้นแบบ UI หน้าเว็บรีโมทบนสมาร์ทโฟน (Mobile Web Remote)
├── index.html                      # Entry HTML ของ Tauri Main WebView
├── overlay.html                    # Entry HTML ของ Tauri Transparent Overlay WebView (`label: "overlay"`)
├── package.json                    # Vite + Lit + @tauri-apps/api scripts & deps
├── tsconfig.json                   # TypeScript config (เปิด experimentalDecorators สำหรับ Lit)
├── vite.config.ts                  # Vite multi-page config สำหรับ Tauri v2 (`index.html` + `overlay.html`)
├── src/
│   ├── main.ts                     # Entry point โหลด global CSS และ root Lit component (`tv-app`)
│   ├── overlay-main.ts             # Entry point สำหรับหน้าต่างโปร่งใส (`tv-overlay`)
│   ├── vite-env.d.ts               # Type definitions สำหรับ import.meta.env.VITE_*
│   ├── config/
│   │   └── env.ts                  # Typed reader สำหรับ VITE_* พร้อมค่า default ที่ปลอดภัย
│   ├── types/
│   │   └── index.ts                # รวม Interfaces และ Strict Union Types ทั้งหมด
│   ├── services/
│   │   └── ipc.ts                  # Typed wrapper สำหรับ Tauri invoke() และ listen()
│   ├── controllers/
│   │   ├── cursor-idle-controller.ts   # Lit Reactive Controller ซ่อนเคอร์เซอร์อัตโนมัติ
│   │   └── spatial-nav-controller.ts   # Lit Reactive Controller จัดการ 2D Focus Grid & Shortcuts
│   ├── styles/
│   │   ├── tokens.css              # Design tokens (:root CSS custom properties)
│   │   ├── global.css              # Global reset, viewport layout และ cursor auto-hide
│   │   ├── overlay.css             # Transparent reset สำหรับหน้าต่าง overlay
│   │   └── shared.ts               # Shared Shadow DOM reset (`shadowResetStyles`)
│   └── components/
│       ├── icons.ts                # Crisp Monochrome SVG Icons (`stroke-width: 1.8`, Zero Emoji)
│       ├── tv-app.ts               # Root shell เชื่อม Controllers, IPC และ render overlays/fullscreen settings
│       ├── tv-overlay.ts           # Root shell ของหน้าต่างโปร่งใส (`osd-hud` + slide-over `settings-view`)
│       ├── osd-hud.ts              # Passive OSD HUD Pill มุมขวาบน (ไม่แย่ง Focus)
│       ├── settings-view.ts        # Dual-Mode System Settings (Full-Screen 2-column & Slide-Over Overlay)
│       ├── status-bar.ts           # ปุ่ม Remote QR, สถานะเสียง/Audio Sink, ปุ่ม Settings, ปุ่ม Exit, นาฬิกา
│       ├── app-card.ts             # การ์ดแอปขนาดใหญ่ (YouTube, Netflix, DSSI Music, Games) พร้อม Focus/Loading states
│       ├── game-hub.ts             # หน้ารายการเกม, QR Lobby จับคู่จอย P1/P2 และ Sandboxed Game Host iframe
│       ├── remote-sheet.ts         # แผ่นแสดง QR Code (sandboxed <img data:image/svg+xml>)
│       ├── audio-sheet.ts          # แผ่นปรับเสียง Mute และสลับช่องสัญญาณออก
│       ├── exit-dialog.ts          # กล่องยืนยันออกจากโหมดทีวี
│       └── toast-banner.ts         # แถบแจ้งเตือนสถานะ/ข้อผิดพลาด
└── src-tauri/
    ├── Cargo.toml                  # Rust dependencies (tauri v2 + macos-private-api, global-shortcut, axum, tokio, qrcode, rand)
    ├── tauri.conf.json             # Windows `main` + `overlay` (transparent, alwaysOnTop, focus: false), strict CSP, bundle targets
    ├── capabilities/
    │   └── default.json            # Least-privilege permissions (`main`, `overlay`: allow-listen/unlisten, set-cursor-visible)
    └── src/
        ├── main.rs                 # Minimal binary entry point
        ├── lib.rs                  # App Builder, config/state registration, global shortcuts & cleanup hooks
        ├── error.rs                # Unified `AppError` / `AppResult<T>` (ข้อความ IPC ปลอดภัยไม่หลุด path/trace)
        ├── config/
        │   └── mod.rs              # โหลดและ validate `DSSI_*` env vars + ศูนย์รวมค่าคงที่ทั้งหมด
        ├── commands/
        │   ├── mod.rs
        │   ├── app_commands.rs     # launch_app, close_active_app, get_active_app
        │   ├── audio_commands.rs   # get_audio_status, set_volume/mute/sink, set_input_volume/mute/source
        │   ├── game_commands.rs    # list_games, start/get/end_game_session, game_pad_vibrate
        │   ├── network_commands.rs # get_wifi_status, set_wifi_enabled, connect_wifi, disconnect_wifi
        │   ├── bluetooth_commands.rs # get_bluetooth_status, set_bluetooth_power, scan/connect/disconnect
        │   ├── overlay_commands.rs # toggle_settings, close_overlay_settings
        │   ├── remote_commands.rs  # get_remote_info, regenerate_remote_token
        │   └── system_commands.rs  # quit_launcher & cleanup_all
        ├── launcher/
        │   ├── mod.rs              # State & lifecycle orchestration (`AppLauncher`)
        │   ├── chrome.rs           # Binary resolution, `0700` profile perms, kiosk flags, env sanitization
        │   ├── lock.rs             # `SingletonLock` validation & stale lock cleanup
        │   ├── music_service.rs    # DSSI Music Jukebox discovery, auto-start (`uvicorn`), `mpv` IPC pause/toggle & cleanup
        │   ├── netflix_nav.rs      # Loopback-only (`127.0.0.1`) CDP injector สำหรับ `https://*.netflix.com/*` และ `https://*.youtube.com/*`
        │   ├── spawner.rs          # Centralized process spawner (dedicated process-lifetime OS thread สำหรับ Linux `PR_SET_PDEATHSIG`)
        │   ├── window.rs           # Cross-platform fullscreen focus restoration
        │   └── assets/
        │       ├── netflix_spatial_nav.js   # สคริปต์ 2D Spatial Navigation, Modal Trap & Skip/Next สำหรับ Netflix
        │       └── youtube_keyboard_lang.js # สคริปต์จำกัดภาษาแป้นพิมพ์ค้นหาของ YouTube TV ให้เหลือเฉพาะไทยและอังกฤษ (`th` / `en`)
        ├── audio/
        │   ├── mod.rs              # Public API, strict `sink_id`/`source_id` whitelist validation & command runner
        │   ├── types.rs            # `AudioSink`, `AudioStatus` (Output + Input), `classify_sink_short`, `classify_source_short`
        │   ├── pipewire.rs         # Linux PipeWire (`wpctl`) runner & parser (Sinks + Sources)
        │   ├── pulseaudio.rs       # Linux PulseAudio (`pactl`) fallback runner & parser (Sinks + Sources)
        │   └── macos.rs            # macOS (`osascript` + `SwitchAudioSource`) runner & parser (Output + Input)
        ├── network/
        │   └── mod.rs              # Wi-Fi (`nmcli`) parser, SSID/password validation & zero-secret-logging runner
        ├── bluetooth/
        │   └── mod.rs              # Bluetooth (`bluetoothctl` + `rfkill`) parser & strict MAC address validator
        ├── overlay/
        │   └── mod.rs              # `OverlayManager`: non-focusing Passive OSD HUD, Dual-Mode Settings & Smart Remote Routing
        ├── inhibitor/
        │   └── mod.rs              # Sleep inhibition (`systemd-inhibit` / `caffeinate -d -i`)
        ├── game/
        │   ├── mod.rs              # `GameHub`: ห้องเกม, สล็อตผู้เล่น P1/P2, CSPRNG room token & input/vibrate routing
        │   ├── protocol.rs         # Typed `PadButton`, `PadClientMessage`, axis clamping & IPC payloads
        │   └── registry.rs         # สแกนและ validate `games/*/manifest.json` + safe loopback asset resolution
        └── remote/
            ├── mod.rs              # Public facade (`RemoteServer`, `RemoteBridge`, `TauriRemoteBridge`)
            ├── server.rs           # Axum HTTP + WebSocket server, security headers & graceful shutdown
            ├── tunnel.rs           # Managed Public Tunnel supervisor (`cloudflared` / `tailscale funnel`)
            ├── protocol.rs         # Strict typed serde enums (`NavKey`, `LaunchAppId`, `MouseButton`, `ClientMessage`) + clamping
            ├── auth.rs             # CSPRNG `OsRng` token, constant-time compare, Host/Origin validation (LAN + Public URL)
            ├── rate_limit.rs       # Per-IP HTTP 429 brute-force limiter & split discrete/pointer command throttles
            ├── qr.rs               # Offline SVG QR Code generator
            ├── input_router.rs     # Type-safe OS key & mouse synthesis (cached `libxdo`/`xdotool` / macOS `osascript` + CoreGraphics FFI)
            └── assets/
                └── remote_ui.html  # หน้าเว็บ Mobile Web Remote (D-Pad, Precision Cursor, Settings & Wi-Fi Password Input) แบบฝังในไบนารี (`include_str!`)
```

---

## 3. Critical Architectural & Security Rules (กฎเหล็กที่ห้ามละเมิด)

### 3.1 Environment Configuration & Secrets Hygiene
1. **ไม่ Hardcode Magic Numbers:** ค่าคอนฟิกและค่า Timeout/Limits ทั้งหมดต้องอยู่ใน `src-tauri/src/config/mod.rs` (ฝั่ง Rust) และ `src/config/env.ts` (ฝั่ง Frontend)
2. **แยก Runtime Env (`DSSI_*`) กับ Build Env (`VITE_*`) ชัดเจน:**
   - `DSSI_*` อ่านเฉพาะฝั่ง Rust ตอนรันและ**ต้องถูกลบออกจาก Environment ของโปรเซสลูก** (`sanitize_child_env`) ก่อน `spawn` Chrome หรือคำสั่ง OS ใดๆ
   - ห้ามใส่ Token, รหัสผ่าน หรือ Secret ใดๆ ใน `VITE_*` เด็ดขาด

### 3.2 Process Management (Hybrid Browser: Brave for YouTube + Chrome for Netflix/Music)
1. **Single Active App Guarantee (`FR-2.1`):** เก็บสถานะโปรเซสเบราว์เซอร์ไว้ใน `AppLauncher` พร้อม `op_lock` ป้องกัน Race Condition และปิดโปรเซสเก่าให้จบก่อนเปิดแอปใหม่เสมอ (รวมถึงสลับระหว่าง Brave <-> Chrome)
2. **Hybrid Browser Selection & Isolated `0700` Profiles (`FR-2.2`, `FR-2.3`, `FR-2.4`, `FR-2.5`):**
   - ใช้ `resolve_browser_for_app` เลือกเอนจิน:
     - **YouTube:** ใช้ **Brave Browser** (`DSSI_BRAVE_BIN` -> `/opt/brave.com/brave/brave` บน Linux เพื่อเลี่ยง bash wrapper ที่ไม่ใช้ `exec` -> `brave-browser` / `brave-browser-stable`) พร้อมโปรไฟล์แยก `brave-profile` (หรือ `DSSI_BRAVE_PROFILE_DIR`) เพื่อใช้ Brave Shields บล็อกโฆษณา และ **Fallback กลับไป Google Chrome อัตโนมัติ** หากไม่ได้ติดตั้ง Brave
     - **Netflix & DSSI Music:** บังคับใช้ **Google Chrome** เสมอ (`DSSI_CHROME_BIN` -> `google-chrome-stable` / `google-chrome`) พร้อมโปรไฟล์แยก `chrome-profile` (หรือ `DSSI_CHROME_PROFILE_DIR`) เพื่อรักษา Widevine DRM และ CDP/Kiosk ให้เสถียร 100%
   - ทุกโปรไฟล์ต้องตั้งสิทธิ์ Unix `0o700` และตรวจสอบล้าง `SingletonLock` ที่ตายแล้วก่อนเปิดเสมอ
   - บน Linux (`#[cfg(target_os = "linux")]`) ให้แนบ `--password-store=basic` ใน `build_browser_args` เสมอ เพื่อป้องกัน `gnome-keyring-daemon` / `gcr-prompter` เด้งถามรหัสผ่านทับหน้าจอ Kiosk บนบัญชี auto-login หรือไม่มีรหัสผ่าน
3. **App-Specific URLs, Flags & User-Agent (`FR-2.2`, `FR-2.3`, `FR-2.4`, `FR-2.5`):**
   - แนบเฉพาะ Low-Overhead Kiosk Flags ที่ปลอดภัย (`--disable-sync`, `--disable-default-apps`, `--no-pings`, `--disable-breakpad`) โดย**ห้ามปิด Hardware Video Decoding** และ**ห้ามใส่ flag ที่กระทบ Widevine CDM / EME DRM**
   - แนบ `--disable-background-networking` เฉพาะเมื่อรัน `BrowserKind::Chrome` เท่านั้น; **ห้ามแนบ `--disable-background-networking` เมื่อรัน `BrowserKind::Brave`** เพื่อให้ Brave Shields ดาวน์โหลดและอัปเดต Adblock Filter Lists สำหรับ YouTube ได้อัตโนมัติ
   - **YouTube:** เปิด `https://www.youtube.com/tv` พร้อม Smart TV User-Agent (รันบน Brave เมื่อติดตั้งไว้ หรือ Chrome fallback) แนบ `--lang=th`, ตั้งค่า `intl.accept_languages = "th-TH,th,en-US,en"` ใน `<profile_dir>/Default/Preferences` แบบ non-destructive และเปิด Loopback CDP (`--remote-debugging-port=0`, ห้ามเปิด `--remote-allow-origins`) เพื่อฉีด `youtube_keyboard_lang.js` เฉพาะ `https://*.youtube.com/*` จำกัดแป้นพิมพ์ค้นหาให้เหลือเฉพาะภาษาไทย (`th`) และอังกฤษ (`en`)
   - **Netflix:** เปิด `https://www.netflix.com` บน **Google Chrome** โดย **ไม่ปลอม UA** เพื่อรักษา Widevine DRM และเมื่อ `DSSI_NETFLIX_SPATIAL_NAV=true` ให้เปิด `--remote-debugging-port=0` (เฉพาะ Loopback `127.0.0.1` ผ่าน `DevToolsActivePort` ในโปรไฟล์ `0700` ห้ามเปิด `--remote-allow-origins`) เพื่อฉีด Spatial Navigation เฉพาะ `https://*.netflix.com/*` เท่านั้น
   - **DSSI Music (`music`):** เปิด `http://<LAN_IP>:<DSSI_MUSIC_PORT>/tv` บน **Google Chrome** (จาก `detect_local_ipv4()` ห้ามใช้ `127.0.0.1` เพื่อให้ QR Code บนจอทีวีสแกนจากมือถือได้จริง) หรือ `<DSSI_MUSIC_URL>/tv` (ต้องผ่านการ validate เฉพาะ `http://` / `https://` ป้องกัน scheme injection) โดย **ไม่ปลอม UA** และ **ไม่เปิด `--remote-debugging-port`**; ตรวจสุขภาพ `127.0.0.1:<PORT>/api/health` ก่อนและ auto-start `.venv/bin/uvicorn` เมื่อ `DSSI_MUSIC_AUTO_START=true` (พร้อม `sanitize_child_env`, `process_group(0)` และ `PR_SET_PDEATHSIG` ผ่าน `launcher::spawner::spawn_managed_child`) พร้อมสั่งพัก `mpv` / ปิด `uvicorn` ที่ spawn เองทันทีเมื่อออกจากแอปเพื่อกันเสียงตีกัน
4. **Linux `PR_SET_PDEATHSIG` Thread-Lifetime Safety (`NFR-3`):**
   - โปรเซสลูกบน Linux ที่ตั้งค่า `PR_SET_PDEATHSIG` (`Chrome`, `uvicorn`, `systemd-inhibit`) **ต้อง** spawn ผ่าน `launcher::spawner::spawn_managed_child` (ซึ่งรันบน Dedicated Process-Lifetime OS Thread `dssi-proc-spawner`) เท่านั้น ห้ามเรียก `cmd.spawn()` พร้อม `PR_SET_PDEATHSIG` จาก Tokio `spawn_blocking` หรือ worker thread ชั่วคราวโดยตรง เพราะ Kernel จะผูก `PDEATHSIG` กับ `TID` ของเธรดผู้เรียกและส่ง `SIGTERM` ฆ่าโปรเซสลูกทันทีเมื่อเธรดนั้นหมดอายุ
5. **Graceful Kill, Background Suspension & Focus Restoration (`FR-2.6`):**
   - เมื่อเปิดเบราว์เซอร์สำเร็จ: บน non-Linux (macOS) ให้เรียก `hide_main_window_if_active` ซ่อนหน้าต่างหลัก (`window.hide()`) หลังหน่วงสั้นๆ พร้อมตรวจ `generation`; ส่วน **บน Linux GTK/X11 (`#[cfg(target_os = "linux")]`) ห้ามเรียก `window.hide()` บน `"main"`** (ให้ `hide_main_window_if_active` เป็น no-op) เพื่อป้องกัน `tao` panic บน event loop แล้วพึ่งพาการหยุด CSS animations และ timers ฝั่ง Frontend เมื่อ `activeApp !== null || document.hidden` แทน
   - เมื่อปิดเบราว์เซอร์หรือกด `F12` / `Alt+Home` / `Home` บนรีโมท (หรือสลับแอปไม่สำเร็จ) ให้ส่ง `SIGTERM` ไปยังทั้ง Process Group (`-pgid`) และ leader แล้วรอจนทั้ง leader และ process group จบก่อน fallback เป็น `SIGKILL -pgid` (ป้องกัน wrapper script ที่ไม่ใช้ `exec` ทิ้งไบนารีเบราว์เซอร์เป็น orphan `PPID=1`) พร้อม Background Watcher คอย `wait()` ตรวจจับการปิดจากภายนอก และคืน Focus ผ่าน `focus_main_window` โดยตรวจสอบ `is_visible()`, `is_minimized()`, `is_fullscreen()` ก่อน mutating เพื่อไม่เรียก `set_fullscreen` / `set_always_on_top` ซ้ำซ้อนบน Linux X11

### 3.3 Global Shortcuts & Keyboard Navigation
1. **ห้ามดักปุ่ม `ESC` เป็น Global Shortcut เด็ดขาด (`FR-2.5`):** ลงทะเบียน Global Shortcut เฉพาะ `F12`, `Alt+Home` (กลับหน้าหลัก) และ `Alt+S` (สลับเปิด/ปิด Dual-Mode Settings) เท่านั้น
2. **Local Shortcuts บนหน้า Home (`FR-1.5`, `FR-4.2`):** ปุ่ม `Q` / `Ctrl+Q`, `R` และ `S` ต้องทำงานเฉพาะผ่าน `SpatialNavController` เมื่อหน้าต่าง Launcher มี Focus เท่านั้น
3. **10-Foot Spatial Navigation & Shadow DOM Safety (`FR-1.3`, `NFR-2`):** ทุก Lit Component ต้องใช้ `shadowResetStyles`, ห้ามใช้ Emoji ใน UI (ใช้เฉพาะ SVG `stroke-width: 1.8` โทน Monochrome) และแยก Navigation/Cursor logic ไว้ใน Reactive Controllers
4. **OSD Passive HUD Focus & GTK Realization Safety (`FR-3.4`):** ขณะแสดงแค่ Passive OSD HUD หน้าต่าง `"overlay"` ต้องเรียก `show()` ให้ GTK realize หน้าต่างก่อนเรียก `set_ignore_cursor_events(true)` เสมอ (และห้ามเรียก `set_ignore_cursor_events(true)` เมื่อ `"overlay"` ยังไม่ถูกแสดง/เปิด เพื่อกัน `tao` `window.window().unwrap()` panic), ตั้ง `set_focusable(false)` ห้ามเรียก `set_focus()` แย่งคีย์บอร์ดจาก Chrome และเรียก `window.hide()` ทันทีเมื่อครบเวลาแสดงผล

### 3.4 High-Security Hardening Standards
1. **Strict Tauri CSP & Least-Privilege Capabilities:**
   - **ห้ามใช้ `"csp": null` ใน `src-tauri/tauri.conf.json` เด็ดขาด**
   - `src-tauri/capabilities/default.json` ต้องเปิดเฉพาะสิทธิ์ที่ Frontend เรียกจริง (`core:event:allow-listen`, `core:event:allow-unlisten`, `core:window:allow-set-cursor-visible`) สำหรับ `"main"` และ `"overlay"`
2. **No `unsafeSVG` on Frontend:** ใน `remote-sheet.ts` และ `settings-view.ts` ให้เรนเดอร์ QR Code SVG ผ่าน `<img src="data:image/svg+xml;charset=utf-8,..." />` เท่านั้น ห้ามใช้ `unsafeSVG` ฉีด SVG ดิบลง DOM
3. **Mobile Web Remote & WebSocket Security (`src-tauri/src/remote/`):**
   - สร้าง Session Token (10 ตัวอักษร) ด้วย `OsRng` (CSPRNG) และเปรียบเทียบด้วย `constant_time_eq` เท่านั้น
   - ตรวจสอบ `Host` header (ป้องกัน DNS Rebinding โดยอนุญาตเฉพาะ LAN authorities และ Public URL ของ tunnel ที่กำลังใช้งาน) และ `Origin` header บน `/ws` (ป้องกัน CSWSH โดยอนุญาตเฉพาะ `http://<LAN>` หรือ origin ของ Public URL)
   - เมื่อเปิด Public Tunnel และ peer เป็น loopback ให้ใช้ `CF-Connecting-IP` / `X-Forwarded-For` สำหรับ Per-IP Rate Limiter เท่านั้น (ห้ามเชื่อ header เหล่านี้จาก client บน LAN โดยตรง)
   - ปิด tunnel subprocess (`cloudflared` / `tailscale`) ด้วย `SIGTERM -pgid` -> `SIGKILL -pgid` ใน `RemoteServer::shutdown()` เพื่อไม่ทิ้ง orphan (`NFR-3`)
   - แนบ Security Headers (`Content-Security-Policy`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`) บน `GET /`
   - บังคับใช้ `max_message_size(1024)` / `max_frame_size(1024)`, Connection Cap (`DSSI_REMOTE_MAX_CLIENTS`), Per-IP HTTP `429` Brute-Force Rate Limiter, Per-Client Command Throttling แบบแยก Bucket (Discrete commands ≤ 20/sec และ Pointer stream `mouse_move`/`mouse_scroll` ≤ 90/sec), และ Smart Remote Routing ที่แยกคำสั่งเข้า `"overlay"` เมื่อ Quick Settings เปิดอยู่
4. **Subprocess & Command Injection Prevention:**
   - แปลงคำสั่ง WebSocket เป็น strict serde enum (`NavKey`, `LaunchAppId`, `MouseButton`, `ClientMessage`) และบังคับ Clamp ค่า `MouseMove` (`-250..=250`) / `MouseScroll` (`-15..=15`) / `TextInput` (≤ 128 bytes, ห้ามมี control chars) ห้ามส่ง `String` ดิบไปยัง `libxdo`/`xdotool`/`osascript`/CoreGraphics FFI
   - ตรวจสอบ `sink_id` / `source_id` ใน `audio::*` ด้วย Whitelist (Linux: `[A-Za-z0-9_.:-]`, ยาว ≤ 128, ห้ามขึ้นต้นด้วย `-`) ป้องกัน Flag/Argument Injection 100%
   - ตรวจสอบ `SSID` ใน `network::*` ห้ามขึ้นต้นด้วย `-` หรือมี control characters, ห้ามรันผ่าน `sh -c`, และ **ห้าม log รหัสผ่าน Wi-Fi ออก stdout/stderr เด็ดขาด**
   - ตรวจสอบ `mac` ใน `bluetooth::*` ด้วยรูปแบบ `^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$` เท่านั้นก่อนส่งเข้า `bluetoothctl`

### 3.5 OS Integration & Clean Shutdown (`FR-3.1`, `FR-3.2`, `NFR-3`)
- ดักจับทั้ง `quit_launcher`, `WindowEvent::Destroyed` และ `RunEvent::Exit` เพื่อปิด Chrome, โปรเซส `dssi-music` (`uvicorn`/`mpv`) ที่ Launcher เป็นคน spawn, `systemd-inhibit`/`caffeinate` และ `RemoteServer` อย่างสะอาด

---

## 4. Tauri IPC & Event Contract Reference

- `launch_app({ appId: "youtube" | "netflix" | "music" }) -> Result<(), String>`
- `close_active_app() -> Result<(), String>`
- `get_active_app() -> Option<String>`
- `get_audio_status() -> Result<AudioStatus, String>`
- `set_volume({ volume: u8 }) -> Result<(), String>`
- `set_mute({ muted: bool }) -> Result<(), String>`
- `set_audio_sink({ sinkId: String }) -> Result<(), String>`
- `set_input_volume({ volume: u8 }) -> Result<(), String>`
- `set_input_mute({ muted: bool }) -> Result<(), String>`
- `set_audio_source({ sourceId: String }) -> Result<(), String>`
- `get_wifi_status({ rescan?: bool }) -> Result<WifiStatus, String>`
- `set_wifi_enabled({ enabled: bool }) -> Result<(), String>`
- `connect_wifi({ ssid: String, password?: String }) -> Result<(), String>`
- `disconnect_wifi({ ssid: String }) -> Result<(), String>`
- `get_bluetooth_status() -> Result<BluetoothStatus, String>`
- `set_bluetooth_power({ powered: bool }) -> Result<(), String>`
- `scan_bluetooth_devices() -> Result<BluetoothStatus, String>`
- `connect_bluetooth_device({ mac: String }) -> Result<(), String>`
- `disconnect_bluetooth_device({ mac: String }) -> Result<(), String>`
- `toggle_settings() -> Result<(), String>`
- `close_overlay_settings() -> Result<(), String>`
- `get_remote_info() -> Result<RemoteServerInfo, String>`
  - โครงสร้าง `RemoteServerInfo`: `{ url: String, qrSvg: String, ip: String, port: u16, token: String, connectedCount: usize, publicUrl?: string | null, localUrl?: string, tunnelProvider?: "cloudflare" | "tailscale" | "custom" | null, tunnelStatus?: "ready" | "connecting" | "disabled" | "unavailable" }`
- `regenerate_remote_token() -> Result<RemoteServerInfo, String>`
- `list_games() -> Result<Vec<GameManifest>, String>`
- `start_game_session({ gameId: String }) -> Result<GameSessionInfo, String>`
- `get_game_session() -> Result<GameSessionInfo, String>`
- `end_game_session() -> Result<(), String>`
- `game_pad_vibrate({ slot: u8, ms: u16 }) -> Result<(), String>`
- `quit_launcher() -> Result<(), String>`
- **Events (`Backend -> Frontend`):**
  - `app-state-changed`: `{ activeApp: "youtube" | "netflix" | "music" | null }`
  - `remote-clients-changed`: `{ connectedCount: usize }`
  - `remote-info-changed`: `RemoteServerInfo` (ส่งเมื่อ Public URL พร้อมใช้งานหรือเปลี่ยนสถานะเพื่ออัปเดต QR Code แบบเรียลไทม์)
  - `remote-command`: `{ action: "up" | "down" | "left" | "right" | "select" | "back" | "home" | "play_pause" }`
  - `audio-state-changed`: `AudioStatus`
  - `osd-hud`: `{ kind: "volume" | "mute" | "sink" | "remote" | "play_pause", volume: u8, muted: bool, label: string }`
  - `overlay-settings-changed`: `{ open: bool }`
  - `settings-toggle`: `()`
  - `remote-text-input`: `{ text: string }`
  - `game-input`: `{ slot: u8, kind: "button" | "axis", button?: PadButton, pressed?: bool, x?: f32, y?: f32 }`
  - `game-players`: `{ gameId: Option<String>, players: Vec<{ slot: u8, connected: bool }> }`

---

## 5. Verification Checklist สำหรับ Agent ก่อนส่งมอบงาน

1. **Frontend Typecheck & Build:** รัน `npm run build` (`tsc --noEmit && vite build`) ผ่าน 0 Errors
2. **Rust Check, Clippy & Tests:** รัน `cargo clippy --all-targets -- -D warnings` และ `cargo test` ใน `src-tauri/` ผ่านทั้งหมด (และตรวจสอบ `#[cfg(...)]` ให้ปลอดภัยทั้ง Linux และ macOS Apple Silicon)
3. **Security Hygiene Review:** ยืนยันว่าไม่มี `"csp": null`, ไม่มี `unsafeSVG`, ไม่มี `String` ดิบใน key router, มีการ validate `sink_id` และ `DSSI_*` env scrubbing ครบถ้วน
4. **Lifecycle & Shortcut Review:** ยืนยันว่าไม่ดัก `ESC` หรือตัวอักษรเดี่ยวเป็น Global Shortcut และทุกโปรเซสลูก + Remote Server ปิดตัวอย่างสะอาด
