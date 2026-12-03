# Software Requirements Specification (SRS) — Smart TV Launcher (MVP)

เอกสารระบุความต้องการของระบบฉบับกระชับสำหรับ **DSSI Smart TV Launcher (Big Picture Mode)** พัฒนาบนเทคโนโลยี **Tauri v2 + Lit + Rust** สำหรับระบบปฏิบัติการ Ubuntu Linux

> **ขอบเขตของเอกสาร (Scope):** เอกสารนี้ครอบคลุมเฉพาะตัวแอปพลิเคชัน Smart TV Launcher ล้วนๆ (Application Layer & OS Command Integration) ยังไม่รวมส่วนการตั้งค่า Ubuntu User Session หรือ Auto-login ระดับ OS

---

## 1. System Prerequisites (สิ่งที่เครื่องต้องมีเพื่อ Build & Run แอป)

ก่อนรันหรือ Build ตัวแอปพลิเคชัน เครื่องเป้าหมายและเครื่องพัฒนาต้องติดตั้ง Dependencies พื้นฐานดังนี้:

### 1.1 Runtime Dependencies (เครื่องใช้งานจริง)
- **Streaming Runtime:** `google-chrome-stable`
  - *เหตุผล:* จำเป็นต้องใช้ Google Chrome แท้เพื่อให้รองรับ **Widevine DRM** สำหรับการเล่นเนื้อหาบน Netflix อย่างสมบูรณ์
- **System CLI Tools (มีติดมากับ Ubuntu มาตรฐาน):**
  - `wpctl` (PipeWire) หรือ `pactl` (PulseAudio fallback) สำหรับอ่านค่า ปรับระดับเสียง และสลับช่องสัญญาณเสียง (Audio Sink เช่น HDMI)
  - `systemd-inhibit` สำหรับป้องกันหน้าจอดับหรือเข้าโหมดพักหน้าจอ (Screen Blank / Sleep)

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
  - แสดงเวลาปัจจุบัน (นาฬิกาดิจิทัลอัปเดตอัตโนมัติ)
  - แสดงสถานะระดับเสียง และ/หรือ ช่องสัญญาณเสียงปัจจุบัน (Audio Output Sink)
  - แสดงคำใบ้ปุ่มลัดบนมุมจออย่างชัดเจน (เช่น `กด F12 / Alt+Home เพื่อกลับหน้าหลัก`, `กด Ctrl+Q หรือ Q เพื่อออกจากโหมดทีวี`)
- **FR-1.3 Spatial / Keyboard Navigation:**
  - กด `ArrowLeft` / `ArrowRight` เพื่อเลื่อนสลับ Focus ระหว่างการ์ดและปุ่มควบคุมหลัก พร้อมเอฟเฟกต์ขยายขนาด (Scale) หรือขอบเรืองแสง (Glow/Highlight) ที่สังเกตเห็นได้ชัดเจน
  - **Focus Persistence:** สถานะ Focus ของคีย์บอร์ดต้องไม่หลุดหาย แม้ผู้ใช้จะขยับเมาส์หรือคลิกโดนพื้นที่ว่างบนหน้าจอ
  - กด `Enter` หรือ `Space` (หรือคลิกเมาส์ซ้าย) บนการ์ดที่เลือกอยู่เพื่อสั่งเปิดแอป
- **FR-1.4 Loading / Active State:**
  - เมื่อสั่งเปิดแอป ต้องแสดงสถานะกำลังโหลด/เปิดแอป และล็อกปุ่มชั่วคราวเพื่อป้องกันการกดรัวซ้ำ (Debounce / Launch Lock)
  - ซ่อนสถานะกำลังเปิดและคืนค่าปุ่มให้พร้อมใช้งานทันทีเมื่อผู้ใช้กลับเข้ามาสู่หน้า Launcher
- **FR-1.5 Exit Launcher:**
  - มีปุ่มออกจากโปรแกรมบนมุมหน้าจอ (เช่น ปุ่ม Power/Exit) และรองรับคีย์ลัด (เช่น `Ctrl+Q` หรือปุ่ม `Q` เมื่ออยู่บนหน้า Home) เพื่อสั่งปิดโปรแกรม Launcher และกลับสู่ Ubuntu Desktop ปกติ

