# DSSI Game SDK v1 — คู่มือนักพัฒนาเกม

DSSI Smart TV มาพร้อม **DSSI Game SDK v1** ที่ทำหน้าที่เป็น 2D Couch-TV Game Engine ขนาดกะทัดรัดในตัว ช่วยให้นักพัฒนาสร้างเกม 1–2 คนบนทีวีด้วยโค้ดเพียงไม่กี่สิบบรรทัด โดยได้ระบบ **จอยมือถือ via QR, บันทึกข้อมูลเกมถาวร, เสียงซินธ์ + เพลงประกอบ, เอฟเฟกต์อนุภาค/สั่นกล้อง, จอย USB/Bluetooth, และเมนูหยุดชั่วคราว (Pause Menu)** พร้อมใช้งานทันที

เริ่มต้นเร็วที่สุดด้วยการคัดลอกโฟลเดอร์ต้นแบบ [`games/_template/`](../games/_template/) ไปเป็น `games/<your-game-id>/`

---

## 1. โครงสร้างโฟลเดอร์เกมและตำแหน่งติดตั้ง

```text
games/
└── my-game/                  # ชื่อโฟลเดอร์ต้องตรงกับ "id" ใน manifest.json ([a-z0-9-_])
    ├── manifest.json         # ข้อมูลเกม รูปแบบจอย และป้ายชื่อปุ่มบนมือถือ
    ├── index.html            # ไฟล์เริ่มต้นของเกม
    └── assets/               # ไฟล์สคริปต์ ภาพ เสียง หรือ .wasm / .pck เพิ่มเติม (ถ้ามี)
```

ลำดับความสำคัญในการค้นหาโฟลเดอร์เกม:
1. โฟลเดอร์ที่กำหนดผ่าน `DSSI_GAMES_DIR=/path/to/games`
2. `~/.local/share/smarttv-launcher/games/<game-id>/` (สำหรับติดตั้งเกมเพิ่มเองโดยไม่ต้องใช้สิทธิ์ root)
3. โฟลเดอร์เกมมาตรฐานที่ติดมากับแพ็กเกจติดตั้ง (`resource_dir/games` หรือ `./games` ตอนพัฒนา)

---

## 2. รูปแบบไฟล์ `manifest.json`

```json
{
  "id": "my-game",
  "name": "My Awesome Game",
  "description": "คำอธิบายสั้นๆ แสดงบนการ์ดเลือกเกม",
  "genre": "Arcade",
  "accent": "#4f9dff",
  "cover": "cover.webp",
  "minPlayers": 1,
  "maxPlayers": 2,
  "entry": "index.html",
  "controller": {
    "stick": "joystick",
    "buttons": ["a", "b"],
    "labels": {
      "a": "DASH",
      "b": "BOMB"
    }
  },
  "sdk": 1
}
```

| ฟิลด์ | ประเภท | คำอธิบาย |
| :--- | :--- | :--- |
| `id` | `string` | รหัสเกม `[a-z0-9-_]` ยาวไม่เกิน 32 ตัวอักษร และต้องตรงกับชื่อโฟลเดอร์ |
| `name` | `string` | ชื่อเกมที่แสดงบนทีวีและบนหน้าจอจอยมือถือ |
| `description` | `string` | คำอธิบายสั้นๆ (ไม่บังคับ) |
| `genre` | `string` | แนวเกมแสดงบนการ์ด Hero Spotlight (ไม่เกิน 32 ตัวอักษร, ไม่บังคับ) |
| `accent` | `"#RRGGBB"` | สีธีมหลักของเกมบนหน้า Game Hub และพื้นหลังเรืองแสง (ไม่บังคับ) |
| `cover` | `string` | ไฟล์ภาพปก 16:9 (`.webp`/`.png`/`.jpg`/`.svg`, ไม่เกิน 2 MB) — หากไม่ระบุ ระบบจะค้นหา `cover.webp` / `cover.png` / `cover.jpg` / `cover.svg` ให้อัตโนมัติ |
| `minPlayers` / `maxPlayers` | `1 \| 2` | จำนวนผู้เล่นขั้นต่ำและสูงสุด (หากมีสล็อตว่างจะขึ้น QR มุมขวาล่างตลอด) |
| `entry` | `string` | ไฟล์ HTML หลักของเกม (ค่าเริ่มต้น `"index.html"`) |
| `controller.stick` | `"dpad" \| "joystick" \| "none"` | ฝั่งซ้ายของจอยมือถือ (`"none"` จะซ่อนคันโยกและขยายปุ่มกดให้อยู่ตรงกลาง เหมาะกับเกม Quiz / Party) |
| `controller.buttons` | `("a" \| "b" \| "x" \| "y")[]` | ปุ่มกดฝั่งขวา (1–4 ปุ่ม; มีปุ่ม `START` ให้บนแถบด้านบนเสมอ) |
| `controller.labels` | `Record<"a"\|"b"\|"x"\|"y", string>` | ป้ายกำกับสั้นๆ ใต้ตัวอักษรปุ่ม (ไม่เกิน 12 ตัวอักษร) และเปลี่ยนแบบเรียลไทม์ระหว่างเล่นได้ผ่าน `DSSI.setController` |
| `sdk` | `1` | เวอร์ชันของ DSSI Game SDK |

