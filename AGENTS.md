# AGENTS.md — AI Agent Development Guide

เอกสารนี้กำหนดบริบท สถาปัตยกรรม และกฎเหล็กสำหรับการพัฒนาโปรเจกต์ **DSSI Smart TV Launcher** เพื่อให้ AI Coding Agents ทำงานได้สอดคล้องกับความต้องการของระบบโดยไม่เกิดบั๊กด้าน Process Lifecycle, Window Focus หรือ UX บนโหมดทีวี

ก่อนเริ่มเขียนโค้ดหรือแก้ไขฟีเจอร์ใดๆ **ให้อ่านเอกสารต้นฉบับที่ [`docs/REQUIREMENT.md`](docs/REQUIREMENT.md) เสมอ**

---

## 1. Project Summary & Stack

- **เป้าหมาย:** แอปพลิเคชัน Smart TV Launcher (Big Picture Mode / 10-foot UI) บน Ubuntu Linux สำหรับเปิดใช้งาน YouTube TV และ Netflix แบบเต็มจอเสมือนสมาร์ททีวี (ขอบเขต MVP ครอบคลุมเฉพาะตัวแอป ไม่รวมสคริปต์ตั้งค่า User Session ของ Ubuntu)
- **Frontend:** **Lit** (`LitElement` Web Components) + **TypeScript** + **Vite**
- **Backend:** **Tauri v2** + **Rust**
- **Target OS:** Ubuntu Linux (ใช้ `google-chrome-stable`, PipeWire `wpctl` / fallback `pactl`, และ `systemd-inhibit`)

---

## 2. Target Directory Architecture

เมื่อทำการ Scaffold หรือขยายโปรเจกต์ ให้ยึดโครงสร้างดังนี้:

```text
dssi-smart-tv/
├── docs/
│   └── REQUIREMENT.md          # Source of Truth ของ SRS & IPC Contract
├── index.html                  # Entry HTML ของ Tauri WebView
├── package.json                # Vite + Lit + @tauri-apps/api scripts & deps
├── tsconfig.json               # TypeScript config (เปิด experimentalDecorators สำหรับ Lit หากใช้ decorators)
├── vite.config.ts              # Vite config สำหรับ Tauri v2
├── src/
│   ├── main.ts                 # Entry point โหลด root Lit component
│   ├── ipc.ts                  # Typed wrapper สำหรับ Tauri invoke() และ listen()
│   ├── styles/                 # Global styles / CSS variables สำหรับ 10-foot TV UI + cursor hiding
│   └── components/
│       ├── tv-app.ts           # Root shell จัดการ keyboard spatial nav, idle cursor, IPC state
│       ├── status-bar.ts       # นาฬิกา, สถานะเสียง/Audio Sink, คำใบ้ปุ่มลัด, ปุ่ม Exit
│       └── app-card.ts         # การ์ดแอปขนาดใหญ่ (YouTube, Netflix) พร้อม Focus/Loading states
└── src-tauri/
    ├── Cargo.toml              # Rust dependencies (tauri v2, tauri-plugin-global-shortcut, libc/nix ฯลฯ)
    ├── tauri.conf.json         # fullscreen: true, decorations: false, bundle targets: deb, appimage
    ├── capabilities/
    │   └── default.json        # Tauri v2 permissions (core:window, global-shortcut ฯลฯ)
    └── src/
        ├── main.rs / lib.rs    # Tauri builder, state registration, global shortcuts, exit cleanup hooks
        ├── app_launcher.rs     # จัดการ spawn/kill/monitor โปรเซส google-chrome-stable
        ├── audio.rs            # เรียกใช้งาน wpctl (และ fallback pactl) อ่าน/ปรับเสียงและสลับ HDMI sink
        └── inhibitor.rs        # จัดการโปรเซส systemd-inhibit ตลอดอายุการทำงานของแอป
```

---

## 3. Critical Architectural Rules (กฎเหล็กที่ห้ามละเมิด)

### 3.1 Process Management (`google-chrome-stable`)
1. **Single Active App Guarantee (`FR-2.1`):**
   - เก็บ Handle/PID ของโปรเซส Chrome ไว้ใน Managed State ของ Tauri (เช่น `Arc<Mutex<Option<ActiveAppProcess>>>`)
   - ก่อนเปิดแอปใหม่ ต้องเช็คและปิดโปรเซสเก่าให้จบก่อนเสมอ
