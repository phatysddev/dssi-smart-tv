# Software Requirements Specification (SRS) — Smart TV Launcher (MVP)

เอกสารระบุความต้องการของระบบฉบับกระชับสำหรับ **DSSI Smart TV Launcher (Big Picture Mode)** พัฒนาบนเทคโนโลยี **Tauri v2 + Lit + Rust** สำหรับระบบปฏิบัติการ Ubuntu Linux (และรองรับการพอร์ตสู่ macOS Apple Silicon)

> **ขอบเขตของเอกสาร (Scope):** เอกสารนี้ครอบคลุมเฉพาะตัวแอปพลิเคชัน Smart TV Launcher และเซิร์ฟเวอร์รีโมทภายในเครือข่ายท้องถิ่น (Application Layer, Embedded LAN Remote Server & OS Command Integration) ยังไม่รวมส่วนการตั้งค่า Ubuntu User Session หรือ Auto-login ระดับ OS

---

## 1. System Prerequisites (สิ่งที่เครื่องต้องมีเพื่อ Build & Run แอป)

ก่อนรันหรือ Build ตัวแอปพลิเคชัน เครื่องเป้าหมายและเครื่องพัฒนาต้องติดตั้ง Dependencies พื้นฐานดังนี้:

### 1.1 Runtime Dependencies (เครื่องใช้งานจริง)
- **Streaming Runtime:** `google-chrome-stable` (จำเป็น) และ `brave-browser` *(ทางเลือก / Optional สำหรับบล็อกโฆษณา YouTube)*
  - *เหตุผล:* ใช้โหมด **Hybrid Browser** — จำเป็นต้องใช้ Google Chrome แท้สำหรับ **Widevine DRM** บน Netflix (และ DSSI Music) และใช้ **Brave Browser** เป็นตัวเลือกหลักสำหรับ YouTube เพื่อเปิดใช้ Brave Shields บล็อกโฆษณาอัตโนมัติ (หากไม่ได้ติดตั้ง Brave ระบบจะ fallback ไปใช้ Google Chrome โดยอัตโนมัติ)
- **System CLI & Input Libraries (มีติดมากับ Ubuntu มาตรฐาน):**
  - `wpctl` (PipeWire) หรือ `pactl` (PulseAudio fallback) สำหรับอ่านค่า ปรับระดับเสียง และสลับช่องสัญญาณเสียงทั้ง Output Sink (เช่น HDMI) และ Input Source (ไมโครโฟน)
  - `nmcli` (NetworkManager) สำหรับอ่านสถานะ สแกน เชื่อมต่อ และเปิด/ปิด Wi-Fi
  - `bluetoothctl` (BlueZ) และ `rfkill` สำหรับจัดการเปิด/ปิด สแกน จับคู่ และเชื่อมต่ออุปกรณ์ Bluetooth
  - `systemd-inhibit` สำหรับป้องกันหน้าจอดับหรือเข้าโหมดพักหน้าจอ (Screen Blank / Sleep)
  - `libxdo` / `xdotool` (หรือ OS Input Synthesis API) สำหรับส่งปุ่มควบคุมจากรีโมทมือถือไปยังหน้าต่าง Chrome ขณะเล่นสตรีมมิ่ง

### 1.2 Build Toolchain (เครื่องนักพัฒนา)
- **Frontend:** Node.js (`v20+`) พร้อม Package Manager (`npm` หรือ `pnpm`) สำหรับ Vite + Lit + TypeScript
- **Backend:** Rust Toolchain (`rustup`, `cargo`, `rustc`)
- **Tauri v2 Linux Dependencies:**
  - `libwebkit2gtk-4.1-dev`
  - `build-essential`
  - `curl`, `wget`, `file`
  - `libxdo-dev`
  - `libssl-dev`
  - `libayatana-appindicator3-dev`
  - `librsvg2-dev`

---

## 2. Functional Requirements (ความสามารถของแอป MVP)

### FR-1: หน้าจอ Home Launcher (Frontend — Lit)
- **FR-1.1 App Cards:**
  - แสดงการ์ดแอปพลิเคชันหลัก 3 ตัวขนาดใหญ่แบบ 3 คอลัมน์สมดุล อ่านง่ายจากระยะไกลแบบ **10-foot UI** ได้แก่ **YouTube**, **Netflix** และ **DSSI Music**
- **FR-1.2 Top Status Bar:**
  - แสดงปุ่ม **รีโมทมือถือ (Mobile Remote)** พร้อมตัวบ่งชี้สถานะเมื่อมีสมาร์ทโฟนเชื่อมต่ออยู่ (สำหรับกดเปิดดู QR Code)
  - แสดงสถานะระดับเสียง และช่องสัญญาณเสียงปัจจุบัน (Audio Output Sink)
  - แสดงปุ่ม **ตั้งค่า (Settings)** (ไอคอนเฟือง + คำว่า `ตั้งค่า`) สำหรับเข้าสู่หน้าตั้งค่าระบบเต็มจอ (รองรับคีย์ลัด `S` บนหน้า Home)
  - แสดงเวลาปัจจุบัน (นาฬิกาดิจิทัลอัปเดตอัตโนมัติ) และปุ่มออกจากโหมดทีวี
  - แสดงคำใบ้ปุ่มลัดบนมุมจออย่างชัดเจน (เช่น `F12 กลับหน้าหลัก`, `R รีโมท`, `S ตั้งค่า`, `Q ออก`)
