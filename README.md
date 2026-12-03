# DSSI Smart TV Launcher

แอปพลิเคชัน **Smart TV Launcher (Big Picture Mode)** สำหรับ Ubuntu Linux พัฒนาด้วย **Tauri v2 + Lit + Rust** ออกแบบหน้าตาแบบ **10-foot UI** เพื่อให้ควบคุมผ่านคีย์บอร์ดหรือรีโมทจากระยะไกลได้อย่างลื่นไหล พร้อมเปิดรับชม **YouTube (Leanback TV)** และ **Netflix (Widevine DRM)** ในโหมดเต็มจอเสมือนสมาร์ททีวีจริง

เอกสารความต้องการของระบบฉบับเต็มสามารถดูได้ที่ [docs/REQUIREMENT.md](docs/REQUIREMENT.md) และแนวทางการพัฒนาสำหรับ AI Agent ดูได้ที่ [AGENTS.md](AGENTS.md)

---

## ฟีเจอร์หลัก (MVP)

- **10-Foot Home Launcher UI:** การ์ดแอปขนาดใหญ่ชัดเจนสำหรับ **YouTube** และ **Netflix** รองรับการเลื่อน Focus ด้วยปุ่มลูกศรซ้าย-ขวาแบบไม่หลุด Focus และซ่อนเคอร์เซอร์เมาส์อัตโนมัติเมื่อไม่ขยับเกิน 3 วินาที
- **YouTube TV & Netflix Kiosk Mode:**
  - เปิด YouTube ในโหมด Leanback (`https://www.youtube.com/tv`) พร้อม Smart TV User-Agent ที่บังคับด้วยปุ่มลูกศรได้ 100%
  - เปิด Netflix (`https://www.netflix.com`) ผ่าน Google Chrome แท้เพื่อรองรับ Widevine DRM
  - แยก Browser Profile เฉพาะโหมดทีวีไว้ที่ `~/.local/share/smarttv-launcher/chrome-profile` เพื่อจำ Login แยกจากเบราว์เซอร์หลักและควบคุม Process ได้แม่นยำ
- **Global Return-to-Home Shortcut:** กด `F12` หรือ `Alt+Home` ขณะดูสตรีมมิ่งเพื่อปิดแอปอย่างนุ่มนวล (`SIGTERM`) และสลับกลับมาหน้า Launcher ทันที
- **Mobile Web Remote (สแกน QR Code ใช้มือถือเป็นรีโมท):**
  - สแกน QR Code จากบนหน้าจอทีวีเพื่อเปิดหน้าเว็บรีโมทบนสมาร์ทโฟนผ่านวง Wi-Fi เดียวกันทันทีโดยไม่ต้องลงแอป
  - รองรับ D-Pad / Touchpad, ปุ่ม Back / Home / Play-Pause, ปรับระดับเสียง/Mute แบบซิงก์สองทาง และปุ่มลัดเปิด YouTube / Netflix ทั้งขณะอยู่หน้าหลักและขณะดูสตรีมมิ่ง
- **OS Audio & Power Integration:**
  - ป้องกันจอดับ/เครื่องหลับอัตโนมัติตลอดเวลาที่เปิด Launcher ด้วย `systemd-inhibit`
  - ปรับระดับเสียงและสลับช่องสัญญาณเสียงออก HDMI ผ่าน `wpctl` (PipeWire) บนหน้าหลักโดยตรง
  - จัดการ Cleanup โปรเซสลูกทั้งหมดอัตโนมัติเมื่อปิดโปรแกรม ไม่ทิ้งโปรเซสค้างในระบบ

---

## Tech Stack