2. **Isolated Chrome Profile (`FR-2.4`):**
   - **บังคับส่ง** `--user-data-dir=<HOME>/.local/share/smarttv-launcher/chrome-profile` ทุกครั้งที่สั่งรัน Chrome
   - *ทำไมจึงสำคัญมาก:* หากไม่แยก `--user-data-dir` เวลาเครื่องผู้ใช้เปิด Chrome ปกติทิ้งไว้ โปรเซสใหม่จะส่งคำสั่งเปิดแท็บไปให้ Chrome ตัวเดิมแล้วปิดตัวเองทันที ทำให้ Rust เสีย `Child` PID และสั่งปิดแอปด้วยปุ่มลัดไม่ได้!
3. **App-Specific URLs, Flags & User-Agent (`FR-2.2`, `FR-2.3`, `FR-2.4`):**
   - ใช้ไบนารี `google-chrome-stable` เป็นหลัก (อาจ fallback เช็ค `google-chrome` หากจำเป็น แต่ห้ามใช้ Chromium ที่ไม่มี Widevine สำหรับ Netflix)
   - Chrome Flags พื้นฐานที่ใช้ร่วมกัน:
     - `--kiosk`
     - `--no-first-run`
     - `--no-default-browser-check`
     - `--disable-session-crashed-bubble`
     - `--autoplay-policy=no-user-gesture-required`
   - **YouTube:** เปิด `https://www.youtube.com/tv` **พร้อมแนบ `--user-agent=...` ของ Smart TV** (เช่น SmartTV / Cobalt / Tizen UA ที่ YouTube TV รองรับ) เพื่อให้ได้ UI แบบ Leanback ควบคุมด้วยปุ่มลูกศร 100%
   - **Netflix:** เปิด `https://www.netflix.com` โดย **ไม่ปลอมเป็น Smart TV UA** (ใช้ Default Chrome Linux UA เพื่อให้เล่นผ่าน HTML5 + Widevine DRM ได้ปกติไม่ติด Error)
4. **Graceful Kill & External Exit Detection (`FR-2.5`):**
   - เวลาสั่งปิดแอปสตรีมมิ่ง ให้ส่งสัญญาณ `SIGTERM` (เช่นผ่าน `libc::kill(pid, libc::SIGTERM)`) เพื่อให้ Chrome บันทึก Session/Cookies ลงดิสก์อย่างปลอดภัย (อาจมี timeout สั้นๆ ก่อน `SIGKILL` หากโปรเซสค้างไม่ยอมปิด)
   - ต้องมี Background Watcher (Thread หรือ Async Task) คอย `wait()` โปรเซสลูก เพื่อตรวจจับกรณีที่ผู้ใช้ปิด Chrome จากภายนอก (เช่น `Alt+F4`) แล้วทำการ:
     1. เคลียร์สถานะ Active App ใน State
     2. Emit event `app-state-changed` แจ้ง Frontend ให้ปลดล็อกปุ่ม Loading/Active
     3. ดึงหน้าต่าง Tauri กลับมา Focus (`window.set_focus()`)

### 3.2 Global Shortcuts & Keyboard Navigation
1. **ห้ามดักปุ่ม `ESC` เป็น Global Shortcut เด็ดขาด (`FR-2.5`):**
   - ทั้ง YouTube TV และ Netflix ใช้ปุ่ม `ESC` / `Backspace` สำหรับกดย้อนกลับภายในแอป
   - ให้ลงทะเบียน Global Shortcut เฉพาะ `F12` และ `Alt+Home` เพื่อเรียกคำสั่งปิดแอปสตรีมมิ่งและกลับสู่หน้า Home
2. **Exit Shortcut (`FR-1.5`):**
   - ปุ่ม `Ctrl+Q` หรือปุ่ม `Q` สำหรับออกจากโปรแกรม Launcher **ควรทำงานเฉพาะเมื่อหน้าต่าง Launcher มี Focus อยู่เท่านั้น** (Local Shortcut บน Frontend) ไม่ควรตั้งปุ่ม `Q` เดี่ยวๆ เป็น Global Shortcut เพราะจะชนเวลาผู้ใช้พิมพ์ค้นหาหนังใน YouTube/Netflix
3. **10-Foot Spatial Navigation & Focus Persistence (`FR-1.3`):**
   - หน้า Home ต้องมีสถานะ Focus เริ่มต้นที่การ์ดแรกเสมอทันทีที่เปิดโปรแกรม
   - จัดการ Focus State ใน Lit อย่างชัดเจน (`ArrowLeft`, `ArrowRight`, `Enter`, `Space`) โดยที่การคลิกพื้นที่ว่างหรือการขยับเมาส์ผ่านต้อง **ไม่ทำให้ Focus หลุดหาย**
4. **Cursor Auto-Hide (`NFR-2`):**
   - บนหน้า Launcher หากไม่มีอีเวนต์ `mousemove` / `mousedown` เกิน **3,000 ms** ให้ซ่อนเคอร์เซอร์ (`cursor: none` บน root container/body) และแสดงกลับมาทันทีที่ขยับเมาส์

