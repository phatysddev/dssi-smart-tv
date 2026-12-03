# macOS Apple Silicon Build (`docs/build/macos/`)

โฟลเดอร์นี้สำหรับเก็บไฟล์ติดตั้ง **`.dmg` (Apple Silicon — `aarch64-apple-darwin`)** ของแอป **DSSI Smart TV**

> **ข้อจำกัดทางเทคนิคของ Apple / Tauri v2:** การแพ็กเกจ `.app` และ `.dmg` สำหรับ macOS Apple Silicon จำเป็นต้องลิงก์กับเฟรมเวิร์กของ macOS SDK (`WebKit.framework`, `AppKit.framework`), สร้างอิมเมจด้วย `hdiutil` และทำ Ad-hoc Code Signing (`codesign`) สำหรับชิป `arm64` จึงไม่สามารถสั่งคอมไพล์ไฟล์ `.dmg` จากบนเครื่อง Linux โดยตรงได้

ตัวโปรเจกต์ได้รับการปรับโค้ดฝั่ง Rust และตั้งค่าไอคอน `icon.icns` รองรับ macOS Apple Silicon ไว้ครบ 100% แล้ว สามารถสร้างไฟล์ `.dmg` ลงโฟลเดอร์นี้ได้ 2 วิธี:

---

## วิธีที่ 1: Build บนเครื่อง Mac โดยตรง (คำสั่งเดียว)

```bash
npm install
npm run build:macos
```

สคริปต์ `scripts/build-macos-dmg.sh` จะติดตั้ง target `aarch64-apple-darwin` (ถ้ายังไม่มี), สั่ง `tauri build` และคัดลอกไฟล์ `.dmg` มาไว้ที่ `docs/build/macos/` ให้อัตโนมัติ

---

## วิธีที่ 2: สั่ง Build จากเครื่อง Ubuntu ผ่าน GitHub Actions (`macos-14` M-series Runner)

หากทำงานอยู่บนเครื่อง Ubuntu และผูก GitHub Repository แล้ว สามารถสั่งให้เครื่อง Apple Silicon ของ GitHub Actions สร้างไฟล์ `.dmg` แล้วดาวน์โหลดกลับมาใส่ `docs/build/macos/` ได้ทันทีผ่าน `gh` CLI:

```bash
# 1. สั่งรัน Workflow สร้าง .dmg บนเครื่อง macos-14 (Apple Silicon)
gh workflow run build-macos.yml

# 2. ตรวจสอบสถานะจนเสร็จแล้วดาวน์โหลดไฟล์ .dmg ลง docs/build/macos/
gh run watch
gh run download -n dssi-smart-tv-macos-arm64-dmg -D docs/build/macos
```

---

## ข้อกำหนดการใช้งานบน macOS

1. ติดตั้ง **Google Chrome** ไว้ที่ `/Applications/Google Chrome.app` (จำเป็นสำหรับ Widevine DRM บน Netflix และโหมด Kiosk ของ YouTube TV)
2. หากขึ้นแจ้งเตือนแอปที่ไม่ได้ Notarize จาก Apple ตอนเปิดครั้งแรก ให้รันคำสั่งปลด Quarantine ครั้งเดียว:
   ```bash
   xattr -cr "/Applications/DSSI Smart TV.app"
   ```
3. *(ทางเลือก)* หากต้องการสลับช่องสัญญาณเสียง (HDMI / ลำโพง / AirPods) ผ่านเมนูในแอปบน macOS สามารถติดตั้ง `brew install switchaudio-osx` เพิ่มเติมได้ (การปรับระดับเสียงและ Mute ทำงานได้ทันทีผ่าน `osascript` ของ macOS โดยไม่ต้องลงอะไรเพิ่ม)
