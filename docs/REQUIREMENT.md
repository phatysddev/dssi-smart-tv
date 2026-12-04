# Software Requirements Specification (SRS) — Smart TV Launcher (MVP)

เอกสารระบุความต้องการของระบบฉบับกระชับสำหรับ **DSSI Smart TV Launcher (Big Picture Mode)** พัฒนาบนเทคโนโลยี **Tauri v2 + Lit + Rust** สำหรับระบบปฏิบัติการ Ubuntu Linux (และรองรับการพอร์ตสู่ macOS Apple Silicon)

> **ขอบเขตของเอกสาร (Scope):** เอกสารนี้ครอบคลุมเฉพาะตัวแอปพลิเคชัน Smart TV Launcher และเซิร์ฟเวอร์รีโมทภายในเครือข่ายท้องถิ่น (Application Layer, Embedded LAN Remote Server & OS Command Integration) ยังไม่รวมส่วนการตั้งค่า Ubuntu User Session หรือ Auto-login ระดับ OS

---

## 1. System Prerequisites (สิ่งที่เครื่องต้องมีเพื่อ Build & Run แอป)

ก่อนรันหรือ Build ตัวแอปพลิเคชัน เครื่องเป้าหมายและเครื่องพัฒนาต้องติดตั้ง Dependencies พื้นฐานดังนี้:

### 1.1 Runtime Dependencies (เครื่องใช้งานจริง)
- **Streaming Runtime:** `google-chrome-stable`
  - *เหตุผล:* จำเป็นต้องใช้ Google Chrome แท้เพื่อให้รองรับ **Widevine DRM** สำหรับการเล่นเนื้อหาบน Netflix อย่างสมบูรณ์
- **System CLI & Input Libraries (มีติดมากับ Ubuntu มาตรฐาน):**
  - `wpctl` (PipeWire) หรือ `pactl` (PulseAudio fallback) สำหรับอ่านค่า ปรับระดับเสียง และสลับช่องสัญญาณเสียง (Audio Sink เช่น HDMI)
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
  - แสดงการ์ดแอปสตรีมมิ่งหลัก 2 ตัวขนาดใหญ่ อ่านง่ายจากระยะไกลแบบ **10-foot UI** ได้แก่ **YouTube** และ **Netflix**
- **FR-1.2 Top Status Bar:**
  - แสดงปุ่ม **รีโมทมือถือ (Mobile Remote)** พร้อมตัวบ่งชี้สถานะเมื่อมีสมาร์ทโฟนเชื่อมต่ออยู่ (สำหรับกดเปิดดู QR Code)
  - แสดงสถานะระดับเสียง และช่องสัญญาณเสียงปัจจุบัน (Audio Output Sink)
  - แสดงเวลาปัจจุบัน (นาฬิกาดิจิทัลอัปเดตอัตโนมัติ) และปุ่มออกจากโหมดทีวี
  - แสดงคำใบ้ปุ่มลัดบนมุมจออย่างชัดเจน (เช่น `กด F12 / Alt+Home เพื่อกลับหน้าหลัก`, `กด R เพื่อเปิด QR รีโมท`, `กด Q เพื่อออกจากโหมดทีวี`)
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
- **FR-2.2 Launch YouTube (Leanback TV Mode):**
  - สั่งรัน `google-chrome-stable` เปิด URL `https://www.youtube.com/tv`
  - แนบ `--user-agent` เป็น Smart TV User-Agent เพื่อให้ YouTube แสดงผลโหมด Leanback TV ที่ควบคุมด้วยปุ่มลูกศรและรีโมทได้ 100%