- **FR-1.3 Spatial / Keyboard Navigation:**
  - กด `ArrowLeft` / `ArrowRight` / `ArrowUp` / `ArrowDown` เพื่อเลื่อนสลับ Focus ระหว่างการ์ดและปุ่มควบคุมหลัก พร้อมเอฟเฟกต์ขยายขนาด (Scale) หรือขอบเรืองแสง (Glow/Highlight) ที่สังเกตเห็นได้ชัดเจน
  - **Focus Persistence:** สถานะ Focus ของคีย์บอร์ดต้องไม่หลุดหาย แม้ผู้ใช้จะขยับเมาส์หรือคลิกโดนพื้นที่ว่างบนหน้าจอ
  - กด `Enter` หรือ `Space` (หรือคลิกเมาส์ซ้าย) บนการ์ดหรือปุ่มที่เลือกอยู่เพื่อสั่งงาน
- **FR-1.4 Loading / Active State:**
  - เมื่อสั่งเปิดแอป ต้องแสดงสถานะกำลังโหลด/เปิดแอป และล็อกปุ่มชั่วคราวเพื่อป้องกันการกดรัวซ้ำ (Debounce / Launch Lock)
  - ซ่อนสถานะกำลังเปิดและคืนค่าปุ่มให้พร้อมใช้งานทันทีเมื่อผู้ใช้กลับเข้ามาสู่หน้า Launcher
- **FR-1.5 Exit Launcher:**
  - มีปุ่มออกจากโปรแกรมบนมุมหน้าจอ (ปุ่ม Power/Exit) และรองรับคีย์ลัด (`Ctrl+Q` หรือปุ่ม `Q` เมื่ออยู่บนหน้า Home) เพื่อเปิดหน้าต่างยืนยันสั่งปิดโปรแกรม Launcher กลับสู่เดสก์ท็อปปกติ

### FR-2: การจัดการแอปสตรีมมิ่ง (Backend — Rust Process Manager)
- **FR-2.1 Single Active App Guarantee:**
  - ในเวลาเดียวกันสามารถรันโปรเซส Chrome ของแอปสตรีมมิ่งได้เพียง **1 แอปเท่านั้น**
  - หากมีแอปเก่าเปิดค้างอยู่ ระบบต้องสั่งปิดโปรเซสตัวเก่าให้เรียบร้อยก่อนเริ่มเปิดแอปใหม่เสมอ
- **FR-2.2 Launch YouTube (Leanback TV Mode + Optional Brave Ad-Blocking):**
  - ค้นหา **Brave Browser** ก่อน (`DSSI_BRAVE_BIN` -> `brave-browser` / `brave-browser-stable`) เพื่อเปิด URL `https://www.youtube.com/tv` พร้อม **Brave Shields** บล็อกโฆษณาอัตโนมัติ (หากเครื่องไม่ได้ติดตั้ง Brave จะ fallback ไปใช้ `google-chrome-stable` อัตโนมัติ)
  - แนบ `--user-agent` เป็น Smart TV User-Agent เพื่อให้ YouTube แสดงผลโหมด Leanback TV ที่ควบคุมด้วยปุ่มลูกศรและรีโมทได้ 100%
  - แนบ `--lang=th`, ตั้งค่า `intl.accept_languages = "th-TH,th,en-US,en"` ใน `<profile_dir>/Default/Preferences` แบบ non-destructive และเปิด Loopback-only `--remote-debugging-port=0` เพื่อฉีด `youtube_keyboard_lang.js` เฉพาะ `https://*.youtube.com/*` จำกัดภาษาของแป้นพิมพ์ค้นหา (Search Keyboard) ให้สลับใช้ได้เฉพาะภาษาไทย (`th`) และภาษาอังกฤษ (`en`) เท่านั้น
- **FR-2.3 Launch Netflix (Hybrid 10-Foot Spatial Navigation + Widevine DRM):**
  - สั่งรัน `google-chrome-stable` เปิด URL `https://www.netflix.com` (ใช้ User-Agent มาตรฐานของ Chrome โดย**ห้ามปลอม UA** เพื่อให้รองรับ Widevine DRM เต็มรูปแบบ)
  - เมื่อเปิดใช้งาน `DSSI_NETFLIX_SPATIAL_NAV=true` (ค่าเริ่มต้น) ระบบจะแนบ `--remote-debugging-port=0` (ผูกเฉพาะ Loopback `127.0.0.1` พอร์ตชั่วคราวผ่านไฟล์ `DevToolsActivePort` ในโปรไฟล์สิทธิ์ `0700` ไม่เปิดพอร์ตออก LAN และไม่เปิด `--remote-allow-origins`) เพื่อฉีดสคริปต์ **10-Foot Spatial Navigation Engine** เฉพาะโดเมน `https://*.netflix.com/*` ผ่าน `Page.addScriptToEvaluateOnNewDocument` และ `Runtime.evaluate`:
    - รองรับ 2D Nearest-Neighbor Spatial Navigation บนหน้าเลือกโปรไฟล์ หน้าเลือกปกหนัง พร้อมกรอบ Focus สีขาวขอบมน Minimal เลื่อนหน้าจอ (`scrollIntoView`) และกดลูกศรเลื่อนแถว Carousel (`.handleNext` / `.handlePrev`) อัตโนมัติเมื่อสุดขอบจอ
    - รองรับ Input Field Safety (ไม่แย่งปุ่มลูกศรขณะพิมพ์ใน `<input>` / `<textarea>`) และ Modal Focus Trap (จำกัดกรอบ Focus ใน `.previewModal--wrapper` / `[role="dialog"]` พร้อมโฟกัสปุ่ม **"เล่น"** ทันที)
    - บนหน้าเล่นวิดีโอ (`/watch/*`) ซ่อนกรอบ Focus อัตโนมัติ และให้กด `OK` (`Enter`) กดปุ่มชั่วคราว **Skip Intro / Skip Recap / Next Episode** (`[data-uia*="skip"]`, `[data-uia*="next-episode"]`) ได้ทันที รวมถึงซ่อนกรอบ Focus อัตโนมัติเมื่อขยับเมาส์จริงในโหมดเคอร์เซอร์
