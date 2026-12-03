# AGENTS.md — AI Agent Development Guide

เอกสารนี้กำหนดบริบท สถาปัตยกรรม และกฎเหล็กสำหรับการพัฒนาโปรเจกต์ **DSSI Smart TV Launcher** เพื่อให้ AI Coding Agents ทำงานได้สอดคล้องกับความต้องการของระบบโดยไม่เกิดบั๊กด้าน Process Lifecycle, Window Focus, Mobile Remote Routing หรือ UX บนโหมดทีวี

ก่อนเริ่มเขียนโค้ดหรือแก้ไขฟีเจอร์ใดๆ **ให้อ่านเอกสารต้นฉบับที่ [`docs/REQUIREMENT.md`](docs/REQUIREMENT.md) และต้นแบบ UI ใน [`docs/prototype/`](docs/prototype/) เสมอ**

---

## 1. Project Summary & Stack

- **เป้าหมาย:** แอปพลิเคชัน Smart TV Launcher (Big Picture Mode / 10-foot UI) บน Ubuntu Linux (พร้อมรองรับ macOS Apple Silicon) สำหรับเปิดใช้งาน YouTube TV และ Netflix แบบเต็มจอเสมือนสมาร์ททีวี พร้อมระบบ **สแกน QR Code ใช้สมาร์ทโฟนเป็นรีโมท (Mobile Web Remote)** ผ่านวง Wi-Fi / LAN เดียวกัน
- **Frontend:** **Lit** (`LitElement` Web Components) + **TypeScript** + **Vite** (และหน้าเว็บ Mobile Remote แบบ Self-contained HTML/CSS/JS เสิร์ฟจาก Rust)
- **Backend:** **Tauri v2** + **Rust** (รวม Embedded Local HTTP + WebSocket Server สำหรับรีโมทมือถือ)
- **Target OS:** Ubuntu Linux เป็นหลัก (ใช้ `google-chrome-stable`, PipeWire `wpctl` / fallback `pactl`, `systemd-inhibit`, และ `xdotool`/`libxdo` สำหรับส่งปุ่มเข้า Chrome) และรองรับ macOS Apple Silicon (`aarch64-apple-darwin`)

---

## 2. Target Directory Architecture

เมื่อทำการ Scaffold หรือขยายโปรเจกต์ ให้ยึดโครงสร้างดังนี้:

```text
dssi-smart-tv/
├── docs/
│   ├── REQUIREMENT.md          # Source of Truth ของ SRS, IPC & WebSocket Contract
│   └── prototype/
│       ├── index.html          # ต้นแบบ UI หน้าจอ TV Launcher + แผ่น QR Code จับคู่รีโมท
│       └── remote.html         # ต้นแบบ UI หน้าเว็บรีโมทบนสมาร์ทโฟน (Mobile Web Remote)
├── index.html                  # Entry HTML ของ Tauri WebView
├── package.json                # Vite + Lit + @tauri-apps/api scripts & deps
├── tsconfig.json               # TypeScript config (เปิด experimentalDecorators สำหรับ Lit)
├── vite.config.ts              # Vite config สำหรับ Tauri v2
├── src/
│   ├── main.ts                 # Entry point โหลด root Lit component
│   ├── ipc.ts                  # Typed wrapper สำหรับ Tauri invoke() และ listen()
│   ├── styles/                 # Global styles & Shared Shadow DOM reset
│   └── components/
│       ├── tv-app.ts           # Root shell จัดการ 2D spatial nav, idle cursor, IPC & remote events
│       ├── status-bar.ts       # ปุ่ม Remote QR, สถานะเสียง/Audio Sink, ปุ่ม Exit, นาฬิกา
│       ├── app-card.ts         # การ์ดแอปขนาดใหญ่ (YouTube, Netflix) พร้อม Focus/Loading states
│       ├── remote-sheet.ts     # แผ่นแสดง QR Code, URL/Token, สถานะมือถือที่เชื่อมต่อ และปุ่มรีเซ็ต
│       ├── audio-sheet.ts      # แผ่นปรับเสียง Mute และสลับช่องสัญญาณออก (HDMI / Speakers)
│       ├── exit-dialog.ts      # กล่องยืนยันออกจากโหมดทีวี
│       └── toast-banner.ts     # แถบแจ้งเตือนสถานะ/ข้อผิดพลาด
└── src-tauri/
    ├── Cargo.toml              # Rust dependencies (tauri v2, global-shortcut, tokio/axum หรือ tiny_http/tungstenite, qrcode ฯลฯ)
    ├── tauri.conf.json         # fullscreen: true, decorations: false, bundle targets: deb, appimage, dmg
    ├── capabilities/
    │   └── default.json        # Tauri v2 permissions (core:window, core:event, global-shortcut)
    └── src/
        ├── main.rs / lib.rs    # Tauri builder, state registration, global shortcuts, exit cleanup hooks
        ├── app_launcher.rs     # จัดการ spawn/kill/monitor โปรเซส google-chrome-stable
        ├── audio.rs            # เรียกใช้งาน wpctl (fallback pactl / osascript) อ่าน/ปรับเสียงและสลับ sink
        ├── inhibitor.rs        # จัดการโปรเซส systemd-inhibit / caffeinate ตลอดอายุการทำงานของแอป
        ├── remote_server.rs    # Embedded HTTP + WebSocket Server, QR SVG generator, Session Token & Key Router
        └── remote_ui.html      # หน้าเว็บ Mobile Web Remote แบบฝังในไบนารี (`include_str!`)
```