### FR-2: การจัดการแอปสตรีมมิ่ง (Backend — Rust Process Manager)
- **FR-2.1 Single Active App Guarantee:**
  - ในเวลาเดียวกันสามารถรันโปรเซส Chrome ของแอปสตรีมมิ่งได้เพียง **1 แอปเท่านั้น**
  - หากมีแอปเก่าเปิดค้างอยู่ ระบบต้องสั่งปิดโปรเซสตัวเก่าให้เรียบร้อยก่อนเริ่มเปิดแอปใหม่เสมอ
- **FR-2.2 Launch YouTube (Leanback TV Mode):**
  - สั่งรัน `google-chrome-stable` เปิด URL `https://www.youtube.com/tv`
  - แนบ `--user-agent` เป็น Smart TV User-Agent เพื่อให้ YouTube แสดงผลโหมด Leanback TV ที่ควบคุมด้วยปุ่มลูกศรและรีโมทได้ 100%
- **FR-2.3 Launch Netflix:**
  - สั่งรัน `google-chrome-stable` เปิด URL `https://www.netflix.com` (ใช้ User-Agent มาตรฐานของ Chrome บน Linux เพื่อให้รองรับ Widevine DRM เต็มรูปแบบ)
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
  - ลงทะเบียน Global Shortcut เช่น `F12` และ/หรือ `Alt+Home`
  - **ข้อห้ามสำคัญ:** **ห้ามใช้ปุ่ม `ESC`** เป็น Global Shortcut เด็ดขาด เนื่องจากชนกับปุ่มย้อนกลับภายในเว็บแอป YouTube TV และ Netflix
  - เมื่อกดปุ่มลัดดังกล่าว ให้ฝั่ง Rust ส่งสัญญาณ `SIGTERM` ไปปิดโปรเซส Chrome อย่างนุ่มนวล จากนั้นดึงหน้าต่าง Tauri กลับมาอยู่ด้านหน้าสุดพร้อมรับ Focus (`window.set_focus()`)
  - หากหน้าต่าง Chrome ถูกปิดจากภายนอก (เช่น ผู้ใช้กด `Alt+F4`) ฝั่ง Rust ต้องตรวจจับการจบโปรเซสได้อัตโนมัติ อัปเดตสถานะภายใน แจ้งเตือน Frontend และคืน Focus กลับมายังหน้าต่าง Launcher ได้ตามปกติ

### FR-3: การควบคุมระบบ (Backend — Rust OS Integration)
- **FR-3.1 Prevent Screen Blank / Sleep:**
  - ทันทีที่เปิดแอป Launcher ให้ฝั่ง Rust สั่งรัน `systemd-inhibit --what=idle:sleep ...` ผูกไว้กับอายุการทำงานของโปรแกรม เพื่อป้องกันไม่ให้หน้าจอดับหรือเครื่องหลับระหว่างดูหนังหรือเปิดหน้า Home ค้างไว้
  - คืนค่าปกติทันทีเมื่อปิดแอป Launcher
- **FR-3.2 Audio Output & Volume Control (MVP Basic):**
  - สามารถอ่านค่าระดับเสียงปัจจุบัน รายชื่อ Audio Sinks ปรับเพิ่ม/ลดเสียงระบบ และสลับช่องสัญญาณเสียงออกทาง HDMI ได้จากหน้า Home ผ่านการเรียกใช้งาน `wpctl` ของ PipeWire เบื้องหลัง (และรองรับ fallback ตามความเหมาะสม)

---

## 3. Non-Functional Requirements (คุณภาพและ UX)