- **FR-2.4 Launch DSSI Music (LAN Kiosk Jukebox + Smart Service Discovery):**
  - เชื่อมต่อหรือสตาร์ทบริการ **DSSI Music Jukebox** (FastAPI + `mpv`) อัตโนมัติผ่าน `music_service.rs`:
    - หากกำหนด `DSSI_MUSIC_URL` (ต้องผ่านการตรวจสอบว่าขึ้นต้นด้วย `http://` หรือ `https://` เท่านั้น ป้องกัน scheme injection): เปิด `<DSSI_MUSIC_URL>/tv` โดยตรงโดยไม่ spawn backend ภายในเครื่อง
    - โหมดท้องถิ่น (Local LAN): ตรวจสอบสุขภาพ `http://127.0.0.1:<DSSI_MUSIC_PORT>/api/health` ก่อน หากมีบริการรันอยู่แล้ว (เช่น `jukebox.service`) ให้ใช้งานทันทีโดยไม่ spawn ซ้ำ แต่หากยังไม่รันและ `DSSI_MUSIC_AUTO_START=true` ให้ Rust spawn `.venv/bin/uvicorn` จาก `DSSI_MUSIC_DIR/backend` ผ่าน dedicated process-lifetime OS spawner thread (พร้อม `sanitize_child_env`, `process_group(0)` และ `PR_SET_PDEATHSIG` บน Linux เพื่อไม่ให้ worker thread ชั่วคราวที่จบงานส่ง `SIGTERM` ฆ่าโปรเซสก่อนเวลา) รอจน health-check ผ่านแล้วเปิด `google-chrome-stable` โหมด `--kiosk` ไปยัง `http://<LAN_IP>:<DSSI_MUSIC_PORT>/tv` (ใช้ LAN IPv4 จาก `detect_local_ipv4()` ห้ามใช้ `127.0.0.1` เพื่อให้ QR Code ขอเพลงบนจอทีวีสแกนจากมือถือได้จริง) โดย**ไม่ปลอม UA** และ**ไม่เปิด `--remote-debugging-port`**
    - **Audio Clash Prevention:** เมื่อปิดหน้าจอ DSSI Music หรือสลับไปยัง YouTube/Netflix ระบบต้องสั่งพัก `mpv` ผ่าน Unix IPC socket (`/tmp/mpv-jukebox.sock`) และหยุดโปรเซส `uvicorn` ที่ Launcher เป็นผู้ spawn ไว้ทันที เพื่อป้องกันเสียงเพลงตีกันกับแอปสตรีมมิ่ง
- **FR-2.5 Isolated TV Browser Profile:**
  - บังคับระบุ `--user-data-dir` แยกตามชนิดเบราว์เซอร์ (สิทธิ์ `0700` เฉพาะเจ้าของบัญชี) ออกจากโปรไฟล์เบราว์เซอร์หลักของผู้ใช้บนเครื่อง:
    - Google Chrome: `~/.local/share/smarttv-launcher/chrome-profile` (หรือ `DSSI_CHROME_PROFILE_DIR`)
    - Brave Browser: `~/.local/share/smarttv-launcher/brave-profile` (หรือ `DSSI_BRAVE_PROFILE_DIR`)
    1. เพื่อจดจำสถานะการ Login ของ YouTube และ Netflix แยกเป็นสัดส่วนสำหรับโหมดทีวี และไม่ให้ฐานข้อมูลของ Chrome กับ Brave ชนกัน
    2. เพื่อให้โปรเซสเบราว์เซอร์รันแยกเป็นอิสระ ทำให้ฝั่ง Rust ถือครอง `Child` PID ได้อย่างแม่นยำ ไม่ถูกส่งต่อ (Delegate) ไปรวมกับหน้าต่างเดิมของระบบแล้วจบโปรเซสตัวเองทิ้ง
  - แนบ Browser Flags สำหรับโหมดทีวี:
    - `--kiosk`
    - `--no-first-run`
    - `--no-default-browser-check`
    - `--disable-session-crashed-bubble`
    - `--autoplay-policy=no-user-gesture-required`
    - `--disable-sync`, `--disable-default-apps`, `--no-pings`, `--disable-breakpad` *(และ `--disable-background-networking` เฉพาะ Google Chrome; ยกเว้นเมื่อรัน Brave เพื่อให้ Brave Shields อัปเดต Adblock Filter Lists ได้อัตโนมัติ โดยไม่ปิด Hardware Video Decoding และไม่กระทบ Widevine CDM / EME DRM)*
    - `--password-store=basic` *(เฉพาะ Linux เพื่อป้องกันหน้าต่าง GNOME Keyring / `gcr-prompter` ถามรหัสผ่านทับหน้าจอ Kiosk บนบัญชี Auto-Login หรือไม่มีรหัสผ่าน โดยยังคงสิทธิ์โฟลเดอร์โปรไฟล์ `0700`)*
