# DSSI Smart TV Launcher

แอปพลิเคชัน **Smart TV Launcher (Big Picture Mode)** สำหรับ Ubuntu Linux และ macOS Apple Silicon พัฒนาด้วย **Tauri v2 + Lit + Rust** ออกแบบหน้าตาแบบ **10-foot UI** เพื่อให้ควบคุมผ่านคีย์บอร์ดหรือสมาร์ทโฟนรีโมทจากระยะไกลได้อย่างลื่นไหล พร้อมเปิดรับชม **YouTube (Leanback TV)** และ **Netflix (Widevine DRM)** ในโหมดเต็มจอเสมือนสมาร์ททีวีจริง

เอกสารความต้องการของระบบฉบับเต็มสามารถดูได้ที่ [docs/REQUIREMENT.md](docs/REQUIREMENT.md) และแนวทางการพัฒนาสำหรับ AI Agent ดูได้ที่ [AGENTS.md](AGENTS.md)

---

## ฟีเจอร์หลัก

- **10-Foot Home Launcher UI:** การ์ดแอปขนาดใหญ่ชัดเจนสำหรับ **YouTube** และ **Netflix** รองรับ 2D Spatial Navigation ด้วยปุ่มลูกศรแบบไม่หลุด Focus และซ่อนเคอร์เซอร์เมาส์อัตโนมัติเมื่อไม่ขยับเกิน 3 วินาที
- **YouTube TV, Netflix & DSSI Music Kiosk Mode (Hybrid Browser):**
  - เปิด YouTube ในโหมด Leanback (`https://www.youtube.com/tv`) บน **Brave Browser** (หากติดตั้งไว้) เพื่อบล็อกโฆษณาด้วย Brave Shields พร้อม Smart TV User-Agent และ fallback ไปใช้ Google Chrome อัตโนมัติหากไม่พบ Brave
  - เปิด Netflix (`https://www.netflix.com`) และ DSSI Music (`/tv`) ผ่าน **Google Chrome** แท้เพื่อรองรับ Widevine DRM เต็มรูปแบบ
  - แยก Browser Profile เฉพาะโหมดทีวีไว้ที่ `~/.local/share/smarttv-launcher/brave-profile` และ `chrome-profile` (กำหนดสิทธิ์ `0700` เฉพาะเจ้าของบัญชี) เพื่อจำ Login แยกจากเบราว์เซอร์หลักและควบคุม Process ได้แม่นยำ
- **Global Return-to-Home Shortcut:** กด `F12` หรือ `Alt+Home` ขณะดูสตรีมมิ่งเพื่อปิดแอปอย่างนุ่มนวล (`SIGTERM`) และสลับกลับมาหน้า Launcher ทันที
- **Mobile Web Remote (สแกน QR Code ใช้มือถือเป็นรีโมท):**
  - สแกน QR Code แบบ Offline SVG จากบนหน้าจอทีวีเพื่อเปิดหน้าเว็บรีโมทบนสมาร์ทโฟนผ่านวง Wi-Fi เดียวกันทันทีโดยไม่ต้องลงแอป
  - รองรับ Unified Trackpad / D-Pad, ปุ่ม Back / Home / Play-Pause, ปรับระดับเสียง/Mute แบบซิงก์สองทาง และปุ่มลัดเปิด YouTube / Netflix ทั้งขณะอยู่หน้าหลักและขณะดูสตรีมมิ่ง
- **OS Audio, Wi-Fi, Bluetooth & OSD HUD Overlay:**
  - ป้องกันจอดับ/เครื่องหลับอัตโนมัติตลอดเวลาที่เปิด Launcher ด้วย `systemd-inhibit` (Linux) หรือ `caffeinate` (macOS)
  - **OSD HUD Overlay:** หน้าต่างโปร่งใส `overlay` แสดงแถบแคปซูล Minimal มุมขวาบน (~1.8 วินาที) ทับเหนือ Chrome Kiosk เมื่อปรับเสียง/Mute/สลับลำโพง/เชื่อมรีโมท โดยไม่แย่ง Focus จากแอปที่เล่นอยู่
  - **Dual-Mode System Settings:** หน้า `ตั้งค่า` แบบเต็มจอ 2 คอลัมน์เมื่ออยู่หน้า Home (`S` หรือปุ่มตั้งค่า) และแบบ Slide-Over Quick Settings Overlay ชิดขวาเมื่อกำลังดู YouTube/Netflix/Music (`Alt+S` หรือปุ่มตั้งค่าบนรีโมทมือถือ) ครอบคลุม **เสียง Output & Input**, **Wi-Fi (`nmcli`)**, **Bluetooth (`bluetoothctl`/`rfkill`)** และ **รีโมทมือถือ**
  - จัดการ Cleanup โปรเซสลูกและ Local Server ทั้งหมดอัตโนมัติเมื่อปิดโปรแกรม ไม่ทิ้งโปรเซสหรือพอร์ตค้าง