- **NFR-1 Window Mode:** หน้าต่างแอปเปิดขึ้นมาในโหมดเต็มจอไร้ขอบ (`"fullscreen": true`, `"decorations": false`) ทันทีตั้งแต่เริ่มต้น โดยไม่มี Title Bar หรือกรอบหน้าต่างของ Ubuntu โผล่มาบัง
- **NFR-2 Cursor Auto-Hide:** ซ่อนเคอร์เซอร์ลูกศรเมาส์อัตโนมัติบนหน้า Launcher หากไม่มีการขยับเมาส์ต่อเนื่องเกิน **3 วินาที** เพื่อมอบประสบการณ์เสมือนทีวีจริง และแสดงเคอร์เซอร์กลับมาทันทีเมื่อขยับเมาส์
- **NFR-3 Clean Shutdown:** หากผู้ใช้ปิดแอป Tauri ในขณะที่โปรเซสลูก (`google-chrome-stable` หรือ `systemd-inhibit`) ยังทำงานอยู่ ฝั่ง Rust ต้องตามเก็บกวาด (Cleanup / Terminate) โปรเซสลูกทั้งหมดอย่างหมดจด ไม่ปล่อยให้ค้างเป็น Orphan หรือ Zombie Process
- **NFR-4 Packaging:** โปรเจกต์สามารถสั่ง `cargo tauri build` เพื่อสร้างไฟล์ติดตั้ง `.deb` และ `AppImage` ที่พร้อมนำไปติดตั้งใช้งานบน Ubuntu ได้ทันที

---

## 4. Tauri IPC Contract (สัญญาการเชื่อมต่อระหว่าง Lit ↔ Rust)

### 4.1 Frontend → Backend Commands (`invoke`)

| Command (`invoke`) | Arguments | Return (ตัวอย่าง) | หน้าที่ของฝั่ง Rust |
| :--- | :--- | :--- | :--- |
| `launch_app` | `{ appId: "youtube" \| "netflix" }` *(หรือ `app_id` ตามการตั้งค่า `rename_all`)* | `Result<(), String>` | ตรวจสอบและปิดแอปเก่า (ถ้ามี) จากนั้น spawn `google-chrome-stable` พร้อมโปรไฟล์แยกและ flags เฉพาะตัวของแอปนั้น |
| `close_active_app` | — | `Result<(), String>` | ส่งสัญญาณ `SIGTERM` ปิดโปรเซส Chrome ที่กำลังรันอยู่ แล้วดึงหน้าต่าง Tauri กลับมา Focus (`window.set_focus()`) |
| `get_audio_status` | — | `Result<AudioStatus, String>` | อ่านระดับเสียง (Volume/Mute) และรายชื่อ Audio Sinks ทั้งหมดพร้อมระบุตัวที่ใช้งานอยู่ (เช่น ลำโพงเครื่อง vs HDMI) |
| `set_volume` | `{ volume: f32 }` *(เช่น `0.0` - `1.0` หรือ `0` - `100`)* | `Result<(), String>` | สั่ง `wpctl set-volume` เพื่อปรับระดับเสียงระบบ |
| `set_audio_sink` | `{ sinkId: String }` | `Result<(), String>` | สั่ง `wpctl set-default` เพื่อสลับช่องสัญญาณเสียงหลัก (เช่น ออก HDMI) |
| `quit_launcher` | — | `Result<(), String>` | เคลียร์โปรเซสลูกทั้งหมด (`Chrome` + `systemd-inhibit`) แล้วสั่งปิดแอป Tauri อย่างสมบูรณ์ |

### 4.2 Backend → Frontend Events (`emit` / `listen`)

เพื่อให้ UI อัปเดตสถานะตาม `FR-1.4` และ `FR-2.5` ได้อย่างแม่นยำแม้ Chrome ถูกปิดจากภายนอก:

| Event Name | Payload | คำอธิบาย |
| :--- | :--- | :--- |
| `app-state-changed` | `{ activeApp: "youtube" \| "netflix" \| null }` | ส่งแจ้งเตือนไปยัง Lit Frontend เมื่อแอปเปิดสำเร็จ หรือเมื่อโปรเซส Chrome ปิดตัวลง (ไม่ว่าจะปิดผ่านปุ่มลัดหรือปิดจากภายนอก) เพื่อให้หน้า Home ปลดล็อกสถานะ Loading/Active |