### FR-2.6 Return to Home (Kill Active App & Background Power/CPU Saving):
  - ลงทะเบียน Global Shortcut ได้แก่ `F12`, `Alt+Home` (กลับหน้าหลัก) และ `Alt+S` (สลับเปิด/ปิดหน้าต่างตั้งค่าแบบ Dual-Mode)
  - **ข้อห้ามสำคัญ:** **ห้ามใช้ปุ่ม `ESC`** หรือตัวอักษรเดี่ยวเป็น Global Shortcut เด็ดขาด เนื่องจากชนกับปุ่มย้อนกลับภายในเว็บแอป YouTube TV และ Netflix
  - เมื่อเปิดแอปสตรีมมิ่งสำเร็จ Frontend จะหยุด CSS animations และ timers เมื่อ `activeApp !== null` (และบน macOS ฝั่ง Rust จะซ่อนหน้าต่างหลักเพิ่มเติม; บน Linux X11/GTK คงหน้าต่างหลักไว้ใต้เบราว์เซอร์เต็มจอเพื่อป้องกัน `tao` panic) โดยยังคงการทำงานของ Global Shortcuts และ Mobile Web Remote ตามปกติ
  - เมื่อกดปุ่มลัด `F12` / `Alt+Home` (หรือกดปุ่ม `Home` บนรีโมทมือถือ) ให้ฝั่ง Rust ปิด Overlay (หากเปิดอยู่), ส่งสัญญาณ `SIGTERM` ไปปิดโปรเซสเบราว์เซอร์อย่างนุ่มนวล จากนั้นเรียก `focus_main_window` เพื่อตรวจสอบสถานะและคืน Focus (`set_focus()`) กลับมายังหน้าต่าง Tauri อย่างปลอดภัย
  - หากหน้าต่าง Chrome ถูกปิดจากภายนอก (เช่น ผู้ใช้กด `Alt+F4`) ฝั่ง Rust ต้องตรวจจับการจบโปรเซสได้อัตโนมัติ อัปเดตสถานะภายใน แจ้งเตือน Frontend และคืน Focus กลับมายังหน้าต่าง Launcher ได้ตามปกติ

### FR-3: การควบคุมระบบ (Backend — Rust OS Integration)
- **FR-3.1 Prevent Screen Blank / Sleep:**
  - ทันทีที่เปิดแอป Launcher ให้ฝั่ง Rust สั่งรัน `systemd-inhibit --what=idle:sleep ...` ผูกไว้กับอายุการทำงานของโปรแกรม เพื่อป้องกันไม่ให้หน้าจอดับหรือเครื่องหลับระหว่างดูหนังหรือเปิดหน้า Home ค้างไว้ และคืนค่าปกติทันทีเมื่อปิดแอป Launcher
- **FR-3.2 Audio Output & Input Control:**
  - สามารถอ่านค่าระดับเสียง Output/Input ปัจจุบัน รายชื่อ Audio Sinks และ Input Sources (ไมโครโฟน) ปรับเพิ่ม/ลดเสียง สลับ Mute และสลับอุปกรณ์ Output/Input หลักผ่าน `wpctl` ของ PipeWire (พร้อม fallback `pactl`) หรือ `osascript`/`SwitchAudioSource` บน macOS
- **FR-3.3 Wi-Fi & Bluetooth System Settings (`nmcli` / `bluetoothctl`):**
  - **Wi-Fi:** อ่านสถานะเปิด/ปิด Wi-Fi, ชื่อเครือข่ายปัจจุบัน, IP Address, สแกนเครือข่ายรอบข้าง, เปิด/ปิดสวิตช์ Wi-Fi, เชื่อมต่อเครือข่ายที่บันทึกไว้หรือกรอกรหัสผ่านใหม่ (รองรับทั้งคีย์บอร์ดทีวี, On-Screen Keyboard และส่งรหัสจากมือถือโดยไม่ log รหัสผ่าน) และตัดการเชื่อมต่อ โดย validate `SSID` ห้ามขึ้นต้นด้วย `-`
  - **Bluetooth:** อ่านสถานะเปิด/ปิด (พร้อม `rfkill unblock bluetooth`), สแกนหาอุปกรณ์รอบข้างแบบไม่บล็อกเธรดหลัก, จับคู่/เชื่อมต่อ/ตัดการเชื่อมต่อ โดย validate MAC Address ด้วยรูปแบบ `^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$` เท่านั้น
- **FR-3.4 On-Screen Display (OSD) HUD & Dual-Mode Settings Overlay (`overlay` Window):**
  - สร้างหน้าต่าง Tauri โปร่งใส `label: "overlay"` (`transparent: true`, `decorations: false`, `alwaysOnTop: true`, `skipTaskbar: true`) เพื่อแสดงทับเหนือ Chrome Kiosk
  - **Passive HUD Pill (มุมขวาบน):** แสดงนาน ~`1.8 วินาที` แล้วจางหายเมื่อกด `Vol +`/`Vol -`, `Mute`, สลับช่องเสียง, เชื่อมต่อรีโมทใหม่ หรือ `Play/Pause` (ห้ามแสดงบนปุ่มทิศทางหรือการขยับเมาส์) โดยตั้ง `set_ignore_cursor_events(true)` และ `set_focusable(false)` ไม่แย่ง Focus จาก Chrome และเรียก `window.hide()` ทันทีเมื่อหมดเวลา
  - **Dual-Mode Settings:** เมื่ออยู่หน้า Home (`activeApp == null`) เปิดเป็น **Full-Screen 2-Column Settings** (หมวด `เสียง`, `Wi-Fi`, `Bluetooth`, `รีโมทมือถือ`) และเมื่อเปิดแอปสตรีมมิ่งอยู่ (`activeApp != null`) เปิดเป็น **Slide-Over Quick Settings Overlay** (~`420px` ชิดขวา) พร้อม Smart Remote Routing ส่งปุ่ม D-Pad ไปควบคุม Overlay เท่านั้นจนกว่าจะปิด Overlay แล้วคืน Focus กลับ Chrome ทันทีโดยไม่ปิดหนัง

