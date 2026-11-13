# Visio2Draw

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Language: Rust](https://img.shields.io/badge/Rust-Native-orange.svg)](rust/)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows-0078D6.svg)](#)

**Visio2Draw** 是一款使用 **Rust** 原生打造的高效能 Windows 可攜式工具，專為將 Microsoft Visio 圖件庫與繪圖檔（`.vss`, `.vssx`, `.vsd`, `.vsdx`, `.zip` 與資料夾）批次轉換為 **draw.io / diagrams.net 元件庫（`.xml`）**、獨立 **SVG（`.svg`）** 及 **PNG（`.png`）** 而設計。

---

## 介面預覽 (Screenshots)

### 深色主題 (Dark Theme) — 雙欄工作台與大型拖放區
![Dark Theme Workbench](assets/screenshots/workbench_dark.png)

### 淺色主題 (Light Theme) — 檔案佇列與類型標籤
![Light Theme Workbench](assets/screenshots/workbench_light.png)

### 視覺化進度條與可收合紀錄抽屜 (Collapsible Log Drawer)
![Progress Bar & Expanded Logs](assets/screenshots/workbench_logs_expanded.png)

### 轉換結果於 draw.io Desktop 實機驗證
![draw.io Desktop Verification](assets/screenshots/drawio_verified.png)

---

## 主要特色 (Features)

- **原生 Rust 單檔可攜式執行檔**：編譯後僅約 **7 MB**（[Visio2Draw.exe](Visio2Draw.exe)），無需安裝 Python 或任何外部執行環境，隨開即用。
- **完整格式支援**：
  - 傳統 OLE2 二進位格式：`.vss`（圖件庫）、`.vsd`（繪圖檔）
  - 現代 OpenXML 格式：`.vssx`、`.vsdx`
  - 壓縮檔與目錄：自動遞迴解壓 `.zip`（含巢狀 ZIP），並自動去除同一目錄下重複的 `.zip` 與已解壓 `.vss` 項目。
- **人性化雙欄工作台 GUI (`eframe` / `egui`)**：
  - **三段式主題切換**：支援 `淺色 Light`、`深色 Dark` 與 `系統 System`（自動偵測 Windows 深淺色設定）。
  - **拖放批次匯入 (Drag & Drop)**：可直接將多個 Visio 檔案、`.zip` 壓縮檔或資料夾拖入視窗任意位置。
  - **自訂輸出檔名 (`另存新檔...`)**：可依原檔名批次輸出，或透過自訂檔名與「另存新檔...」對話框指定輸出路徑與名稱。
  - **可收合詳細紀錄抽屜 + 視覺化進度條**：平時保持畫面清爽，點擊右下角即可展開即時轉換紀錄並自動捲動至最新一筆。
  - **扁平化點陣風圖示**：內建程式圖示與點陣風操作按鈕圖示。
- **高還原度向量與圖元引擎**：
  - 多核心平行渲染（`rayon`），大幅縮短大型圖庫轉換時間。
  - 完整支援 Visio Geometry、NURBS 曲線、文字標籤、Win32 GDI+ EMF/WMF Metafile 解碼與最佳化無損 PNG 壓縮。
  - 嚴格保留圖形 Z-Order 與幾何裁切層次，確保機櫃、伺服器面板與嵌入式圖示在 **draw.io Desktop / Web** 中不破圖、不遮擋，並正確使用相容 draw.io `<mxlibrary>` 的 `data:image/svg+xml,` 編碼格式。

---

## 快速開始 (Quick Start)

### 方式一：圖形介面 (GUI)
1. 直接雙擊執行專案根目錄的 [Visio2Draw.exe](Visio2Draw.exe)。
2. 將 `.vss` / `.vssx` / `.vsd` / `.vsdx` / `.zip` 檔案或資料夾 **拖放至左側工作區**（或點擊「新增檔案...」／「新增資料夾...」）。
3. 在右側設定欄選擇：
   - **輸出目錄** 與選填的 **自訂輸出檔名**（或使用「另存新檔...」）
   - **輸出格式**（可複選 `.xml`、`.svg`、`.png`）
   - **渲染解析度 (DPI)**（預設 `150`）與是否 **包含原廠橫幅與版權聲明頁**
4. 點擊綠色 **「開始轉換 (Start Conversion)」** 按鈕。

#### 如何匯入生成的圖庫至 draw.io
1. 開啟 **draw.io Desktop** 或網頁版 [app.diagrams.net](https://app.diagrams.net)。
2. 點選選單列 **「檔案 (File)」 → 「開啟圖庫來自 (Open Library from)」 → 「裝置 (Device)...」**。
3. 選擇轉換產出的 `.xml` 檔案，即可在左側元件面板瀏覽與拖曳使用所有圖件。

---

### 方式二：命令列介面 (CLI)

在終端機（PowerShell / CMD）傳入參數即可透過 CLI 模式執行批次轉換：

```powershell
# 將單一或多個 Visio 檔案 / 目錄轉換為 draw.io 元件庫 (.xml)
.\Visio2Draw.exe .\path\to\stencils -o output --format drawio

# 同時輸出 draw.io (.xml)、獨立 SVG (.svg) 與 PNG (.png)，並指定 DPI 與自訂檔名
.\Visio2Draw.exe .\Dell-PowerEdge-RackServers.vss -o output --format all --dpi 150 -n CustomRackLib

# 包含原廠橫幅與版權聲明頁
.\Visio2Draw.exe .\Cisco-Switches.zip -o output --format drawio --all-masters

# 帶入預設路徑並直接啟動 GUI 視窗
.\Visio2Draw.exe --gui .\path\to\Dell-PowerEdge-RackServers.vss
```

#### CLI 參數一覽

| 參數 | 說明 | 預設值 |
| :--- | :--- | :--- |
| `<INPUTS>...` | 輸入檔案（`.vss`, `.vssx`, `.vsd`, `.vsdx`, `.zip`）或資料夾 | *(未提供參數時啟動 GUI)* |
| `-o, --output <OUTPUT>` | 輸出目錄路徑 | `output` |
| `--format <FORMAT>` | 輸出格式：`drawio`、`svg`、`png`、`all` | `drawio` |
| `--dpi <DPI>` | SVG/PNG 點陣化與 Metafile 渲染解析度 | `150` |
| `--px-per-inch <FLOAT>` | draw.io 圖元尺寸換算比例（Pixels per inch） | `96.0` |
| `-n, --name <NAME>` | 自訂輸出主檔名（選填，單檔匯出時特別實用） | *(依原檔名)* |
| `--all-masters` | 是否保留原廠橫幅 / 版權聲明頁面 | `false` |
| `--gui` | 帶入輸入項目並啟動圖形介面 | `false` |

---

## 從原始碼建置 (Build from Source)

### 環境需求
- **Windows 10 / 11**（因 EMF/WMF Metafile 解碼與系統主題偵測使用了 Win32 / GDI+ API）
- **Rust 工具鏈**（`rustup` + `cargo`，Edition 2021）

### 編譯步驟

```powershell
cd rust
cargo build --release
```

編譯完成後，執行檔會產生於 `rust\target\release\Visio2Draw.exe`（可複製回專案根目錄使用）。

---

## 專案結構 (Project Structure)

```text
Vissio2Draw/
├── Visio2Draw.exe          # Rust 原生編譯之可攜式單檔執行程式 (GUI + CLI)
├── README.md               # 專案說明文件
├── LICENSE                 # MIT 授權條款
├── assets/
│   ├── app_icon.ico        # 應用程式圖示
│   └── screenshots/        # GUI 與 draw.io 實機驗證截圖
├── rust/                   # Rust 主程式專案目錄
│   ├── Cargo.toml
│   ├── build.rs            # Windows 資源檔 (.ico) 嵌入設定
│   └── src/
│       ├── main.rs         # 程式進入點 (自動分辨 GUI / CLI 模式)
│       ├── gui.rs          # eframe/egui 雙欄工作台 GUI、拖放與深淺色主題
│       ├── cli.rs          # clap 命令列解析與批次轉換排程
│       ├── loader.rs       # .vss/.vsd/.vssx/.vsdx/.zip 遞迴載入與去重
│       ├── vsdbin.rs       # OLE2 (CFB) 與 LZSS 二進位解壓解碼器
│       ├── vsdmodel.rs     # 傳統 Visio 二進位物件與 Geometry 解析
│       ├── vsdxmodel.rs    # OpenXML (.vssx/.vsdx) 解析器
│       ├── model.rs        # 統一文件、Shape、Z-Order 與樣式資料模型
│       ├── render.rs       # SVG 生成與 resvg/tiny-skia PNG 點陣化引擎
│       ├── gdiplus.rs      # Win32 GDI+ EMF/WMF Metafile 轉換與最佳化 PNG 編碼
│       ├── drawio.rs       # draw.io <mxlibrary> XML 打包與過濾邏輯
│       └── icons.rs        # 內建點陣風 UI 圖示生成與貼圖管理
├── src/v2d/                # 早期 Python 參考實作（僅保留核心模組供對照）
└── tools/
    └── dump_master.py      # 除錯用 Master 結構檢視工具
```

---

## 授權條款 (License)

本專案採用 [MIT License](LICENSE) 授權。