> **หมายเหตุ:** หากเกมบันทึกคีย์ `bestScore`, `best` หรือ `career.bestScore` ไว้ใน `DSSI.storage` ตัว Game Hub จะดึงค่าสถิติสูงสุดมาแสดงเป็นเหรียญรางวัลบนหน้าเลือกเกมให้อัตโนมัติ

---

## 3. เริ่มต้นสร้างเกมใน 30 บรรทัด (`DSSI.createGame`)

```html
<script src="/games/_sdk/dssi-game-sdk.js"></script>
<script>
  DSSI.createGame({
    bg: "#060810",
    init(g) {
      this.x = g.width / 2;
      this.y = g.height / 2;
      DSSI.audio.startArp({ bpm: 124 });
    },
    update(dt, g) {
      const v = DSSI.vec(1); // รวม Analog + D-Pad + คีย์บอร์ด + จอย USB/BT
      this.x = DSSI.math.clamp(this.x + v.x * 320 * dt, 30, g.width - 30);
      this.y = DSSI.math.clamp(this.y + v.y * 320 * dt, 30, g.height - 30);

      if (DSSI.pressed(1, "a")) {
        g.fx.burst(this.x, this.y, "#4f9dff", 16);
        g.stage.shake(6, 0.15);
        DSSI.sfx.coin();
        DSSI.haptic.tap(1);
      }
    },
    draw(g) {
      DSSI.draw.glowCircle(g.ctx, this.x, this.y, 22, "#4f9dff");
    },
  });
</script>
```

> สามารถดู TypeScript types ฉบับเต็มได้ที่ [`sdk/dssi-game-sdk.d.ts`](../sdk/dssi-game-sdk.d.ts)

---

## 4. สรุป API ทั้งหมดของ `window.DSSI`

### 4.1 อินพุตแบบรวมศูนย์ (Phone WS + Keyboard + USB/BT Gamepad)
- `DSSI.vec(slot, deadzone = 0.16)` → `{ x, y, mag, angle, active }` รวมอินพุตจากคันโยกอนาล็อก, D-Pad, คีย์บอร์ด และจอย USB/Bluetooth อัตโนมัติ
- `DSSI.isDown(slot, btn)` / `DSSI.pressed(slot, btn)` / `DSSI.released(slot, btn)` / `DSSI.anyPressed(btn)`
- `DSSI.onMenu(fn)` → รับ `{ slot, action: "up" | "down" | "left" | "right" | "confirm" | "cancel" | "start" }` พร้อมระบบเลื่อนซ้ำเมื่อดันอนาล็อกค้าง
- `DSSI.on("press" | "release" | "axis" | "playerJoin" | "playerLeave" | "players" | "init", fn)`
- *(หากใช้ Game Loop เองแทน `createGame` ให้เรียก `DSSI.stepInput(dt)` ต้นเฟรมเพื่อให้ `pressed`/`released`/`onMenu` และจอย USB ทำงาน)*