### FR-4: รีโมทควบคุมผ่านสมาร์ทโฟนด้วยการสแกน QR Code (Mobile Web Remote)
- **FR-4.1 Embedded Remote Server, Public Tunnel & Session Token (Backend — Rust):**
  - เมื่อเริ่มต้นแอป ฝั่ง Rust จะเปิด HTTP + WebSocket Server (`0.0.0.0:<PORT>` เช่นพอร์ต `8765` หรือพอร์ตว่างอัตโนมัติ) โดยไม่ต้องติดตั้งแอปเพิ่มเติมบนสมาร์ทโฟน
  - **Public URL Support (`DSSI_REMOTE_TUNNEL` / `DSSI_REMOTE_PUBLIC_URL`):** รองรับการออก Public HTTPS URL อัตโนมัติผ่าน **Cloudflare Quick Tunnel** (`cloudflared`) หรือ **Tailscale Funnel** (`tailscale`) รวมถึงกำหนด URL คงที่ผ่าน `DSSI_REMOTE_PUBLIC_URL` โดยสร้าง QR Code เป็น Public URL (`https://<tunnel>/?t=<TOKEN>`) ทันทีที่เชื่อมต่อสำเร็จ (หรือใช้ Local LAN IPv4 `http://<LAN_IP>:<PORT>/?t=<TOKEN>` เป็นพื้นฐาน/fallback เมื่อ tunnel ปิดอยู่หรือไม่พร้อมใช้งาน) พร้อมปิด tunnel subprocess อย่างสะอาดเมื่อปิดแอป
  - สุ่มสร้าง **Session Pairing Token (`t`)** ด้วย CSPRNG และตรวจสอบ `Host` / `Origin` ทั้ง LAN และ Public URL เพื่อป้องกันบุคคลอื่นส่งคำสั่งรบกวน
  - รองรับการสั่ง **สุ่มรหัสใหม่ (Regenerate Token)** เพื่อตัดการเชื่อมต่ออุปกรณ์เดิมทั้งหมดและออก QR Code ชุดใหม่ได้ทันที
- **FR-4.2 QR Code Pairing Sheet บนหน้าจอ TV Launcher (Frontend — Lit):**
  - ผู้ใช้สามารถเปิดหน้าต่างจับคู่รีโมทได้จากปุ่ม **รีโมท** บน Top Status Bar, แท็บ **รีโมท** ใน Settings หรือกดปุ่มลัด `R` บนหน้า Home
  - แสดง **QR Code ความคมชัดสูง** (สร้างแบบ Offline SVG จาก Public URL เมื่อ tunnel พร้อม หรือ LAN URL ระหว่างเชื่อมต่อ/fallback) พร้อมอัปเดตอัตโนมัติผ่าน event `remote-info-changed` และแสดงสถานะจำนวนมือถือที่เชื่อมต่ออยู่แบบเรียลไทม์ (`รอการสแกน...` หรือ `เชื่อมต่อแล้ว N เครื่อง`)
- **FR-4.3 Mobile Web Remote UI (หน้าเว็บไซต์รีโมทบนมือถือ):**
  - หน้าเว็บที่เปิดบนเบราว์เซอร์มือถือ (iOS Safari / Android Chrome) ต้องเป็นธีมมืด (OLED Dark UI) เต็มจอ `100dvh` กดใช้งานมือเดียวได้สะดวก ป้องกันการแตะรัวแล้วหน้าจอซูม (`touch-action: manipulation`) และสั่นตอบสนองเบาๆ (`navigator.vibrate`) เมื่อกดปุ่ม:
    1. **Connection & Now-Playing Header:** แสดงสถานะการเชื่อมต่อกับทีวี และสถานะปัจจุบัน (`หน้าหลัก`, `YouTube`, `Netflix`, หรือ `DSSI Music`)
    2. **Hybrid D-Pad / Precision Trackpad Cursor Surface:**
       - ปุ่ม Pill ขนาดกะทัดรัดบนมุมแผ่นสัมผัสสำหรับสลับระหว่างโหมด **`ทิศทาง`** (ปัดหรือแตะขอบ `ขึ้น/ลง/ซ้าย/ขวา` และแตะกลาง `OK`) และโหมด **`เคอร์เซอร์`** (แสดงเด่นขึ้นเมื่อเปิดแอปสตรีมมิ่ง)
       - ในโหมด **`เคอร์เซอร์`**: ลาก 1 นิ้วขยับลูกศรเมาส์จริงแบบ Relative พร้อม Pointer Acceleration นุ่มนวล 60fps (`requestAnimationFrame`), แตะ 1 นิ้วส่งคลิกซ้าย (`Left Click`), ลาก 2 นิ้วขึ้น/ลงหมุนลูกกลิ้งเลื่อนหน้า (`Scroll Wheel`)
    3. **Navigation & Media Row:** แถวปุ่มควบคุม 4 ปุ่มเท่ากัน `[ ย้อนกลับ (Back) | หน้าหลัก (Home) | เล่น/หยุด (Play/Pause) | ตั้งค่า (Settings) ]` พร้อมปุ่มคีย์บอร์ดบน Header สำหรับส่งข้อความ/รหัสผ่าน Wi-Fi ไปยังทีวีอย่างปลอดภัย
    4. **Volume & Mute Controls:** ปุ่มลดเสียง `Vol -`, เพิ่มเสียง `Vol +` และปุ่ม `Mute` ที่ซิงก์ตัวเลข `%` เสียงจริงกับทีวีแบบสองทาง (Bidirectional Sync)
    5. **Quick Launchers:** ปุ่มลัดสั่งเปิด `YouTube`, `Netflix` และ `Music` จากหน้าจอมือถือได้โดยตรง