- **FR-2.3 Launch Netflix (Hybrid 10-Foot Spatial Navigation + Widevine DRM):**
  - สั่งรัน `google-chrome-stable` เปิด URL `https://www.netflix.com` (ใช้ User-Agent มาตรฐานของ Chrome โดย**ห้ามปลอม UA** เพื่อให้รองรับ Widevine DRM เต็มรูปแบบ)
  - เมื่อเปิดใช้งาน `DSSI_NETFLIX_SPATIAL_NAV=true` (ค่าเริ่มต้น) ระบบจะแนบ `--remote-debugging-port=0` (ผูกเฉพาะ Loopback `127.0.0.1` พอร์ตชั่วคราวผ่านไฟล์ `DevToolsActivePort` ในโปรไฟล์สิทธิ์ `0700` ไม่เปิดพอร์ตออก LAN และไม่เปิด `--remote-allow-origins`) เพื่อฉีดสคริปต์ **10-Foot Spatial Navigation Engine** เฉพาะโดเมน `https://*.netflix.com/*` ผ่าน `Page.addScriptToEvaluateOnNewDocument` และ `Runtime.evaluate`:
    - รองรับ 2D Nearest-Neighbor Spatial Navigation บนหน้าเลือกโปรไฟล์ หน้าเลือกปกหนัง พร้อมกรอบ Focus สีขาวขอบมน Minimal เลื่อนหน้าจอ (`scrollIntoView`) และกดลูกศรเลื่อนแถว Carousel (`.handleNext` / `.handlePrev`) อัตโนมัติเมื่อสุดขอบจอ
    - รองรับ Input Field Safety (ไม่แย่งปุ่มลูกศรขณะพิมพ์ใน `<input>` / `<textarea>`) และ Modal Focus Trap (จำกัดกรอบ Focus ใน `.previewModal--wrapper` / `[role="dialog"]` พร้อมโฟกัสปุ่ม **"เล่น"** ทันที)
    - บนหน้าเล่นวิดีโอ (`/watch/*`) ซ่อนกรอบ Focus อัตโนมัติ และให้กด `OK` (`Enter`) กดปุ่มชั่วคราว **Skip Intro / Skip Recap / Next Episode** (`[data-uia*="skip"]`, `[data-uia*="next-episode"]`) ได้ทันที รวมถึงซ่อนกรอบ Focus อัตโนมัติเมื่อขยับเมาส์จริงในโหมดเคอร์เซอร์
- **FR-2.4 Isolated TV Browser Profile:**
  - บังคับระบุ `--user-data-dir=~/.local/share/smarttv-launcher/chrome-profile` แยกออกจากโปรไฟล์ Chrome หลักของผู้ใช้บนเครื่อง:
    1. เพื่อจดจำสถานะการ Login ของ YouTube และ Netflix แยกเป็นสัดส่วนสำหรับโหมดทีวี
    2. เพื่อให้โปรเซส Chrome รันแยกเป็นอิสระ ทำให้ฝั่ง Rust ถือครอง `Child` PID ได้อย่างแม่นยำ ไม่ถูกส่งต่อ (Delegate) ไปรวมกับหน้าต่าง Chrome เดิมของระบบแล้วจบโปรเซสตัวเองทิ้ง
  - แนบ Chrome Flags สำหรับโหมดทีวี:
    - `--kiosk`
    - `--no-first-run`
    - `--no-default-browser-check`
    - `--disable-session-crashed-bubble`
    - `--autoplay-policy=no-user-gesture-required`
- **FR-2.5 Return to Home (Kill Active App):**
  - ลงทะเบียน Global Shortcut ได้แก่ `F12` และ `Alt+Home`
  - **ข้อห้ามสำคัญ:** **ห้ามใช้ปุ่ม `ESC`** เป็น Global Shortcut เด็ดขาด เนื่องจากชนกับปุ่มย้อนกลับภายในเว็บแอป YouTube TV และ Netflix
  - เมื่อกดปุ่มลัดดังกล่าว (หรือกดปุ่ม `Home` บนรีโมทมือถือ) ให้ฝั่ง Rust ส่งสัญญาณ `SIGTERM` ไปปิดโปรเซส Chrome อย่างนุ่มนวล จากนั้นดึงหน้าต่าง Tauri กลับมาอยู่ด้านหน้าสุดพร้อมรับ Focus (`window.set_focus()`)
  - หากหน้าต่าง Chrome ถูกปิดจากภายนอก (เช่น ผู้ใช้กด `Alt+F4`) ฝั่ง Rust ต้องตรวจจับการจบโปรเซสได้อัตโนมัติ อัปเดตสถานะภายใน แจ้งเตือน Frontend และคืน Focus กลับมายังหน้าต่าง Launcher ได้ตามปกติ