---

## 3. Critical Architectural Rules (กฎเหล็กที่ห้ามละเมิด)

### 3.1 Process Management (`google-chrome-stable`)
1. **Single Active App Guarantee (`FR-2.1`):**
   - เก็บสถานะโปรเซส Chrome ไว้ใน Managed State ของ Tauri พร้อม Lock ป้องกัน Race Condition
   - ก่อนเปิดแอปใหม่ ต้องเช็คและปิดโปรเซสเก่าให้จบก่อนเสมอ
2. **Isolated Chrome Profile (`FR-2.4`):**
   - **บังคับส่ง** `--user-data-dir=<HOME>/.local/share/smarttv-launcher/chrome-profile` ทุกครั้งที่สั่งรัน Chrome (พร้อมตรวจสอบและล้าง `SingletonLock` ที่ค้างจากโปรเซสที่ตายแล้วก่อนเปิด)
3. **App-Specific URLs, Flags & User-Agent (`FR-2.2`, `FR-2.3`, `FR-2.4`):**
   - Chrome Flags พื้นฐานที่ใช้ร่วมกัน: `--kiosk`, `--no-first-run`, `--no-default-browser-check`, `--disable-session-crashed-bubble`, `--autoplay-policy=no-user-gesture-required`
   - **YouTube:** เปิด `https://www.youtube.com/tv` **พร้อมแนบ `--user-agent=...` ของ Smart TV** เพื่อให้ได้ UI แบบ Leanback ควบคุมด้วยปุ่มลูกศรและรีโมทมือถือได้ 100%
   - **Netflix:** เปิด `https://www.netflix.com` โดย **ไม่ปลอมเป็น Smart TV UA** เพื่อให้ Widevine DRM ทำงานได้ปกติ
4. **Graceful Kill & External Exit Detection (`FR-2.5`):**
   - เวลาสั่งปิดแอปสตรีมมิ่ง ให้ส่งสัญญาณ `SIGTERM` ก่อน (และ fallback `SIGKILL` ทั้ง Process Group หากค้างเกินเวลา)
   - มี Background Watcher คอย `wait()` โปรเซสลูก เพื่อตรวจจับทั้งการสั่งปิดและกรณีผู้ใช้ปิดจากภายนอก (`Alt+F4`) แล้วเคลียร์สถานะ + emit `app-state-changed` + ดึงหน้าต่าง Tauri กลับมา Focus

### 3.2 Global Shortcuts & Keyboard Navigation
1. **ห้ามดักปุ่ม `ESC` เป็น Global Shortcut เด็ดขาด (`FR-2.5`):**
   - ลงทะเบียน Global Shortcut เฉพาะ `F12` และ `Alt+Home` เพื่อปิดแอปสตรีมมิ่งและกลับสู่หน้า Home
2. **Local Shortcuts บนหน้า Home (`FR-1.5`, `FR-4.2`):**
   - ปุ่ม `Q` / `Ctrl+Q` (ออกจากโหมดทีวี) และปุ่ม `R` (เปิด QR Code รีโมทมือถือ) **ต้องทำงานเฉพาะเมื่อหน้าต่าง Launcher มี Focus อยู่เท่านั้น** ห้ามผูกเป็น Global Shortcut เพราะจะชนเวลาพิมพ์ค้นหาใน YouTube/Netflix
3. **10-Foot Spatial Navigation & Shadow DOM Safety (`FR-1.3`, `NFR-2`):**
   - ทุก Lit Component ต้องใช้ Shared CSS Reset (`box-sizing: border-box`) ใน Shadow Root
   - จัดการ 2D Focus Grid อย่างชัดเจน ไม่หลุด Focus เมื่อคลิกที่ว่าง และซ่อนเคอร์เซอร์อัตโนมัติหลังเมาส์นิ่งเกิน **3,000 ms**

### 3.3 Mobile Web Remote & Dual-Context Routing (`FR-4.1` – `FR-4.4`, `NFR-5`)
1. **Offline Self-Contained QR & Web UI (`FR-4.1`, `FR-4.2`):**
   - **ห้ามเรียก API สร้าง QR Code จากอินเทอร์เน็ตภายนอก** ให้สร้าง SVG QR Code ในฝั่ง Rust โดยตรง (เช่น crate `qrcode`) เพื่อให้ใช้งานในวง LAN ออฟไลน์ได้ 100%
   - หาค่า LAN IPv4 ของเครื่องอัตโนมัติ (เช่นเทคนิค `UdpSocket::bind("0.0.0.0:0")` แล้ว `connect("8.8.8.8:80")` อ่าน `local_addr().ip()` โดยไม่ต้องส่งแพ็กเก็ตออกจริง พร้อม fallback สแกน network interfaces)
   - เสิร์ฟหน้าเว็บ Mobile Remote (`docs/prototype/remote.html` ต้นแบบ) จากหน่วยความจำของ Rust (`include_str!`) บนพอร์ต LAN (เช่น `8765` และ fallback พอร์ตว่างอัตโนมัติหากพอร์ตชน)