- **FR-4.4 Dual-Context & Overlay Smart Command Routing:**
  - **เมื่ออยู่บนหน้า Home Launcher (`activeApp == null`):** ส่งคำสั่งจากมือถือผ่าน Tauri Event ไปควบคุมการเลื่อน Focus การ์ดแอป หน้า Full-Screen Settings และการกดตกลงบน Lit UI โดยตรง
  - **เมื่อกำลังใช้งานแอปและเปิด Slide-Over Quick Settings Overlay อยู่:** คำสั่ง `Up`, `Down`, `Left`, `Right`, `Select`, `Back` และ `text_input` จากมือถือจะถูกส่งเข้าหน้าต่าง `"overlay"` เท่านั้น (ไม่ส่งทะลุไปยัง Chrome ด้านหลัง) จนกว่าจะปิด Overlay หรือกด `Home`
  - **เมื่อกำลังใช้งานแอป (`activeApp != null` และปิด Overlay อยู่):**
    - ปุ่ม `Up`, `Down`, `Left`, `Right`, `OK` (`Enter`), `Back` (`Escape`), `Play/Pause` (`Space` หรือ `mpv` IPC toggle เมื่อเปิด DSSI Music): ฝั่ง Rust จำลองการกดปุ่มคีย์บอร์ดระดับ OS (Synthetic Keystroke ผ่าน `libxdo` แบบ Cached Handle บน Linux / `osascript` บน macOS) ส่งเข้าหน้าต่าง Chrome Kiosk เพื่อให้ควบคุม YouTube TV / Netflix / DSSI Music `/tv` ได้ทันที
    - คำสั่งโหมด **`เคอร์เซอร์`** (`mouse_move`, `mouse_click`, `mouse_scroll`): จำลองการขยับเมาส์ คลิก และ Scroll ระดับ OS อย่างปลอดภัย (บน Linux ผ่าน Cached `libxdo` + fallback `xdotool`; บน macOS Apple Silicon ผ่าน CoreGraphics FFI `CGEventCreateMouseEvent` / `CGEventCreateScrollWheelEvent`) พร้อม Clamp ค่าขอบเขตและแยก Bucket ของ Rate Limiter สำหรับ Pointer Stream (≤ 90 events/sec) ออกจากคำสั่งกดปุ่มทั่วไป (≤ 20 commands/sec)
    - ปุ่ม **`Home`:** เรียก `close_active_app()` เพื่อปิด Chrome (`SIGTERM`), พัก/ปิด DSSI Music (ถ้าเปิดอยู่) และสลับกลับมาหน้าหลักของทีวีทันที
  - **คำสั่งระดับระบบ (ทำงานได้ทุกเวลา):** ปุ่ม `Vol +`, `Vol -`, `Mute` ปรับเสียงระบบจริงทันทีพร้อมแสดง Passive OSD HUD, ปุ่ม `ตั้งค่า` สลับเปิด/ปิด Dual-Mode Settings และปุ่มลัด `YouTube` / `Netflix` / `Music` สั่งเปิดหรือสลับแอปได้จากทุกหน้า

### 2.6 DSSI Game Hub & Phone-as-Gamepad SDK (`FR-6`)

- **FR-6.1 Game Hub & Registry:** การ์ด **Games** บนหน้าหลักเปิดหน้ารายการเกมที่สแกนจาก `DSSI_GAMES_DIR` (หรือ `./games`) โดยตรวจสอบ `manifest.json` อย่างเข้มงวด (whitelist รหัสเกม `[a-z0-9-_]`, ป้องกัน path traversal และ symlink escape)
- **FR-6.2 Phone-as-Gamepad via QR Code (1–2 Players):** เมื่อเริ่มเกม เซิร์ฟเวอร์จะสุ่ม Session Token เฉพาะห้องเกม (`CSPRNG`) สร้าง QR Code แยกสล็อต `P1` / `P2` ให้สมาร์ทโฟนสแกนเข้าหน้าจอย `/game` (รองรับทั้ง D-Pad และ Analog Joystick, ปุ่ม `A/B/X/Y`, `START` และการสั่นตอบสนอง `vibrate`) และเพิกถอน Token ทันทีเมื่อออกจากเกม
- **FR-6.3 Sandboxed Game Host & SDK (`docs/GAME_SDK.md`):** ตัวเกมรันใน `<iframe sandbox="allow-scripts">` เสิร์ฟเฉพาะบน Loopback (`127.0.0.1`) แยกขาดจาก Tauri IPC และรับส่งอินพุตกับโฮสต์ผ่าน `postMessage` ของ `DSSI` Game SDK v1 พร้อมเกมตัวอย่าง **Neon Pong** และ **Cyber Snake**

---

## 3. Non-Functional Requirements (คุณภาพและ UX)

- **NFR-1 Window Mode:** หน้าต่างแอปเปิดขึ้นมาในโหมดเต็มจอไร้ขอบ (`"fullscreen": true`, `"decorations": false`) ทันทีตั้งแต่เริ่มต้น โดยไม่มี Title Bar หรือกรอบหน้าต่างของ Ubuntu โผล่มาบัง
- **NFR-2 Cursor Auto-Hide:** ซ่อนเคอร์เซอร์ลูกศรเมาส์อัตโนมัติบนหน้า Launcher หากไม่มีการขยับเมาส์ต่อเนื่องเกิน **3 วินาที** เพื่อมอบประสบการณ์เสมือนทีวีจริง และแสดงเคอร์เซอร์กลับมาทันทีเมื่อขยับเมาส์
- **NFR-3 Clean Shutdown:** หากผู้ใช้ปิดแอป Tauri ในขณะที่โปรเซสลูก (`google-chrome-stable`, `uvicorn`/`mpv` ของ DSSI Music ที่ Launcher เป็นผู้ spawn, `systemd-inhibit`) หรือ Local Remote Server ยังทำงานอยู่ ฝั่ง Rust ต้องปิดเซิร์ฟเวอร์และตามเก็บกวาด (Cleanup / Terminate) โปรเซสลูกทั้งหมดอย่างหมดจด ไม่ปล่อยให้ค้างเป็น Orphan หรือ Zombie Process (ทั้งนี้ การ spawn โปรเซสลูกบน Linux ที่ใช้ `PR_SET_PDEATHSIG` ต้องผ่าน dedicated process-lifetime OS spawner thread เพื่อให้ผูก `PDEATHSIG` กับเธรดที่มีอายุเท่าโปรเซสหลัก แทนเธรด async/blocking ชั่วคราว)
- **NFR-4 Packaging:** โปรเจกต์สามารถสั่ง `cargo tauri build` เพื่อสร้างไฟล์ติดตั้ง `.deb` และ `AppImage` บน Ubuntu (และ `.dmg` บน macOS Apple Silicon) ได้ทันที
- **NFR-5 Remote Latency & LAN Security:** การส่งคำสั่งปุ่มกดจากเว็บรีโมทผ่าน WebSocket ต้องตอบสนองรวดเร็วในระดับ Real-time (`< 50 ms` บนวง Wi-Fi ปกติ), มีระบบ Auto-reconnect เมื่อจอมือถือดับแล้วเปิดใหม่ และตรวจสอบ Session Token ทุกครั้งก่อนรับคำสั่ง WebSocket