- **Desktop Framework:** [Tauri v2](https://v2.tauri.app/) (Rust Backend + WebView Frontend)
- **Frontend:** [Lit](https://lit.dev/) + TypeScript + Vite (Web Components)
- **Backend / System Integration:** Rust (`std::process`, `tauri-plugin-global-shortcut`, PipeWire `wpctl`, `systemd-inhibit`)
- **Streaming Runtime:** `google-chrome-stable` (Kiosk Mode + Isolated User Data Dir)

---

## System Prerequisites (Ubuntu Linux)

### 1. ติดตั้ง Runtime สำหรับใช้งานจริง
ต้องติดตั้ง **Google Chrome Stable** (จำเป็นสำหรับ Widevine DRM บน Netflix):

```bash
wget -q -O - https://dl.google.com/linux/linux_signing_key.pub | sudo gpg --dearmor -o /usr/share/keyrings/google-chrome.gpg
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/google-chrome.gpg] http://dl.google.com/linux/chrome/deb/ stable main" | sudo tee /etc/apt/sources.list.d/google-chrome.list
sudo apt update && sudo apt install -y google-chrome-stable
```

ตรวจสอบเครื่องมือระบบที่มีมาให้บน Ubuntu มาตรฐาน:
- `wpctl` (PipeWire) หรือ `pactl` (PulseAudio)
- `systemd-inhibit`

### 2. ติดตั้ง Build Dependencies สำหรับนักพัฒนา
ติดตั้งไลบรารีระบบสำหรับ Tauri v2 บน Ubuntu:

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

และติดตั้งเครื่องมือหลัก:
- **Node.js** `v20+` และ `npm` หรือ `pnpm`
- **Rust** ผ่าน `rustup` (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)

---

## การเริ่มต้นพัฒนาและ Build (Development & Packaging)

```bash
# 1. ติดตั้ง Frontend Dependencies
npm install

# 2. รันโหมดพัฒนา (Tauri Dev Mode)
npm run tauri dev
# หรือ cargo tauri dev

# 3. Build แพ็กเกจสำหรับติดตั้ง (.deb และ AppImage)
npm run tauri build
# หรือ cargo tauri build
```

ไฟล์ติดตั้งที่ได้หลังการ Build จะอยู่ในโฟลเดอร์ `src-tauri/target/release/bundle/` (ทั้ง `.deb` และ `.AppImage`)

---

## ปุ่มควบคุมและคีย์ลัด (Keyboard Shortcuts)

| ปุ่มลัด | การทำงาน | ขอบเขต |
| :--- | :--- | :--- |
| `ArrowLeft` / `ArrowRight` | เลื่อนสลับ Focus ระหว่างการ์ดแอปและปุ่มบนหน้าจอ | หน้า Home Launcher |
| `Enter` / `Space` | เปิดแอปหรือกดปุ่มที่กำลัง Focus อยู่ | หน้า Home Launcher |
| `R` | เปิดหน้าต่าง QR Code สำหรับเชื่อมสมาร์ทโฟนเป็นรีโมท | หน้า Home Launcher |
| `F12` หรือ `Alt+Home` | ปิดแอปสตรีมมิ่งที่เปิดอยู่และกลับสู่หน้าหลักทันที | **Global** (ใช้ได้ขณะดู YouTube/Netflix) |
| `Ctrl+Q` (หรือ `Q` บนหน้า Home) | ปิดโปรแกรม Smart TV Launcher กลับสู่ Ubuntu Desktop | หน้า Home Launcher |

> **หมายเหตุ:** ระบบจงใจไม่ใช้ปุ่ม `ESC` เป็นปุ่มกลับหน้าหลัก เพื่อไม่ให้ชนกับปุ่มย้อนกลับภายใน YouTube TV และ Netflix

---

## โครงสร้างโปรเจกต์ (Target Structure)

```text
dssi-smart-tv/
├── docs/
│   └── REQUIREMENT.md      # เอกสาร SRS ฉบับเต็มสำหรับ MVP
├── src/                    # Frontend (Lit + TypeScript + CSS สำหรับ 10-foot UI)
├── src-tauri/              # Backend (Rust Tauri v2, Process Manager, Audio & Inhibitor)
├── AGENTS.md               # คู่มือสถาปัตยกรรมและกฎเหล็กสำหรับ AI Coding Agents
└── README.md               # เอกสารแนะนำโปรเจกต์และการติดตั้ง
```
