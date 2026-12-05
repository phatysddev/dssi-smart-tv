# DSSI Game SDK v1 — คู่มือนักพัฒนาเกม

DSSI Smart TV รองรับระบบ **Game Hub** ที่เปลี่ยนสมาร์ทโฟนของผู้เล่น (1–2 คน) ให้กลายเป็นจอยเกมผ่านการสแกน QR Code บนจอทีวี นักพัฒนาสามารถสร้างเกมด้วยเทคโนโลยีเว็บใดก็ได้ (HTML5 Canvas, TypeScript/Vite, Phaser, PixiJS หรือ WebAssembly เช่น Godot Web Export) เพียงวางโฟลเดอร์เกมลงใน `games/<game-id>/` พร้อมไฟล์ `manifest.json`

---

## 1. โครงสร้างโฟลเดอร์เกม

```text
games/
└── my-game/                  # ชื่อโฟลเดอร์ต้องตรงกับ "id" ใน manifest.json ([a-z0-9-_])
    ├── manifest.json         # ข้อมูลเกมและรูปแบบปุ่มบนจอยมือถือ
    ├── index.html            # ไฟล์เริ่มต้นของเกม
    └── assets/               # ไฟล์สคริปต์ ภาพ เสียง หรือ .wasm / .pck เพิ่มเติม (ถ้ามี)
```

สามารถวางโฟลเดอร์เกมได้ในตำแหน่งต่อไปนี้ (เรียงตามลำดับความสำคัญ):
1. โฟลเดอร์ที่กำหนดผ่าน `DSSI_GAMES_DIR=/path/to/games`
2. `~/.local/share/smarttv-launcher/games/<game-id>/` (แนะนำสำหรับเครื่องที่ติดตั้งผ่าน `.deb` / `AppImage` เพราะไม่ต้องใช้สิทธิ์ root)
3. โฟลเดอร์เกมมาตรฐานที่มากับแพ็กเกจติดตั้ง (`games/` ใน Tauri resource bundle หรือ `./games` ตอนพัฒนา)

---

## 2. รูปแบบไฟล์ `manifest.json`

```json
{
  "id": "my-game",
  "name": "My Awesome Game",
  "description": "คำอธิบายสั้นๆ แสดงบนการ์ดเลือกเกม",
  "minPlayers": 1,
  "maxPlayers": 2,
  "entry": "index.html",
  "controller": {
    "stick": "dpad",
    "buttons": ["a", "b"]
  },
  "sdk": 1
}
```

| ฟิลด์ | ประเภท | คำอธิบาย |
| :--- | :--- | :--- |
| `id` | `string` | รหัสเกม `[a-z0-9-_]` ยาวไม่เกิน 32 ตัวอักษร และต้องตรงกับชื่อโฟลเดอร์ |
| `name` | `string` | ชื่อเกมที่จะแสดงบนทีวีและบนหน้าจอจอยมือถือ |
| `description` | `string` | คำอธิบายสั้นๆ (ไม่บังคับ) |
| `minPlayers` | `1 \| 2` | จำนวนผู้เล่นขั้นต่ำก่อนซ่อนหน้าจอ Lobby QR อัตโนมัติ |
| `maxPlayers` | `1 \| 2` | จำนวนผู้เล่นสูงสุด (หากยังมีสล็อตว่าง จะแสดง QR ขนาดเล็กมุมขวาล่างให้ผู้เล่นคนที่ 2 สแกนตามเข้ามาได้ตลอด) |
| `entry` | `string` | ไฟล์ HTML หลักของเกม (ค่าเริ่มต้น `"index.html"`) |
| `controller.stick` | `"dpad" \| "joystick"` | ฝั่งซ้ายของจอยมือถือ: `"dpad"` ส่งปุ่ม `up/down/left/right`, `"joystick"` ส่งแกนต่อเนื่อง `axis` (`x, y` ในช่วง `-1..1`) |
| `controller.buttons` | `("a" \| "b" \| "x" \| "y")[]` | ปุ่มกดฝั่งขวาของจอยมือถือ (1–4 ปุ่ม; ปุ่ม `START` มีให้บนแถบด้านบนเสมอ) |
| `sdk` | `1` | เวอร์ชันของ DSSI Game SDK |

---

## 3. การใช้งาน `DSSI` SDK ในเกม

โหลดสคริปต์ SDK จากเซิร์ฟเวอร์ภายในของทีวี (และอ้างอิง TypeScript types จาก `sdk/dssi-game-sdk.d.ts` ได้หากใช้ TypeScript):