---

## มาตรฐานความปลอดภัย (Security Hardening)

- **Strict Tauri CSP & Least-Privilege Capabilities:** บังคับใช้ Content Security Policy ใน `src-tauri/tauri.conf.json` (บล็อกสคริปต์และรีซอร์สภายนอกทั้งหมด) และจำกัดสิทธิ์ใน `src-tauri/capabilities/default.json` เฉพาะ event listen/unlisten และซ่อนเคอร์เซอร์เท่านั้น
- **Zero-XSS QR Code Rendering:** แสดง QR Code ผ่าน `<img src="data:image/svg+xml;charset=utf-8,..." />` แทนการฉีด SVG ดิบลง DOM (`unsafeSVG`) เพื่อรับประกัน SVG Sandboxing ระดับเบราว์เซอร์
- **LAN WebSocket & HTTP Hardening:**
  - สุ่ม Session Token ยาว 10 ตัวอักษรด้วย CSPRNG (`OsRng`) และตรวจสอบแบบ Constant-Time ป้องกัน Timing Attack
  - ตรวจสอบ `Host` header (ป้องกัน DNS Rebinding) และ `Origin` header บน `/ws` (ป้องกัน Cross-Site WebSocket Hijacking)
  - แนบ Security Headers (`Content-Security-Policy`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`) บนหน้าเว็บรีโมท
  - จำกัดขนาด WebSocket frame/message (`1024` bytes), จำกัดจำนวนเครื่องเชื่อมต่อพร้อมกัน (`DSSI_REMOTE_MAX_CLIENTS`), บล็อก Brute-Force ต่อ IP ด้วย HTTP `429 Too Many Requests` และทำ Per-Client Command Throttling
- **Subprocess & Filesystem Isolation:**
  - แปลงคำสั่งรีโมทเป็น Strict Typed Enums (`NavKey`, `LaunchAppId`) ตั้งแต่ชั้น Serde และตรวจสอบ `sink_id` ด้วย Whitelist (ห้ามขึ้นต้นด้วย `-`) ป้องกัน Argument/Command Injection 100%
  - ตั้งสิทธิ์โฟลเดอร์โปรไฟล์ Chrome เป็น `0700` บน Unix และลบตัวแปร `DSSI_*` ออกจาก Environment ของโปรเซสลูกก่อน `spawn`

---

## การตั้งค่า Environment Variables (`.env.example`)

ดูค่าทั้งหมดพร้อมคำอธิบายใน [`.env.example`](.env.example):

### Backend Runtime (`DSSI_*` — อ่านฝั่ง Rust ตอนรัน, ไม่ฝังใน Frontend)

| ตัวแปร | ค่าเริ่มต้น | คำอธิบาย |
| :--- | :--- | :--- |
| `DSSI_REMOTE_ENABLED` | `true` | เปิด/ปิด Embedded LAN Mobile Remote Server (ตั้งเป็น `false` เมื่อใช้บนเครือข่ายสาธารณะ) |
| `DSSI_REMOTE_BIND_ADDR` | `0.0.0.0` | IP ที่ผูกพอร์ตเซิร์ฟเวอร์รีโมท (สามารถล็อกเป็น `127.0.0.1` หรือ IP การ์ดแลนเฉพาะได้) |
| `DSSI_REMOTE_PORT` | `8765` | พอร์ตตั้งต้นของเซิร์ฟเวอร์รีโมท (fallback พอร์ตว่างอัตโนมัติเมื่อชน หรือตั้ง `0`) |
| `DSSI_REMOTE_MAX_CLIENTS` | `4` | จำนวนสมาร์ทโฟนเชื่อมต่อ WebSocket พร้อมกันสูงสุด (`1`–`32`) |
| `DSSI_REMOTE_TUNNEL` | `auto` | โหมดสร้าง Public URL ให้ QR Code รีโมท (`auto`, `cloudflare`, `tailscale`, `off`) |
| `DSSI_REMOTE_PUBLIC_URL` | *(ว่าง)* | กำหนด Public HTTPS URL คงที่สำหรับรีโมท (เช่น `https://tv.example.com`) โดยไม่รัน tunnel |
| `DSSI_CHROME_BIN` | *(ว่าง)* | กำหนดเส้นทางไบนารี Google Chrome เอง (ตรวจสอบว่าไฟล์มีอยู่จริงและเป็น executable) |
| `DSSI_CHROME_PROFILE_DIR` | *(ว่าง)* | กำหนดโฟลเดอร์โปรไฟล์ Chrome แยกเอง (ค่าเริ่มต้น `~/.local/share/smarttv-launcher/chrome-profile`) |
| `DSSI_BRAVE_BIN` | *(ว่าง)* | กำหนดเส้นทางไบนารี Brave Browser เองสำหรับโหมด Hybrid YouTube (หากไม่พบจะ fallback เป็น Chrome) |
| `DSSI_BRAVE_PROFILE_DIR` | *(ว่าง)* | กำหนดโฟลเดอร์โปรไฟล์ Brave แยกเอง (ค่าเริ่มต้น `~/.local/share/smarttv-launcher/brave-profile`) |
| `DSSI_CURSOR_IDLE_MS` | `3000` | ระยะเวลาซ่อนเคอร์เซอร์เมื่อไม่ขยับเมาส์ (มิลลิวินาที) |

### Frontend Build-Time (`VITE_*` — เฉพาะค่า UI ที่ไม่ใช่ความลับ)

| ตัวแปร | ค่าเริ่มต้น | คำอธิบาย |
| :--- | :--- | :--- |
| `VITE_CURSOR_IDLE_MS` | `3000` | ระยะเวลาซ่อนเคอร์เซอร์อัตโนมัติบนหน้าจอ TV Launcher (มิลลิวินาที) |
| `VITE_APP_TITLE` | `"DSSI TV"` | ชื่อแบรนด์/Wordmark ที่แสดงบน Top Status Bar |

---

## Tech Stack

- **Desktop Framework:** [Tauri v2](https://v2.tauri.app/) (Rust Backend + WebView Frontend)
- **Frontend:** [Lit](https://lit.dev/) (Web Components + Reactive Controllers) + TypeScript + Vite
- **Backend / System Integration:** Rust (`axum`, `tokio`, `qrcode`, `rand::rngs::OsRng`, `tauri-plugin-global-shortcut`)
- **Streaming Runtime:** `google-chrome-stable` + optional `brave-browser` (Hybrid Kiosk Mode + Isolated `0700` Profiles)

---

## System Prerequisites (Ubuntu Linux)

### 1. ติดตั้ง Runtime สำหรับใช้งานจริง
ต้องติดตั้ง **Google Chrome Stable** (จำเป็นสำหรับ Widevine DRM บน Netflix และ DSSI Music):

```bash
wget -q -O - https://dl.google.com/linux/linux_signing_key.pub | sudo gpg --dearmor -o /usr/share/keyrings/google-chrome.gpg
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/google-chrome.gpg] http://dl.google.com/linux/chrome/deb/ stable main" | sudo tee /etc/apt/sources.list.d/google-chrome.list
sudo apt update && sudo apt install -y google-chrome-stable
```

*(ทางเลือก / Optional)* ติดตั้ง **Brave Browser** เพื่อให้ YouTube เปิดผ่าน Brave Shields สำหรับบล็อกโฆษณาอัตโนมัติ (หากไม่ติดตั้ง ระบบจะ fallback ไปใช้ Google Chrome):

```bash
sudo curl -fsSLo /usr/share/keyrings/brave-browser-archive-keyring.gpg https://brave-browser-apt-release.s3.brave.com/brave-browser-archive-keyring.gpg
echo "deb [signed-by=/usr/share/keyrings/brave-browser-archive-keyring.gpg] https://brave-browser-apt-release.s3.brave.com/ stable main" | sudo tee /etc/apt/sources.list.d/brave-browser-release.list
sudo apt update && sudo apt install -y brave-browser
```

เครื่องมือระบบที่ใช้ร่วมกัน (มีมากับ Ubuntu มาตรฐาน):
- `wpctl` (PipeWire) หรือ `pactl` (PulseAudio fallback) สำหรับ Audio Output & Input
- `nmcli` (NetworkManager) สำหรับจัดการ Wi-Fi
- `bluetoothctl` (BlueZ) และ `rfkill` สำหรับจัดการ Bluetooth
- `systemd-inhibit`
- `libxdo` / `xdotool` (สำหรับส่งปุ่มควบคุมจากรีโมทมือถือเข้า Chrome)
- *(ทางเลือก / Optional)* `cloudflared` หรือ `tailscale` (สำหรับออก **Public HTTPS URL** ให้ QR Code รีโมทใช้งานได้จากทุกเครือข่ายนอกวง Wi-Fi)

### 2. ติดตั้ง Build Dependencies สำหรับนักพัฒนา

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

- **Node.js** `v20+` และ `npm`
- **Rust** ผ่าน `rustup`

---

## การพัฒนา, ทดสอบ และ Build

```bash
# 1. ติดตั้ง Frontend Dependencies
npm install

# 2. รันโหมดพัฒนา (Tauri Dev Mode)
npm run tauri dev

# 3. ตรวจสอบ TypeScript + Frontend Build
npm run build

# 4. ตรวจสอบ Rust Clippy + Unit & Security Tests
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test

# 5. Build แพ็กเกจสำหรับติดตั้ง (.deb และ AppImage บน Ubuntu)
npm run tauri build

# 6. Build แพ็กเกจสำหรับ macOS Apple Silicon (.dmg บนเครื่อง macOS)
npm run build:macos
```

---

## ปุ่มควบคุมและคีย์ลัด (Keyboard Shortcuts)

| ปุ่มลัด | การทำงาน | ขอบเขต |
| :--- | :--- | :--- |
| `ArrowUp/Down/Left/Right` | เลื่อนสลับ Focus ระหว่างการ์ดแอปและปุ่มควบคุม | หน้า Home Launcher |
| `Enter` / `Space` | เปิดแอปหรือกดปุ่มที่กำลัง Focus อยู่ | หน้า Home Launcher |
| `R` | เปิดหน้าต่าง QR Code สำหรับเชื่อมสมาร์ทโฟนเป็นรีโมท | หน้า Home Launcher |
| `S` | เปิดหน้า System Settings แบบ Full-Screen (Audio / Wi-Fi / Bluetooth / Remote) | หน้า Home Launcher |
| `Alt+S` | สลับเปิด/ปิด Quick Settings (Full-Screen บน Home หรือ Slide-Over Overlay ทับแอปสตรีมมิ่ง) | **Global** (ใช้ได้ขณะดู YouTube/Netflix) |
| `F12` หรือ `Alt+Home` | ปิดแอปสตรีมมิ่งที่เปิดอยู่และกลับสู่หน้าหลักทันที | **Global** (ใช้ได้ขณะดู YouTube/Netflix) |
| `Ctrl+Q` หรือ `Q` | เปิดหน้าต่างยืนยันปิด Smart TV Launcher กลับสู่เดสก์ท็อป | หน้า Home Launcher |

> **หมายเหตุ:** ระบบจงใจไม่ใช้ปุ่ม `ESC` เป็นปุ่มกลับหน้าหลัก เพื่อไม่ให้ชนกับปุ่มย้อนกลับภายใน YouTube TV และ Netflix

---

## โครงสร้างโปรเจกต์ (Modular Clean Architecture)

```text
dssi-smart-tv/
├── .env.example                    # ตัวอย่าง Environment Variables (DSSI_* และ VITE_*)
├── docs/
│   ├── REQUIREMENT.md              # เอกสาร SRS ฉบับเต็ม
│   └── prototype/                  # ต้นแบบ UI หน้าทีวีและหน้ารีโมทมือถือ
├── src/                            # Frontend (Lit + TypeScript + Vite)
│   ├── config/env.ts               # Typed VITE_* environment loader
│   ├── types/index.ts              # Shared TypeScript interfaces & unions
│   ├── services/ipc.ts             # Typed Tauri IPC commands & event listeners
│   ├── controllers/                # Lit Reactive Controllers (Spatial Nav & Idle Cursor)
│   ├── styles/                     # Design tokens, global CSS & Shadow DOM reset
│   └── components/                 # Modular Lit Web Components
├── src-tauri/                      # Backend (Rust + Tauri v2)
│   ├── tauri.conf.json             # Fullscreen kiosk config & strict CSP
│   ├── capabilities/default.json   # Least-privilege Tauri v2 permissions
│   └── src/
│       ├── lib.rs & main.rs        # App builder, global shortcuts & shutdown hooks
│       ├── error.rs                # Unified safe AppError / AppResult
│       ├── config/                 # DSSI_* env validation & centralized constants
│       ├── commands/               # Separated #[tauri::command] handlers
│       ├── launcher/               # Chrome kiosk lifecycle, 0700 profile, lock & window focus
│       ├── audio/                  # PipeWire, PulseAudio & macOS audio modules (Output + Input) & validation
│       ├── network/                # Wi-Fi (`nmcli`) parser, SSID/password validation & zero-secret runner
│       ├── bluetooth/              # Bluetooth (`bluetoothctl` + `rfkill`) parser & strict MAC validator
│       ├── overlay/                # OverlayManager (Passive OSD HUD, Dual-Mode Settings & Smart Routing)
│       ├── inhibitor/              # systemd-inhibit / caffeinate guard
│       └── remote/                 # Hardened Axum HTTP/WS server, CSPRNG auth, rate limits, QR & key router
├── AGENTS.md                       # คู่มือสถาปัตยกรรมและกฎเหล็กสำหรับ AI Coding Agents
└── README.md                       # เอกสารแนะนำโปรเจกต์และการติดตั้ง
```
