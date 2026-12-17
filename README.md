# Roblox DEX AI — Native Rust Desktop Studio

โปรแกรม Desktop ภาษา **Rust (`tao` + `wry` WebView2 + `axum` + `rusqlite` + `rust-embed`)** ที่ใช้ระบบ GUI/Design System แบบ `ryzex-desktop` และเลย์เอาต์ 3 คอลัมน์แบบ 1:1 สำหรับ:
- เชื่อมต่อกับ Roblox DataModel แบบเรียลไทม์ผ่าน Local Rust HTTP Bridge
- ดูโครงสร้าง **DEX Explorer** + **Properties Inspector**
- แชทกับ AI พร้อมแนบ Runtime Snapshot และไฟล์ `.lua`/`.luau`/รูปภาพ
- เพิ่มผู้ให้บริการ AI เองได้ไม่จำกัด (OpenAI-Compatible, Anthropic Claude, Ollama, LM Studio, OpenRouter, Gemini, DeepSeek, Groq, Custom)
- เชื่อมต่อและใช้งาน **OpenCode** ได้โดยตรงในโปรแกรม (ทั้งโหมด Direct CLI และ Embedded `opencode serve`)

---

## สถาปัตยกรรมระบบ (System Architecture)

```text
+-----------------------------------------------------------------------+
|  Roblox DEX AI Native Desktop App (roblox-dex-ai.exe)                 |
|                                                                       |
|  [Native Window: tao + wry WebView2]                                  |
|    └── React 19 + Tailwind v4 + Noto Sans Thai + Google Sans Code     |
|        ├── Left:   แชท Roblox (Multi-session, Search, Rename/Delete)  |
|        ├── Center: Connection Card + AI Chat + Markdown/Luau Runner   |
|        └── Right:  DEX Explorer Tree + Search/Filter + Properties     |
|                             │ (Loopback + Bearer Token + SSE)         |
|  [Embedded Axum Server: 127.0.0.1:18840]                              |
|    ├── UI API:     /api/bootstrap, /api/events (SSE), /api/chats/*    |
|    ├── Providers:  /api/providers/* (OpenAI-compat, Claude, Ollama)   |
|    ├── OpenCode:   /api/opencode/* (CLI `opencode run --format json`  |
|    │                + Managed `opencode serve`)                       |
|    └── Bridge API: GET  /api/roblox/loader?token=rbt_...              |
|                    GET  /api/roblox/studio-plugin?token=rbt_...       |
|                    POST /api/roblox/agent (connect/poll/heartbeat/    |
|                                            snapshot/result)           |
|                             │                                         |
|  [SQLite Store: %LOCALAPPDATA%\roblox-dex-ai\roblox_dex_ai.db]        |
|    └── chats, messages, commands, providers, settings                 |
+-----------------------------------------------------------------------+
                               ▲
                               │ HTTP JSON Polling (2s poll / 15s hb)
                               ▼
              [Roblox Studio / Luau Connector Script]
```

## โฟลว์การทำงานของ Roblox Bridge
1. สร้างแชทใหม่ -> ระบบสร้าง `session_code` (`rbs_u_...`) และ `roblox_token` (`rbt_...`) แยกเฉพาะแชทนั้น
2. คัดลอก Loader Snippet หรือดาวน์โหลด `.lua` / Studio Plugin จากการ์ดเชื่อมต่อ:
   ```lua
   loadstring(game:HttpGet("http://127.0.0.1:18840/api/roblox/loader?token=rbt_..."))()
   ```
3. ฝั่ง Roblox ส่ง `POST /api/roblox/agent` ด้วย `action: "connect"` -> Rust บันทึกข้อมูล Player/Game และส่งคำสั่ง `scan` กลับทันที
4. ฝั่ง Roblox สแกน 9 Services (`Workspace`, `Players`, `Lighting`, `ReplicatedStorage`, `ServerStorage`, `StarterGui`, `StarterPack`, `StarterPlayer`, `SoundService`) ส่งกลับผ่าน `action: "snapshot"` -> Web UI อัปเดต DEX Explorer ผ่าน SSE ทันที
5. เวลา AI สร้างโค้ด Luau สามารถกดปุ่ม **รันใน Roblox** บนกล่องโค้ด -> Rust ใส่คำสั่ง `execute` ลงคิว -> ฝั่ง Roblox ดึงผ่าน `poll` มารันและส่งผลผ่าน `action: "result"`
6. กด **ยกเลิกการเชื่อมต่อ** -> Rust หมุน `roblox_token` ใหม่ทันที Token เก่าจะถูกปฏิเสธด้วย `401`

## การใช้งาน OpenCode ในโปรแกรม
- ตรวจจับ `opencode.exe` / `opencode.cmd` ในเครื่องอัตโนมัติ และโหลดรายการโมเดลทั้งหมดจาก `opencode models` เข้าสู่ตัวเลือกโมเดลมุมขวาบน
- **โหมด Direct CLI (ค่าเริ่มต้น)**: รัน `opencode run --format json -m <model>` แบบไร้หน้าต่าง console, ส่งไฟล์บริบท Runtime Snapshot (`-f`), สตรีมข้อความเข้าแชทผ่าน SSE, และจำ `--session` ต่อเนื่องให้แต่ละแชท
- **โหมด Attach Server**: กดปุ่มเปิด/หยุด `opencode serve --port 4096` ได้จากหน้าตั้งค่าแท็บ OpenCode หรือชี้ไปที่ Server URL ที่รันไว้เอง

## วิธี Build และรัน

### 1. Build Frontend
```powershell
cd web
npm install
npm run build
```

### 2. Build & Run Native Rust Desktop App
```powershell
# รันแบบ Debug
cargo run

# หรือ Build ไฟล์ .exe แบบ Release (ฝังหน้าเว็บไว้ในไฟล์เดียว)
cargo build --release
.\target\release\roblox-dex-ai.exe
```

### 3. รันแบบ Headless Server (ไม่เปิดหน้าต่าง)
```powershell
.\target\debug\roblox-dex-ai.exe --headless-port 18840
```

### 4. รัน Automated Tests
```powershell
cargo test
```