---

## 4. Tauri IPC & WebSocket Contract

### 4.1 Frontend → Backend Tauri Commands (`invoke`)

| Command (`invoke`) | Arguments | Return | หน้าที่ของฝั่ง Rust |
| :--- | :--- | :--- | :--- |
| `launch_app` | `{ appId: "youtube" \| "netflix" \| "music" }` | `Result<(), String>` | ตรวจสอบและปิดแอปเก่า (ถ้ามี พร้อมพัก/ปิด DSSI Music เพื่อกันเสียงตีกัน) จากนั้นเตรียมบริการ (สำหรับ `music`) และ spawn `google-chrome-stable` พร้อมโปรไฟล์แยกและ flags เฉพาะตัวของแอปนั้น |
| `close_active_app` | — | `Result<(), String>` | ส่งสัญญาณ `SIGTERM` ปิดโปรเซส Chrome ที่กำลังรันอยู่ (และพัก/ปิด DSSI Music หากเปิดอยู่) แล้วดึงหน้าต่าง Tauri กลับมา Focus (`window.set_focus()`) |
| `get_active_app` | — | `Option<String>` | คืนค่าแอปที่กำลังเปิดอยู่ (`"youtube"` \| `"netflix"` \| `"music"` \| `null`) |
| `get_audio_status` | — | `Result<AudioStatus, String>` | อ่านระดับเสียง Output/Input (`volume`, `muted`, `inputVolume`, `inputMuted`) และรายชื่อ Sinks & Sources ทั้งหมด |
| `set_volume` | `{ volume: u8 }` *(0–100)* | `Result<(), String>` | สั่งปรับระดับเสียง Output พร้อมปลด Mute และ broadcast สถานะใหม่ไปยังหน้าต่างและรีโมท |
| `set_mute` | `{ muted: bool }` | `Result<(), String>` | สั่งเปิด/ปิดเสียง Output และ broadcast สถานะใหม่ไปยังหน้าต่างและรีโมท |
| `set_audio_sink` | `{ sinkId: String }` | `Result<(), String>` | สลับช่องสัญญาณเสียงออกหลัก (เช่น ออก HDMI) และแสดง Passive HUD หากเปิดแอปอยู่ |
| `set_input_volume` | `{ volume: u8 }` *(0–100)* | `Result<(), String>` | ปรับระดับเสียงไมโครโฟน (`@DEFAULT_AUDIO_SOURCE@`) |
| `set_input_mute` | `{ muted: bool }` | `Result<(), String>` | สลับ Mute ไมโครโฟน |
| `set_audio_source` | `{ sourceId: String }` | `Result<(), String>` | สลับอุปกรณ์ Input Source (ไมโครโฟน) หลัก |
| `get_wifi_status` | `{ rescan?: bool }` | `Result<WifiStatus, String>` | อ่านสถานะ Wi-Fi, ชื่อเครือข่ายปัจจุบัน, IP และรายการเครือข่ายรอบข้างผ่าน `nmcli` |
| `set_wifi_enabled` | `{ enabled: bool }` | `Result<(), String>` | เปิด/ปิดวิทยุ Wi-Fi (`nmcli radio wifi on\|off`) |
| `connect_wifi` | `{ ssid: String, password?: String }` | `Result<(), String>` | เชื่อมต่อ Wi-Fi (ทั้งที่บันทึกไว้หรือด้วยรหัสผ่านใหม่ โดยไม่ log รหัสผ่าน) |
| `disconnect_wifi` | `{ ssid: String }` | `Result<(), String>` | ตัดการเชื่อมต่อ Wi-Fi ปัจจุบัน |
| `get_bluetooth_status` | — | `Result<BluetoothStatus, String>` | อ่านสถานะ Bluetooth และรายการอุปกรณ์ Paired/Connected/Discovered |
| `set_bluetooth_power` | `{ powered: bool }` | `Result<(), String>` | เปิด/ปิด Bluetooth (`rfkill unblock` + `bluetoothctl power on\|off`) |
| `scan_bluetooth_devices` | — | `Result<BluetoothStatus, String>` | สแกนหาอุปกรณ์ Bluetooth รอบข้างแบบไม่บล็อกเธรดหลัก (`--timeout 6 scan on`) |
| `connect_bluetooth_device` | `{ mac: String }` | `Result<(), String>` | จับคู่และเชื่อมต่ออุปกรณ์ Bluetooth (validate MAC address เข้มงวด) |
| `disconnect_bluetooth_device` | `{ mac: String }` | `Result<(), String>` | ตัดการเชื่อมต่ออุปกรณ์ Bluetooth |
| `toggle_settings` | — | `Result<(), String>` | สลับเปิด/ปิดระบบ Settings แบบ Dual-Mode (`main` หรือ `overlay`) |
| `close_overlay_settings` | — | `Result<(), String>` | ปิด Slide-Over Quick Settings Overlay และคืน Focus กลับ Chrome |
| `get_remote_info` | — | `Result<RemoteServerInfo, String>` | คืนค่า `{ url, qrSvg, ip, port, token, connectedCount }` สำหรับแสดงในหน้าต่างสแกน QR Code |
| `regenerate_remote_token` | — | `Result<RemoteServerInfo, String>` | สุ่ม Token ใหม่ ตัดการเชื่อมต่อ WebSocket ของรีโมทเดิมทั้งหมด และคืนค่า QR Code ใหม่ |
| `list_games` | — | `Result<Vec<GameManifest>, String>` | สแกนและคืนค่ารายการเกมที่ผ่านการตรวจสอบ `manifest.json` |
| `start_game_session` | `{ gameId: String }` | `Result<GameSessionInfo, String>` | เริ่มห้องเกมใหม่ สุ่ม Token เฉพาะห้อง และคืนค่า URL เกม (loopback) พร้อม QR Code สำหรับจอย `P1`/`P2` |
| `get_game_session` | — | `Result<GameSessionInfo, String>` | อ่านข้อมูลห้องเกมและสถานะสล็อตผู้เล่นปัจจุบัน |
| `end_game_session` | — | `Result<(), String>` | ปิดห้องเกม เพิกถอน Token และส่งสัญญาณ `ended` ให้จอยมือถือทุกเครื่อง |
| `game_pad_vibrate` | `{ slot: u8, ms: u16 }` | `Result<(), String>` | สั่งสั่นจอยมือถือของผู้เล่น `slot` (จำกัด `1..600 ms`) |
| `quit_launcher` | — | `Result<(), String>` | ปิด Remote Server + เคลียร์โปรเซสลูกทั้งหมด (`Chrome` + `dssi-music` ที่ spawn ไว้ + `systemd-inhibit`) แล้วสั่งปิดแอป Tauri |

