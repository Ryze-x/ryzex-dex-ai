<div align="center">

<img src="assets/logo.jpg" width="120" alt="โลโก้ Ryzex DEX AI" style="border-radius: 24px">

# Ryzex DEX AI

**โปรแกรม Desktop ภาษา Rust สำหรับสำรวจ Roblox DataModel (DEX) แบบสด + สตูดิโอ AI Agent & OpenCode ในตัว**

แอปเดสก์ท็อปไฟล์เดียวสำหรับ Windows ที่เชื่อม Roblox DataModel แบบเรียลไทม์ผ่าน Local Rust Bridge ดูโครงสร้าง **DEX Explorer** + **Properties** สดๆ พร้อม AI Agent ที่มีเครื่องมือตรวจเกมในตัว 15 ตัว วางแผนเป็นขั้นตอน เขียนและกดรันโค้ด Luau ได้ทันที

<a href="https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe"><img src="assets/button-download.svg" alt="ดาวน์โหลด ryzex-dex-ai.exe สำหรับ Windows" width="262"></a>

<sub>Windows 10 / 11 · [บันทึกการอัปเดต](https://github.com/ZixRead/ryzex-dex-ai/releases/latest) · [English](README.md)</sub>

[![Release](https://img.shields.io/github/v/release/ZixRead/ryzex-dex-ai?label=download&color=6366F1)](https://github.com/ZixRead/ryzex-dex-ai/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-34D399)](LICENSE)
[![Stars](https://img.shields.io/github/stars/ZixRead/ryzex-dex-ai?color=FBBF24)](https://github.com/ZixRead/ryzex-dex-ai/stargazers)
![Windows 10 / 11](https://img.shields.io/badge/Windows-10%20%2F%2011-38BDF8)
![Rust + React 19](https://img.shields.io/badge/Rust%20%2B%20React%2019-Native%20WebView2-818CF8)

<br>

<img src="assets/hero-showcase.jpg" alt="หน้าตาโปรแกรม Ryzex DEX AI แบบ 3 คอลัมน์ แสดงแชท แผนงาน AI พร้อมปุ่มรัน Luau และ DEX Explorer" width="900">

**เช็คจากเกมจริง วางแผนชัดเจน จบงานเป็นโค้ด Luau ที่รันได้จริงโดยไม่ต้องเดา**

<a href="https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe"><img src="assets/button-download.svg" alt="ดาวน์โหลด ryzex-dex-ai.exe สำหรับ Windows" width="262"></a>

</div>

---

## ทำไมต้อง Ryzex DEX AI

เวลาสั่ง AI ทั่วไปเขียนสคริปต์ Roblox มักจะต้องก๊อปชื่อโฟลเดอร์ไปแปะเอง นั่งเดาชื่อ `RemoteEvent` แล้วแก้ error `attempt to index nil` ซ้ำๆ เพราะ AI ไม่เห็นโครงสร้างจริงในเกม

**Ryzex DEX AI** เชื่อม DataModel จริงของ Roblox เข้ากับหน้าต่าง AI Agent บนเครื่องคุณโดยตรง แยกโทเคนเชื่อมต่อให้ทุกแชท พร้อม DEX Explorer ด้านขวาและเครื่องมือตรวจสด 15 ตัว ทำให้ AI เช็คพิกัด, Attributes, Remotes, กล้อง และความสามารถของ UI จริงก่อนลงมือเขียนโค้ด

- **ไฟล์เดียวจบ (~11 MB):** เขียนด้วย Rust (`tao` + `wry` WebView2 + `axum` + `rusqlite`) ฝังหน้าเว็บ React 19 ไว้ในไฟล์ `.exe` ไม่มี Electron กินแรม ไม่มีเซิร์ฟเวอร์กลาง
- **ใช้ได้ทุกค่าย AI + OpenCode:** รองรับ OpenAI-Compatible, Anthropic Claude, Ollama, LM Studio, OpenRouter, DeepSeek, Gemini, ค่าย Custom และ **OpenCode** (ทั้ง Direct CLI และ `opencode serve`)
- **รันงานยาวไม่หลุดง่าย:** มีระบบ retry อัตโนมัติเมื่อ upstream stream หลุด (สลับ SSE → non-stream), ระบบต่อคิวข้อความพร้อมแก้ข้อความในคิวได้ทันที และปุ่ม **รันงานต่อจากที่ค้าง** ในการ์ดเดิม
- **ข้อมูลอยู่บนเครื่อง 100%:** แชท, สแนปชอต, สกิล และตั้งค่าทั้งหมดเก็บใน SQLite (`WAL` mode) บนเครื่องคุณเท่านั้น

## เริ่มต้นใช้งาน

1. [**ดาวน์โหลด `ryzex-dex-ai.exe`**](https://github.com/ZixRead/ryzex-dex-ai/releases/latest/download/ryzex-dex-ai.exe) (หรือ [บิลด์เองจากซอร์สโค้ด](#วิธีบิลด์และรันเอง)) แล้วเปิดโปรแกรม
2. เพิ่ม API Key ของค่าย AI ที่ใช้ใน **ตั้งค่า → ผู้ให้บริการ AI** (หรือใช้ **OpenCode** ที่มีในเครื่องได้เลย)
3. คัดลอกสคริปต์ Connector ด้านบนของแชท (หรือดาวน์โหลดปลั๊กอิน Roblox Studio `.lua`) ไปรันใน Roblox — แถบ **DEX Explorer** ด้านขวาจะสแกนข้อมูลเกมเข้ามาอัตโนมัติ แล้วสั่งงาน AI ได้ทันที

> หาก Windows SmartScreen แจ้งเตือนเพราะไฟล์ยังไม่ได้เซ็น Certificate: กด *More info → Run anyway* หรือบิลด์เองจากซอร์สโค้ดด้านล่าง

## ฟีเจอร์เด่น

### เครื่องมือ AI Agent ในตัว 15 ตัว (ตรวจสดไร้ Error)

| หมวดหมู่ | เครื่องมือ | ความสามารถ |
|---|---|---|
| **ตรวจ Snapshot DEX** | `get_session_info`, `list_services`, `search_instances`, `inspect_instance`, `get_class_stats`, `find_nearby_instances`, `trigger_rescan` | ค้นหา Instance, ClassName, พิกัดใกล้เคียง และสรุปสถิติใน Snapshot ได้ทันทีแบบไม่ต้องรอเครือข่าย |
| **ตรวจสดจากเกมจริง** | `inspect_live_path`, `inspect_live_player`, `list_live_remotes`, `inspect_live_env`, `run_luau_probe` | อ่าน `Workspace`/`ReplicatedStorage`, สถานะผู้เล่น (`leaderstats`, `Backpack`, `Attributes`, `PlayerGui`), รายชื่อ `RemoteEvent`/`RemoteFunction` ทั้งหมด, เช็คกล้อง/เมาส์/ทีม/`Highlight`/`UIStroke`/`Drawing` แบบครอบ `pcall` 100% พร้อม helper ปลอดภัย (`safeGet`, `safeSet`, `safeNew`, `safeDrawing`, `safeDestroy`) |
| **แผนงาน & สกิล** | `update_plan`, `list_skills`, `use_skill` | แสดงการ์ดเช็กลิสต์แผนงานแบบเรียลไทม์ และโหลดสกิล Markdown เฉพาะตอนตรงงาน |

### คำสั่งลัด `/`, บีบอัดบริบท `/compact` และระบบเชื่อมสกิล

<div align="center">
  <img src="assets/feature-workflow.jpg" alt="เมนูคำสั่งลัด /, การเชื่อมสกิล Markdown คู่กัน และการบีบอัดบริบท /compact ใน Ryzex DEX AI" width="860">
</div>

พิมพ์ **`/`** ในช่องแชท (หรือกดปุ่ม **`/ คำสั่ง`**) เพื่อเลือกคำสั่งและสกิลได้ทันทีด้วยคีย์บอร์ด (`↑↓`, `Enter`/`Tab`, `Esc`):

- **`/compact [สิ่งที่อยากเน้นเก็บ]`** — บีบอัดประวัติแชทเก่าเป็นสรุป checkpoint แบบพับ/กางดูได้ ช่วยลด Token และลดอาการหลุดเวลาคุยยาวๆ (รองรับทั้ง Custom Provider และรีเซ็ต session ของ OpenCode พร้อมแนบสรุปให้ต่อได้ทันที)
- **`/rescan`** — สั่งสแกน Roblox DataModel ใหม่เข้า DEX ทันที
- **`/grill-me`** — โหมดสัมภาษณ์เจาะลึกไอเดียแบบทีละรอบพร้อมตัวเลือกและคำแนะนำ ก่อนเริ่มลงมือเขียนโค้ด
- **`/ponytail` และ `/karpathy-guidelines`** — สกิลคุมวินัยโค้ดประหยัด Token (เปิด Always-On เป็นค่าเริ่มต้น) เขียนตรงจุด ไม่เยิ่นเย้อ
- **ระบบเชื่อมสกิล (Linked Skills)** — แยกไฟล์ `.md` ยาวๆ ออกเป็นสกิลหลัก + สเปกอ้างอิง (เช่น `roblox-gui-ux` → `instance-source-ui-spec.md`) แล้วกดเชื่อมกันใน **ตั้งค่า → Skills** เวลาพิมพ์ `/ชื่อสกิล` ปักหมุด หรือ AI เรียก `use_skill` ระบบจะโหลดไฟล์ที่เชื่อมไว้คู่กันให้อัตโนมัติ (กันลูปวนซ้ำ + ขยาย cap `use_skill` เป็น 36,000 ตัวอักษร)

### สตรีมเสถียร ต่อคิวได้ และรันต่อจากจุดที่ค้างในการ์ดเดิม

- **รันงานต่อจากที่ค้าง (In-Place Resume):** หากเน็ตหลุด โปรแกรมปิด หรือ upstream ตัดกลางคัน กดปุ่ม **รันงานต่อจากที่ค้าง** ระบบจะทำงานต่อในการ์ดเดิมทันที เก็บประวัติ tool calls และแผนงานเดิมครบไม่สร้างการ์ดซ้ำ
- **กัน Stream หลุดอัตโนมัติ:** รีทรายอัตโนมัติสูงสุด 4 รอบพร้อมสลับจาก SSE เป็น non-stream เมื่อเจอ error ฝั่ง proxy/upstream
- **คิวข้อความ & แนบรูปได้:** พิมพ์สั่งต่อคิวได้ระหว่าง AI ทำงาน (แก้ข้อความในคิวได้ทันที), แปะภาพหน้าจอด้วย `Ctrl+V` (ย่อขนาดอัตโนมัติ, รองรับสูงสุด 40 MB) หรือแนบไฟล์ `.lua`/`.luau` ได้พร้อมกันสูงสุด 5 ไฟล์

## สถาปัตยกรรมระบบ

```mermaid
flowchart LR
  subgraph Desktop["Ryzex DEX AI (ไฟล์ .exe ภาษา Rust ไฟล์เดียว)"]
    UI["หน้าต่าง WebView2\nReact 19 + Tailwind v4"]
    API["Embedded Axum Server\n127.0.0.1:18840 · SSE"]
    Agent["AI Agent Loop\n15 Tools · Skills · /compact"]
    DB[("SQLite WAL\n%LOCALAPPDATA%\\ryzex-dex-ai")]
  end

  LLM["ผู้ให้บริการ AI / OpenCode\nOpenAI · Claude · Ollama · CLI"]
  RBX["Roblox Client / Studio\nConnector แยกโทเคนต่อแชท (rbt_)"]

  UI <-->|"Loopback + Bearer + SSE"| API
  API <--> DB
  API <--> Agent
  Agent <-->|"Stream / Tools"| LLM
  RBX <-->|"HTTP JSON Poll (2s) & Heartbeat (15s)"| API
```

## ความปลอดภัยและความเป็นส่วนตัว

- **รันเฉพาะ Loopback (`127.0.0.1`):** ป้องกันทุก API ด้วย Session Bearer Token แบบสุ่ม 256-bit และตรวจ `Host`/`Origin`
- **โทเคนแยกต่อแชท:** ทุกแชทมี `rbt_...` แยกเฉพาะตัว กด **ยกเลิกการเชื่อมต่อ** จะหมุนโทเคนใหม่ทันที สคริปต์เก่าจะถูกปฏิเสธด้วย `401`
- **ย้ายข้อมูลเก่าอัตโนมัติ:** เก็บข้อมูลไว้ที่ `%LOCALAPPDATA%\ryzex-dex-ai\ryzex_dex_ai.db` หากเคยใช้เวอร์ชันเก่า (`roblox-dex-ai`) โปรแกรมจะก๊อปฐานข้อมูลเดิมมาให้อัตโนมัติตอนเปิดครั้งแรก ข้อมูลแชท/คีย์/สกิลไม่หาย

## วิธีบิลด์และรันเอง

ต้องมี **Node.js 20+** และ **Rust 1.80+** บน Windows 10/11:

```powershell
# 1. บิลด์หน้าเว็บ React (ฝังลงไฟล์ .exe)
cd web
npm install
npm run check
npm run build

# 2. บิลด์ไฟล์ .exe แบบ Release
cd ..
cargo build --release
.\target\release\ryzex-dex-ai.exe
```

โหมด Headless Server (ไม่เปิดหน้าต่าง GUI):

```powershell
.\target\release\ryzex-dex-ai.exe --headless-port 18840
```

### รัน Automated Tests

```powershell
cargo test
```

ครอบคลุม 10 ชุดเทสต์อัตโนมัติ: Roblox bridge ครบวงจร, อัปโหลดรูป 2.6 MB, tool calling + UTF-8 streaming, SSE fallback, auto-retry upstream error, กรอง `<think>` / scratchpad, `/compact`, `/skill`, ระบบเชื่อมสกิลกันลูป และ auto-migrate ฐานข้อมูลเก่า

## สัญญาอนุญาต

[MIT](LICENSE) © 2026 [ZixRead](https://github.com/ZixRead)