```html
<script src="/games/_sdk/dssi-game-sdk.js"></script>
<script>
  // 1. รับอีเวนต์เมื่อผู้เล่นกด/ปล่อยปุ่ม
  DSSI.on("press", (e) => {
    // e = { slot: 1 | 2, button: "up"|"down"|"left"|"right"|"a"|"b"|"x"|"y"|"start", pressed: true }
    if (e.button === "start") togglePause();
  });

  // 2. หรืออ่านสถานะปุ่มแบบ Polling ใน Game Loop (60fps)
  function update(dt) {
    if (DSSI.isDown(1, "up")) player1.y -= 300 * dt;
    const stick = DSSI.axis(1); // { x: -1..1, y: -1..1 } สำหรับโหมด joystick
  }

  // 3. อีเวนต์ผู้เล่นเข้า/ออกระหว่างเกม
  DSSI.on("playerJoin", ({ slot }) => console.log(`P${slot} joined`));
  DSSI.on("playerLeave", ({ slot }) => console.log(`P${slot} left`));

  // 4. สั่งสั่นจอยมือถือของผู้เล่น (1..600 ms)
  DSSI.vibrate(1, 80);

  // 5. แสดง/ซ่อนแผ่น QR Code เชิญผู้เล่น (เช่น ในหน้า Pause)
  DSSI.showJoin(true);

  // 6. แจ้งทีวีว่าโหลดเกมเสร็จพร้อมแสดงผลแล้ว
  DSSI.ready();
</script>
```

### สรุปเมธอดทั้งหมดของ `window.DSSI`

- `DSSI.ready()` — ซ่อนหน้าจอ Loading ของโฮสต์เมื่อเกมพร้อมเล่น
- `DSSI.on(event, fn)` / `DSSI.off(event, fn)` — สมัครรับอีเวนต์ `"init"`, `"players"`, `"playerJoin"`, `"playerLeave"`, `"input"`, `"press"`, `"release"`, `"axis"`, `"pause"`, `"resume"`
- `DSSI.isDown(slot, button)` — คืนค่า `boolean` ว่าผู้เล่น `slot` (`1 | 2`) กำลังกดปุ่มค้างอยู่หรือไม่
- `DSSI.axis(slot)` — คืนค่า `{ x, y }` (`-1..1`) ของอนาล็อกสติ๊ก
- `DSSI.players()` / `DSSI.connectedCount()` — รายชื่อสล็อต `{ slot, connected }` และจำนวนผู้เล่นที่เชื่อมต่ออยู่
- `DSSI.vibrate(slot, ms)` — สั่งสั่นมือถือของผู้เล่น `slot`
- `DSSI.showJoin(visible)` — เปิด/ปิดหน้าต่าง QR Code สำหรับสแกนเข้าจอย
- `DSSI.exit()` — ออกจากเกมกลับสู่หน้าเลือกเกม Game Hub

---

## 4. โหมดพัฒนาเกมบนคอมพิวเตอร์ (Standalone Dev Mode)

เมื่อเปิดไฟล์เกมในเบราว์เซอร์ทั่วไปโดยไม่ได้รันผ่าน DSSI Smart TV (`DSSI.hosted === false`) ตัว SDK จะจำลองผู้เล่น 2 คนผ่านคีย์บอร์ดให้อัตโนมัติทันที:

- **ผู้เล่น P1:** ปุ่มลูกศร `Arrow Keys` + `Enter` (`A`) + `Shift` (`B`) + `Space` (`START`)
- **ผู้เล่น P2:** `W A S D` + `F` (`A`) + `G` (`B`) + `Tab` (`START`)

---

## 5. ความปลอดภัยและข้อจำกัดของ Sandbox

- เกมรันอยู่ใน `<iframe sandbox="allow-scripts">` ที่มี Origin แยกขาดจากหน้าหลัก และ**ไม่สามารถเรียก Tauri IPC หรือเข้าถึงระบบไฟล์ของเครื่องได้**
- ไฟล์เกมเสิร์ฟเฉพาะบน `127.0.0.1` ให้แก่หน้าจอทีวีเท่านั้น ไม่เปิดออกสู่ LAN หรือ Public Tunnel (สมาร์ทโฟนเข้าถึงได้เฉพาะหน้าจอย `/game` และ `/game/ws` ที่มี Session Token เฉพาะรอบการเล่น)
- ปุ่มระบบ `Esc` (กลับหน้าเลือกเกม) และ `F12` / `Alt+Home` (กลับหน้าหลักทีวี) ทำงานได้เสมอและจะยกเลิก Session Token ของห้องเกมทันทีเมื่อออก