### 3.3 OS Integration & Clean Shutdown
1. **Screen Sleep Inhibition (`FR-3.1`):**
   - เมื่อเริ่มต้นแอป Tauri ให้ spawn โปรเซส `systemd-inhibit --what=idle:sleep --who="DSSI Smart TV" --why="Smart TV Mode Active" --mode=block sleep infinity` (หรือวิธีที่เทียบเท่าซึ่งผูกอายุไว้กับ Child Process) เก็บไว้ใน State
2. **Audio Control via PipeWire (`FR-3.2`):**
   - ใช้คำสั่ง `wpctl` เป็นหลัก (เช่น `wpctl get-volume @DEFAULT_AUDIO_SINK@`, `wpctl set-volume @DEFAULT_AUDIO_SINK@ <val>`, `wpctl status`, `wpctl set-default <id>`)
   - เขียน Parser ให้ทนทานต่อการเปลี่ยนแปลงช่องว่างหรือข้อความ และจัดการ Error อย่างปลอดภัยหากเครื่องเป้าหมายไม่มีอุปกรณ์เสียงบางชนิด (สามารถทำ fallback ไปยัง `pactl` ได้ถ้าเหมาะสม)
3. **Zero Zombie / Orphan Processes (`NFR-3`):**
   - ดักจับทั้งคำสั่ง `quit_launcher` และ Tauri Lifecycle Hook ตอนปิดโปรแกรม (`RunEvent::Exit` / `WindowEvent::Destroyed`) เพื่อส่งสัญญาณปิดและ `wait()` เก็บกวาดทั้งโปรเซส `google-chrome-stable` และ `systemd-inhibit` ทุกครั้ง

### 3.4 Window & Packaging Config (`NFR-1`, `NFR-4`)
- ใน `src-tauri/tauri.conf.json`:
  - ตั้งค่าหน้าต่างหลักเป็น `"fullscreen": true` และ `"decorations": false`
  - ตั้งค่า `bundle.targets` ให้ครอบคลุม `["deb", "appimage"]`
- ตรวจสอบ `src-tauri/capabilities/default.json` ให้เปิดสิทธิ์ที่จำเป็นสำหรับ Tauri v2 (เช่น window focus permissions และ `global-shortcut:allow-...`)

---

## 4. Tauri IPC Contract Reference

ใช้ชื่อคำสั่งและโครงสร้างข้อมูลให้ตรงตามตารางนี้ (ตรวจสอบ `camelCase` vs `snake_case` ของ arguments ใน Tauri v2 ให้ตรงกันทั้งฝั่ง `ipc.ts` และ `#[tauri::command]`):

- `launch_app({ appId: "youtube" | "netflix" }) -> Result<(), String>`
- `close_active_app() -> Result<(), String>`
- `get_audio_status() -> Result<AudioStatus, String>`
  - แนะนำโครงสร้าง `AudioStatus`: `{ volume: u8, muted: bool, sinks: Vec<{ id: String, name: String, isDefault: bool }> }`
- `set_volume({ volume: u8 }) -> Result<(), String>` *(0–100)*
- `set_audio_sink({ sinkId: String }) -> Result<(), String>`
- `quit_launcher() -> Result<(), String>`
- **Event (`Backend -> Frontend`):** `app-state-changed` พร้อม payload `{ activeApp: "youtube" | "netflix" | null }`

---

## 5. Verification Checklist สำหรับ Agent ก่อนส่งมอบงาน

ทุกครั้งที่เพิ่มหรือแก้ไขโค้ด ให้ตรวจสอบรายการต่อไปนี้:
1. **Frontend Typecheck & Build:** รัน `npm run build` (รวม `tsc --noEmit`) ผ่านโดยไม่มี Error
2. **Rust Check & Clippy:** รัน `cargo check` และ `cargo clippy` ใน `src-tauri/` ผ่านโดยไม่มี Error หรือ Warning สำคัญ
3. **Lifecycle Safety Review:** ตรวจสอบโค้ดทุกจุดที่ `Command::new(...).spawn()` ว่ามีการเก็บ `Child` handle, มีการ `wait()` เพื่อกัน Zombie Process และถูกสั่งปิดใน Cleanup path ตอนออกจากแอปครบถ้วน
4. **Shortcut Safety Review:** ยืนยันว่าไม่มีการผูกปุ่ม `ESC` หรือปุ่มตัวอักษรเดี่ยวๆ เป็น Global Shortcut ที่ไปรบกวนการใช้งานขณะเปิด Chrome