### FR-3: การควบคุมระบบ (Backend — Rust OS Integration)
- **FR-3.1 Prevent Screen Blank / Sleep:**
  - ทันทีที่เปิดแอป Launcher ให้ฝั่ง Rust สั่งรัน `systemd-inhibit --what=idle:sleep ...` ผูกไว้กับอายุการทำงานของโปรแกรม เพื่อป้องกันไม่ให้หน้าจอดับหรือเครื่องหลับระหว่างดูหนังหรือเปิดหน้า Home ค้างไว้ และคืนค่าปกติทันทีเมื่อปิดแอป Launcher
- **FR-3.2 Audio Output & Volume Control (MVP Basic):**
  - สามารถอ่านค่าระดับเสียงปัจจุบัน รายชื่อ Audio Sinks ปรับเพิ่ม/ลดเสียงระบบ สลับ Mute และสลับช่องสัญญาณเสียงออกทาง HDMI ได้จากหน้า Home ผ่านการเรียกใช้งาน `wpctl` ของ PipeWire เบื้องหลัง (พร้อม fallback `pactl`)

### FR-4: รีโมทควบคุมผ่านสมาร์ทโฟนด้วยการสแกน QR Code (Mobile Web Remote)
- **FR-4.1 Embedded Local Remote Server & Session Token (Backend — Rust):**
  - เมื่อเริ่มต้นแอป ฝั่ง Rust จะเปิด HTTP + WebSocket Server ขนาดเบาภายในวงแลนเดียวกัน (`0.0.0.0:<PORT>` เช่นพอร์ต `8765` หรือพอร์ตว่างอัตโนมัติ) โดยไม่ต้องติดตั้งแอปเพิ่มเติมบนสมาร์ทโฟนและไม่ต้องพึ่งพา Cloud ภายนอก
  - ตรวจจับ Local LAN IPv4 ของเครื่องทีวีอัตโนมัติ (เช่น `192.168.1.x`) และสุ่มสร้าง **Session Pairing Token (`t`)** เพื่อป้องกันบุคคลอื่นในวงเครือข่ายส่งคำสั่งรบกวนโดยไม่ได้สแกน QR Code บนหน้าจอ
  - รองรับการสั่ง **สุ่มรหัสใหม่ (Regenerate Token)** เพื่อตัดการเชื่อมต่ออุปกรณ์เดิมทั้งหมดและออก QR Code ชุดใหม่ได้ทันที
- **FR-4.2 QR Code Pairing Sheet บนหน้าจอ TV Launcher (Frontend — Lit):**
  - ผู้ใช้สามารถเปิดหน้าต่างจับคู่รีโมทได้จากปุ่ม **รีโมท** บน Top Status Bar หรือกดปุ่มลัด `R` บนหน้า Home
  - แสดง **QR Code ความคมชัดสูง** (สร้างแบบ Offline SVG จาก URL `http://<LAN_IP>:<PORT>/?t=<TOKEN>`) พร้อมแสดง URL, รหัสจับคู่ และสถานะจำนวนมือถือที่เชื่อมต่ออยู่แบบเรียลไทม์ (`รอการสแกน...` หรือ `เชื่อมต่อแล้ว N เครื่อง`)