### 4.2 ปรับแต่งจอยมือถือและการสั่น (Phone Gamepad & Haptics)
- `DSSI.setController(spec, slot = 0)` — เปลี่ยน Layout/ปุ่ม/ป้ายชื่อปุ่มบนมือถือแบบเรียลไทม์ (`slot = 0` คือเปลี่ยนทุกเครื่อง, `1` หรือ `2` คือเฉพาะคน)
- `DSSI.setPadHud(slot, text, accent?)` — แสดงข้อความสถานะสั้นๆ (สูงสุด 40 ตัวอักษร) และเปลี่ยนสีธีม (`#RRGGBB`) บนแถบด้านบนของจอยมือถือ (SDK ทำ deduplication และ throttle `120ms` ให้อัตโนมัติ เรียกใน `update()` ได้เลย)
- `DSSI.vibrate(slot, msOrPattern)` — สั่งสั่น `ms` หรือรูปแบบ `[65, 35, 130]` (`slot = 0` สั่นทุกเครื่อง)
- `DSSI.haptic`: `.tap(slot)`, `.heavy(slot)`, `.explosion(slot)`, `.powerup(slot)`, `.error(slot)`

### 4.3 ระบบบันทึกข้อมูลเกมถาวร (`DSSI.storage`)
บันทึกข้อมูลเป็น JSON บนดิสก์ฝั่งโฮสต์ (`~/.local/share/smarttv-launcher/game-data/<game-id>.json`, ขนาดสูงสุด 64 KB / 128 คีย์) ไม่ติดข้อจำกัด `localStorage` ของ Sandbox iframe:
- `DSSI.storage.get(key, fallback?)` / `.set(key, val)` / `.remove(key)` / `.clear()` / `.all()` / `.flush()`

### 4.4 เสียงซินธ์และเพลงประกอบ (`DSSI.sfx` & `DSSI.audio`)
- `DSSI.sfx`: `.blip()`, `.coin()`, `.laser()`, `.boom()`, `.hit()`, `.jump()`, `.powerup()`, `.countdown(n)`, `.win()`, `.lose()`, `.uiMove()`, `.uiSelect()`, `.uiBack()`, `.tone(freq, dur, wave, gain, slideTo)`
- `DSSI.audio`: `.setSfxVolume(0..1)`, `.setBgmVolume(0..1)`, `.startArp({ notes, bass, bpm, wave })`, `.setBgmBpm(bpm)`, `.stopBgm()`

### 4.5 คณิตศาสตร์ เอฟเฟกต์ และตัวช่วยวาด (`DSSI.math`, `DSSI.fx`, `DSSI.draw`, `DSSI.createStage`)
- `DSSI.math`: `clamp`, `lerp`, `damp`, `dist`, `angle`, `angleDiff`, `rand`, `randInt`, `pick`, `chance`, `circleHit`, `rectHit`, `circleRectHit`
- `DSSI.fx`: `burst(x, y, color, count, speed)`, `ring(x, y, maxR, color, dur)`, `popup(x, y, text, color, dur)`, `update(dt)`, `draw(ctx)`, `create()`
- `DSSI.draw`: `panel(ctx, x, y, w, h, opts)`, `pill(...)`, `bar(...)`, `glowCircle(...)`, `text(...)`
- `DSSI.createStage(opts)`: จัดการ Canvas HiDPI 1280×720, `pointer`, `shake(mag, dur)`, `hitStop(ms)`, `flash(color, dur)`

### 4.6 วงจรชีวิตเกม
- `DSSI.ready()` — ซ่อนหน้าจอ Loading (เรียกให้อัตโนมัติเมื่อใช้ `DSSI.createGame`)
- `DSSI.showJoin(visible)` — เปิด/ปิดหน้าต่าง QR Code เชิญผู้เล่น
- `DSSI.exit()` — บันทึก `storage` ที่ค้างอยู่แล้วกลับหน้า Game Hub

---

## 5. โหมดพัฒนาบนคอมพิวเตอร์ (Standalone Dev Mode)

เมื่อเปิดไฟล์ `games/<id>/index.html` ในเบราว์เซอร์ทั่วไปโดยไม่ได้รันผ่าน DSSI Smart TV (`DSSI.hosted === false`):
- **ผู้เล่น P1:** `Arrow Keys` + `Enter` / `Z` (`A`) + `Shift` / `X` (`B`) + `C` (`X`) + `V` (`Y`) + `Space` (`START`)
- **ผู้เล่น P2:** `W A S D` + `F` (`A`) + `G` (`B`) + `H` (`X`) + `J` (`Y`) + `Tab` (`START`)
- **กด `F2`:** เปิด/ปิด **Dev Inspector** สำหรับดู FPS และจำลองผู้เล่น `P1` / `P2` เข้า-ออกระหว่างทดสอบ