2. **Token Validation (`FR-4.1`, `NFR-5`):**
   - ทุกการเชื่อมต่อ WebSocket (`/ws?t=<token>`) ต้องตรวจ Session Token ให้ตรงกับรหัสปัจจุบันเสมอ เมื่อผู้ใช้กด `regenerate_remote_token` ต้องปิด WebSocket เดิมทั้งหมดและอัปเดต `remote-clients-changed` เป็น `0` ทันที
3. **Dual-Context Input Routing (`FR-4.4`):**
   - **ขณะอยู่หน้า Home Launcher (`activeApp == null`):** แปลงปุ่มทิศทาง/`OK`/`Back` เป็น Tauri Event `remote-command` ส่งให้ `tv-app.ts` ขยับ Focus หรือกดเลือกเมนูบนหน้าจอ (และปลุก/รีเซ็ตสถานะหน้าจอตามปกติ)
   - **ขณะเปิด YouTube TV / Netflix (`activeApp != null`):**
     - ปุ่ม `up`, `down`, `left`, `right`, `select` (`Return`), `back` (`Escape`), `play_pause` (`space`): ส่ง Synthetic Keystroke เข้าระบบปฏิบัติการไปยังหน้าต่าง Chrome ที่แอ็กทีฟอยู่ (เช่นเรียก `xdotool key ...` / `libxdo` บน Linux หรือ `osascript` / `CGEvent` บน macOS)
     - ปุ่ม `home`: เรียก `AppLauncher::close_active_app()` โดยตรงใน Rust เพื่อปิด Chrome และดึงหน้า Launcher กลับมาด้านหน้าสุด
   - **คำสั่งระบบ (`volume`, `mute_toggle`, `launch`):** เรียกโมดูล `audio` / `AppLauncher` ใน Rust ได้ทันทีไม่ว่าอยู่หน้าใด พร้อม broadcast สถานะล่าสุดกลับไปยังทั้งหน้าทีวี (`audio-state-changed`) และมือถือทุกเครื่องที่เชื่อมต่ออยู่

### 3.4 OS Integration & Clean Shutdown (`FR-3.1`, `FR-3.2`, `NFR-3`)
- ดักจับทั้ง `quit_launcher`, `WindowEvent::Destroyed` และ `RunEvent::Exit` เพื่อปิดทั้งโปรเซส Chrome, `systemd-inhibit`/`caffeinate` และหยุด Local Remote Server ไม่ให้เหลือ Zombie/Orphan Process หรือพอร์ตค้าง

---

## 4. Tauri IPC & Event Contract Reference

- `launch_app({ appId: "youtube" | "netflix" }) -> Result<(), String>`
- `close_active_app() -> Result<(), String>`
- `get_active_app() -> Option<String>`
- `get_audio_status() -> Result<AudioStatus, String>`
- `set_volume({ volume: u8 }) -> Result<(), String>`
- `set_mute({ muted: bool }) -> Result<(), String>`
- `set_audio_sink({ sinkId: String }) -> Result<(), String>`
- `get_remote_info() -> Result<RemoteServerInfo, String>`
  - โครงสร้าง `RemoteServerInfo`: `{ url: String, qrSvg: String, ip: String, port: u16, token: String, connectedCount: usize }`
- `regenerate_remote_token() -> Result<RemoteServerInfo, String>`
- `quit_launcher() -> Result<(), String>`
- **Events (`Backend -> Frontend`):**
  - `app-state-changed`: `{ activeApp: "youtube" | "netflix" | null }`
  - `remote-clients-changed`: `{ connectedCount: usize }`
  - `remote-command`: `{ action: "up" | "down" | "left" | "right" | "select" | "back" }`
  - `audio-state-changed`: `AudioStatus`

---

## 5. Verification Checklist สำหรับ Agent ก่อนส่งมอบงาน

1. **Frontend Typecheck & Build:** รัน `npm run build` (`tsc --noEmit && vite build`) ผ่านโดยไม่มี Error
2. **Rust Check, Clippy & Tests:** รัน `cargo clippy --all-targets -- -D warnings` และ `cargo test` ใน `src-tauri/` ผ่านทั้งหมด
3. **Lifecycle & Remote Server Safety Review:** ตรวจสอบว่าทั้ง Chrome, Inhibitor และ Embedded Remote Server ปิดตัวอย่างสะอาด ไม่ค้างพอร์ตหรือโปรเซสลูก
4. **Shortcut & Token Security Review:** ยืนยันว่าไม่ดัก `ESC` หรือตัวอักษรเดี่ยวเป็น Global Shortcut และ WebSocket ของรีโมทมีการตรวจเช็ค Session Token เสมอ