- **FR-4.3 Mobile Web Remote UI (หน้าเว็บไซต์รีโมทบนมือถือ):**
  - หน้าเว็บที่เปิดบนเบราว์เซอร์มือถือ (iOS Safari / Android Chrome) ต้องเป็นธีมมืด (OLED Dark UI) เต็มจอ `100dvh` กดใช้งานมือเดียวได้สะดวก ป้องกันการแตะรัวแล้วหน้าจอซูม (`touch-action: manipulation`) และสั่นตอบสนองเบาๆ (`navigator.vibrate`) เมื่อกดปุ่ม:
    1. **Connection & Now-Playing Header:** แสดงสถานะการเชื่อมต่อกับทีวี และสถานะปัจจุบัน (`หน้าหลัก`, `กำลังเล่น YouTube`, หรือ `กำลังเล่น Netflix`)
    2. **Hybrid D-Pad / Precision Trackpad Cursor Surface:**
       - ปุ่ม Pill ขนาดกะทัดรัดบนมุมแผ่นสัมผัสสำหรับสลับระหว่างโหมด **`ทิศทาง`** (ปัดหรือแตะขอบ `ขึ้น/ลง/ซ้าย/ขวา` และแตะกลาง `OK`) และโหมด **`เคอร์เซอร์`** (แสดงเด่นขึ้นเมื่อเปิดแอปสตรีมมิ่ง)
       - ในโหมด **`เคอร์เซอร์`**: ลาก 1 นิ้วขยับลูกศรเมาส์จริงแบบ Relative พร้อม Pointer Acceleration นุ่มนวล 60fps (`requestAnimationFrame`), แตะ 1 นิ้วส่งคลิกซ้าย (`Left Click`), ลาก 2 นิ้วขึ้น/ลงหมุนลูกกลิ้งเลื่อนหน้า (`Scroll Wheel`)
    3. **Navigation & Media Row:** ปุ่ม `ย้อนกลับ (Back)`, `หน้าหลัก (Home)` และ `เล่น/หยุด (Play/Pause)`
    4. **Volume & Mute Controls:** ปุ่มลดเสียง `Vol -`, เพิ่มเสียง `Vol +` และปุ่ม `Mute` ที่ซิงก์ตัวเลข `%` เสียงจริงกับทีวีแบบสองทาง (Bidirectional Sync)
    5. **Quick Launchers:** ปุ่มลัดสั่งเปิด `YouTube` และ `Netflix` จากหน้าจอมือถือได้โดยตรง
- **FR-4.4 Dual-Context Command Routing (ควบคุมได้ทั้งหน้า Home และขณะดู YouTube/Netflix):**
  - **เมื่ออยู่บนหน้า Home Launcher (`activeApp == null`):** ส่งคำสั่งจากมือถือผ่าน Tauri Event ไปควบคุมการเลื่อน Focus การ์ดแอป การเปิด/ปิดแผ่นเมนู และการกดตกลงบน Lit UI โดยตรง
  - **เมื่อกำลังดูแอปสตรีมมิ่ง (`activeApp != null`):**
    - ปุ่ม `Up`, `Down`, `Left`, `Right`, `OK` (`Enter`), `Back` (`Escape`), `Play/Pause` (`Space`): ฝั่ง Rust จำลองการกดปุ่มคีย์บอร์ดระดับ OS (Synthetic Keystroke ผ่าน `libxdo` แบบ Cached Handle บน Linux / `osascript` บน macOS) ส่งเข้าหน้าต่าง Chrome Kiosk เพื่อให้เลื่อนเลือกหนังและควบคุมการเล่นใน YouTube TV / Netflix ได้ทันที
    - คำสั่งโหมด **`เคอร์เซอร์`** (`mouse_move`, `mouse_click`, `mouse_scroll`): จำลองการขยับเมาส์ คลิก และ Scroll ระดับ OS อย่างปลอดภัย (บน Linux ผ่าน Cached `libxdo` + fallback `xdotool`; บน macOS Apple Silicon ผ่าน CoreGraphics FFI `CGEventCreateMouseEvent` / `CGEventCreateScrollWheelEvent`) พร้อม Clamp ค่าขอบเขตและแยก Bucket ของ Rate Limiter สำหรับ Pointer Stream (≤ 90 events/sec) ออกจากคำสั่งกดปุ่มทั่วไป (≤ 20 commands/sec)
    - ปุ่ม **`Home`:** เรียก `close_active_app()` เพื่อปิด Chrome (`SIGTERM`) และสลับกลับมาหน้าหลักของทีวีทันที
  - **คำสั่งระดับระบบ (ทำงานได้ทุกเวลา):** ปุ่ม `Vol +`, `Vol -`, `Mute` ปรับเสียงระบบจริงทันที และปุ่มลัด `YouTube` / `Netflix` สั่งเปิดหรือสลับแอปสตรีมมิ่งได้จากทุกหน้า