### 4.2 Backend → Frontend Tauri Events (`emit` / `listen`)

| Event Name | Payload | คำอธิบาย |
| :--- | :--- | :--- |
| `app-state-changed` | `{ activeApp: "youtube" \| "netflix" \| "music" \| null }` | แจ้ง Lit Frontend เมื่อแอปเริ่มทำงานหรือปิดตัวลง |
| `remote-clients-changed` | `{ connectedCount: number }` | แจ้ง Lit Frontend เมื่อมีมือถือเชื่อมต่อหรือหลุดจาก WebSocket เพื่ออัปเดตไฟสถานะบน Topbar และแผ่น QR Code |
| `remote-info-changed` | `RemoteServerInfo` | แจ้ง Lit Frontend ทันทีเมื่อ Public URL (Cloudflare/Tailscale) พร้อมใช้งานหรือเปลี่ยนสถานะเพื่ออัปเดต QR Code อัตโนมัติ |
| `remote-command` | `{ action: "up" \| "down" \| "left" \| "right" \| "select" \| "back" \| "home" \| "play_pause" }` | ส่งปุ่มควบคุมจากมือถือให้ Lit Frontend (`main` เมื่ออยู่ Home หรือ `overlay` เมื่อเปิด Quick Settings) |
| `audio-state-changed` | `AudioStatus` | ซิงก์ค่าระดับเสียง Output/Input บนหน้าจอทีวีและ Overlay ทันทีเมื่อมีการเปลี่ยนแปลง |
| `osd-hud` | `{ kind: "volume" \| "mute" \| "sink" \| "remote" \| "play_pause", volume: number, muted: bool, label: string }` | แสดงแถบ Passive OSD HUD มุมขวาบนของหน้าต่าง `overlay` โดยไม่แย่ง Focus |
| `overlay-settings-changed` | `{ open: boolean }` | เปิดหรือปิด Slide-Over Quick Settings บนหน้าต่าง `overlay` |
| `settings-toggle` | `null` | สลับเปิด/ปิดหน้า Full-Screen Settings บนหน้าต่าง `main` |
| `remote-text-input` | `{ text: string }` | ส่งข้อความ/รหัสผ่าน Wi-Fi จากมือถือเข้าสู่ช่องกรอกรหัสผ่านที่เปิดอยู่ |
| `game-input` | `{ slot: u8, kind: "button" \| "axis", button?, pressed?, x?, y? }` | ส่งอินพุตจากจอยมือถือเข้าสู่ Game Host บนหน้าต่าง `main` |
| `game-players` | `{ gameId: string \| null, players: { slot: u8, connected: bool }[] }` | แจ้งสถานะผู้เล่น `P1`/`P2` เชื่อมต่อหรือหลุดออกจากห้องเกม |

### 4.3 Mobile Remote HTTP & WebSocket Protocol (`LAN Browser ↔ Rust`)

- **HTTP `GET /?t=<token>`:** เสิร์ฟหน้าเว็บ HTML/CSS/JS ของ Mobile Web Remote
- **WebSocket `GET /ws?t=<token>`:**
  - **Phone → TV (Client Message):**
    - `{ "type": "nav", "key": "up" | "down" | "left" | "right" | "select" | "back" | "home" | "play_pause" }`
    - `{ "type": "volume", "delta": -5 | 5 }` หรือ `{ "type": "mute_toggle" }`
    - `{ "type": "settings_toggle" }`
    - `{ "type": "text_input", "text": "..." }` *(สูงสุด 128 bytes, ห้ามมี control characters)*
    - `{ "type": "launch", "appId": "youtube" | "netflix" | "music" }`
    - `{ "type": "mouse_move", "dx": -250..250, "dy": -250..250 }` *(บังคับ Clamp ฝั่งเซิร์ฟเวอร์)*
    - `{ "type": "mouse_click", "button": "left" | "right" }`
    - `{ "type": "mouse_scroll", "dy": -15..15 }` *(บวก = เลื่อนลง, ลบ = เลื่อนขึ้น; บังคับ Clamp ฝั่งเซิร์ฟเวอร์)*
  - **TV → Phone (Server Broadcast State):**
    - `{ "type": "state", "activeApp": "youtube" | "netflix" | "music" | null, "volume": 70, "muted": false, "connectedCount": 1 }`