---

## 3. Non-Functional Requirements (คุณภาพและ UX)

- **NFR-1 Window Mode:** หน้าต่างแอปเปิดขึ้นมาในโหมดเต็มจอไร้ขอบ (`"fullscreen": true`, `"decorations": false`) ทันทีตั้งแต่เริ่มต้น โดยไม่มี Title Bar หรือกรอบหน้าต่างของ Ubuntu โผล่มาบัง
- **NFR-2 Cursor Auto-Hide:** ซ่อนเคอร์เซอร์ลูกศรเมาส์อัตโนมัติบนหน้า Launcher หากไม่มีการขยับเมาส์ต่อเนื่องเกิน **3 วินาที** เพื่อมอบประสบการณ์เสมือนทีวีจริง และแสดงเคอร์เซอร์กลับมาทันทีเมื่อขยับเมาส์
- **NFR-3 Clean Shutdown:** หากผู้ใช้ปิดแอป Tauri ในขณะที่โปรเซสลูก (`google-chrome-stable`, `systemd-inhibit`) หรือ Local Remote Server ยังทำงานอยู่ ฝั่ง Rust ต้องปิดเซิร์ฟเวอร์และตามเก็บกวาด (Cleanup / Terminate) โปรเซสลูกทั้งหมดอย่างหมดจด ไม่ปล่อยให้ค้างเป็น Orphan หรือ Zombie Process
- **NFR-4 Packaging:** โปรเจกต์สามารถสั่ง `cargo tauri build` เพื่อสร้างไฟล์ติดตั้ง `.deb` และ `AppImage` บน Ubuntu (และ `.dmg` บน macOS Apple Silicon) ได้ทันที
- **NFR-5 Remote Latency & LAN Security:** การส่งคำสั่งปุ่มกดจากเว็บรีโมทผ่าน WebSocket ต้องตอบสนองรวดเร็วในระดับ Real-time (`< 50 ms` บนวง Wi-Fi ปกติ), มีระบบ Auto-reconnect เมื่อจอมือถือดับแล้วเปิดใหม่ และตรวจสอบ Session Token ทุกครั้งก่อนรับคำสั่ง WebSocket

---

## 4. Tauri IPC & WebSocket Contract

### 4.1 Frontend → Backend Tauri Commands (`invoke`)

| Command (`invoke`) | Arguments | Return | หน้าที่ของฝั่ง Rust |
| :--- | :--- | :--- | :--- |
| `launch_app` | `{ appId: "youtube" \| "netflix" }` | `Result<(), String>` | ตรวจสอบและปิดแอปเก่า (ถ้ามี) จากนั้น spawn `google-chrome-stable` พร้อมโปรไฟล์แยกและ flags เฉพาะตัวของแอปนั้น |
| `close_active_app` | — | `Result<(), String>` | ส่งสัญญาณ `SIGTERM` ปิดโปรเซส Chrome ที่กำลังรันอยู่ แล้วดึงหน้าต่าง Tauri กลับมา Focus (`window.set_focus()`) |
| `get_active_app` | — | `Option<String>` | คืนค่าแอปสตรีมมิ่งที่กำลังเปิดอยู่ (`"youtube"` \| `"netflix"` \| `null`) |
| `get_audio_status` | — | `Result<AudioStatus, String>` | อ่านระดับเสียง (`volume`, `muted`) และรายชื่อ Audio Sinks ทั้งหมดพร้อมระบุตัวหลัก |
| `set_volume` | `{ volume: u8 }` *(0–100)* | `Result<(), String>` | สั่งปรับระดับเสียงระบบพร้อมปลด Mute และ broadcast สถานะใหม่ไปยังรีโมทมือถือ |
| `set_mute` | `{ muted: bool }` | `Result<(), String>` | สั่งเปิด/ปิดเสียงระบบและ broadcast สถานะใหม่ไปยังรีโมทมือถือ |
| `set_audio_sink` | `{ sinkId: String }` | `Result<(), String>` | สลับช่องสัญญาณเสียงหลัก (เช่น ออก HDMI) |
| `get_remote_info` | — | `Result<RemoteServerInfo, String>` | คืนค่า `{ url, qrSvg, ip, port, token, connectedCount }` สำหรับแสดงในหน้าต่างสแกน QR Code |
| `regenerate_remote_token` | — | `Result<RemoteServerInfo, String>` | สุ่ม Token ใหม่ ตัดการเชื่อมต่อ WebSocket ของรีโมทเดิมทั้งหมด และคืนค่า QR Code ใหม่ |
| `quit_launcher` | — | `Result<(), String>` | ปิด Remote Server + เคลียร์โปรเซสลูกทั้งหมด (`Chrome` + `systemd-inhibit`) แล้วสั่งปิดแอป Tauri |

### 4.2 Backend → Frontend Tauri Events (`emit` / `listen`)

| Event Name | Payload | คำอธิบาย |
| :--- | :--- | :--- |
| `app-state-changed` | `{ activeApp: "youtube" \| "netflix" \| null }` | แจ้ง Lit Frontend เมื่อแอปสตรีมมิ่งเริ่มทำงานหรือปิดตัวลง |
| `remote-clients-changed` | `{ connectedCount: number }` | แจ้ง Lit Frontend เมื่อมีมือถือเชื่อมต่อหรือหลุดจาก WebSocket เพื่ออัปเดตไฟสถานะบน Topbar และแผ่น QR Code |
| `remote-command` | `{ action: "up" \| "down" \| "left" \| "right" \| "select" \| "back" }` | ส่งปุ่มควบคุมจากมือถือให้ Lit Frontend ประมวลผลเมื่ออยู่บนหน้า Home Launcher (`activeApp == null`) |
| `audio-state-changed` | `AudioStatus` | ซิงก์ค่าระดับเสียง/Mute บนหน้าจอทีวีทันทีเมื่อผู้ใช้กดปรับเสียงจากรีโมทมือถือ |

### 4.3 Mobile Remote HTTP & WebSocket Protocol (`LAN Browser ↔ Rust`)

- **HTTP `GET /?t=<token>`:** เสิร์ฟหน้าเว็บ HTML/CSS/JS ของ Mobile Web Remote
- **WebSocket `GET /ws?t=<token>`:**
  - **Phone → TV (Client Message):**
    - `{ "type": "nav", "key": "up" | "down" | "left" | "right" | "select" | "back" | "home" | "play_pause" }`
    - `{ "type": "volume", "delta": -5 | 5 }` หรือ `{ "type": "mute_toggle" }`
    - `{ "type": "launch", "appId": "youtube" | "netflix" }`
    - `{ "type": "mouse_move", "dx": -250..250, "dy": -250..250 }` *(บังคับ Clamp ฝั่งเซิร์ฟเวอร์)*
    - `{ "type": "mouse_click", "button": "left" | "right" }`
    - `{ "type": "mouse_scroll", "dy": -15..15 }` *(บวก = เลื่อนลง, ลบ = เลื่อนขึ้น; บังคับ Clamp ฝั่งเซิร์ฟเวอร์)*
  - **TV → Phone (Server Broadcast State):**
    - `{ "type": "state", "activeApp": "youtube" | "netflix" | null, "volume": 70, "muted": false, "connectedCount": 1 }`
