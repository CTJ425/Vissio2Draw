# Visio2Draw

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/Platform-Windows-0078D6.svg)](#)

**Visio2Draw** 是一款高效能的 Windows 可攜式工具，專為將 Microsoft Visio 圖件庫與架構圖檔（`.vss`, `.vssx`, `.vsd`, `.vsdx`, `.zip` 與資料夾）批次轉換為 **可編輯 draw.io 架構圖（`.drawio`）**、**draw.io / diagrams.net 元件庫（`.xml`）**、獨立 **SVG（`.svg`）** 及 **PNG（`.png`）** 而設計。

---

## 介面預覽 (Screenshots)

### 深色主題 (Dark Theme) — 雙欄介面與大型拖放區
![Dark Theme](assets/screenshots/workbench_dark.png)

### 淺色主題 (Light Theme) — 檔案佇列與類型標籤
![Light Theme](assets/screenshots/workbench_light.png)

### 視覺化進度條與可收合紀錄抽屜 (Collapsible Log Drawer)
![Progress Bar & Expanded Logs](assets/screenshots/workbench_logs_expanded.png)

### 轉換結果於 draw.io Desktop 實機驗證
![draw.io Desktop Verification](assets/screenshots/drawio_verified.png)

---

## 主要特色 (Features)

- **單檔可攜式執行檔**：僅約 **7 MB**（[Visio2Draw.exe](Visio2Draw.exe)），免安裝、無需額外執行環境，隨開即用。
- **完整格式支援**：
  - 傳統 OLE2 二進位格式：`.vss`（圖件庫）、`.vsd`（繪圖檔）
  - 現代 OpenXML 格式：`.vssx`、`.vsdx`
  - 壓縮檔與目錄：自動遞迴解壓 `.zip`（含巢狀 ZIP），並自動去除同一目錄下重複的 `.zip` 與已解壓 `.vss` 項目。
- **人性化雙欄 GUI 介面**：
  - **三段式主題切換**：支援 `淺色 Light`、`深色 Dark` 與 `系統 System`（自動偵測 Windows 深淺色設定）。
  - **拖放批次匯入 (Drag & Drop)**：可直接將多個 Visio 檔案、`.zip` 壓縮檔或資料夾拖入視窗任意位置。
  - **自訂輸出檔名 (`另存新檔...`)**：可依原檔名批次輸出，或透過自訂檔名與「另存新檔...」對話框指定輸出路徑與名稱。
  - **可收合詳細紀錄抽屜 + 視覺化進度條**：平時保持畫面清爽，點擊右下角即可展開即時轉換紀錄並自動捲動至最新一筆。
  - **全介面點陣風格圖示**：從頂部主題切換、側欄設定、核取方塊到操作按鈕皆採用統一的像素點陣風圖示設計。
- **雙模式輸出（架構圖 + 元件庫）**：
  - **可編輯 `.drawio` 架構圖模式**：將 `.vsdx` 頁面轉換為可直接在 draw.io 開啟編輯的 `<mxfile>`（支援多分頁、原生可編輯方框/文字/連線與端點錨點 `exitX`/`exitY`/`entryX`/`entryY`，設備圖示則以獨立可拖曳 `shape=image` 保留 Visio 外觀，並修正 VisioCafe 退化高度比例問題）。
  - **元件庫模式（`.xml`）**：將 `.vss` / `.vssx` / `.vsd` / `.vsdx` 內的 Master 圖件打包為 draw.io `<mxlibrary>`。
- **高還原度向量與圖元引擎**：
  - 原生 Rust 高效渲染與 **Master 快取機制**（同一架構圖頁面重複出現的設備圖示僅渲染一次，大幅縮短轉換時間）。
  - 完整支援 Visio Geometry、NURBS 曲線、文字標籤、Win32 GDI+ EMF/WMF Metafile 解碼與最佳化無損 PNG 壓縮。
  - 嚴格保留圖形 Z-Order 與幾何裁切層次，確保機櫃、伺服器面板與嵌入式圖示在 **draw.io Desktop / Web** 中不破圖、不遮擋；元件庫使用 `data:image/svg+xml;base64,`，架構圖 cell `style` 則採用免分號的 `data:image/svg+xml,<base64>` 編碼格式以避免 mxGraph 屬性切分異常。

---

## 快速開始 (Quick Start)

### 方式一：圖形介面 (GUI)
1. 直接雙擊執行專案根目錄的 [Visio2Draw.exe](Visio2Draw.exe)。
2. 將 `.vss` / `.vssx` / `.vsd` / `.vsdx` / `.zip` 檔案或資料夾 **拖放至左側工作區**（或點擊「新增檔案...」／「新增資料夾...」）。
3. 在右側設定欄選擇：
   - **輸出目錄** 與選填的 **自訂輸出檔名**（或使用「另存新檔...」）
   - **輸出格式**（可複選 `.drawio` 架構圖（預設勾選）、`.xml` 元件庫（預設勾選）、`.svg`、`.png`）
   - **渲染解析度 (DPI)**（預設 `150`）與是否 **包含原廠橫幅與版權聲明頁**
4. 點擊綠色 **「開始轉換 (Start Conversion)」** 按鈕。

#### 如何在 draw.io 使用產出檔案
- **開啟可編輯架構圖（`.drawio`）**：
  1. 直接雙擊 `.drawio` 檔案，或於 **draw.io Desktop** / [app.diagrams.net](https://app.diagrams.net) 點選 **「檔案 (File)」 → 「開啟舊檔來自 (Open from)」 → 「裝置 (Device)...」**。
  2. 開啟後即可直接拖動設備圖示、修改文字與重拉連線（若該檔案為純圖件庫 `.vss`/`.vssx` 而無繪圖頁，工具會自動略過 `.drawio` 並於紀錄顯示提示）。
- **匯入元件庫（`.xml`）**：
  1. 開啟 **draw.io Desktop** 或網頁版 [app.diagrams.net](https://app.diagrams.net)。
  2. 點選選單列 **「檔案 (File)」 → 「開啟圖庫來自 (Open Library from)」 → 「裝置 (Device)...」**。
  3. 選擇轉換產出的 `.xml` 檔案，即可在左側元件面板瀏覽與拖曳使用所有圖件。

---

### 方式二：命令列介面 (CLI)

在終端機（PowerShell / CMD）傳入參數即可透過 CLI 模式執行批次轉換：

```powershell
# 將單一或多個 Visio 檔案 / 目錄轉換為 draw.io 元件庫 (.xml)
.\Visio2Draw.exe .\path\to\stencils -o output --format drawio

# 將 .vsdx 架構圖轉換為可編輯的 draw.io 繪圖檔 (.drawio)
.\Visio2Draw.exe .\Architecture.vsdx -o output --format diagram

# 同時輸出 draw.io 元件庫 (.xml)、架構圖 (.drawio)、獨立 SVG (.svg) 與 PNG (.png)，並指定 DPI 與自訂檔名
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
| `--format <FORMAT>` | 輸出格式：`drawio`（`.xml` 元件庫）、`diagram`（`.drawio` 架構圖）、`svg`、`png`、`all` | `drawio` |
| `--dpi <DPI>` | SVG/PNG 點陣化與 Metafile 渲染解析度 | `150` |
| `--px-per-inch <FLOAT>` | draw.io 元件庫（`.xml`）圖元尺寸換算比例（Pixels per inch） | `16.0` |
| `--diagram-px-per-inch <FLOAT>` | draw.io 架構圖（`.drawio`）畫布與元件尺寸比例（Pixels per inch） | `96.0` |
| `-n, --name <NAME>` | 自訂輸出主檔名（選填，單檔匯出時特別實用） | *(依原檔名)* |
| `--all-masters` | 是否保留原廠橫幅 / 版權聲明頁面 | `false` |
| `--gui` | 帶入輸入項目並啟動圖形介面 | `false` |

---

## 從原始碼建置 (Build from Source)

### 環境需求
- **Windows 10 / 11**（因 EMF/WMF Metafile 解碼與系統主題偵測使用了 Win32 / GDI+ API）
- **Rust 工具鏈**（`rustup` + `cargo`，Edition 2021）

### 編譯與測試步驟

```powershell
cd rust
cargo test
cargo build --release
```

編譯完成後，執行檔會產生於 `rust\target\release\Visio2Draw.exe`（可複製回專案根目錄使用）。

---

## 專案結構 (Project Structure)

```text
Vissio2Draw/
├── Visio2Draw.exe          # 可攜式單檔執行程式 (GUI + CLI)
├── README.md               # 專案說明文件
├── LICENSE                 # MIT 授權條款
├── assets/
│   ├── app_icon.ico        # 應用程式圖示
│   └── screenshots/        # GUI 與 draw.io 實機驗證截圖
├── rust/                   # 主程式專案目錄
│   ├── Cargo.toml
│   ├── build.rs            # Windows 資源檔 (.ico) 嵌入設定
│   └── src/
│       ├── main.rs         # 程式進入點 (自動分辨 GUI / CLI 模式)
│       ├── gui.rs          # 雙欄 GUI 介面、拖放與深淺色主題
│       ├── cli.rs          # clap 命令列解析與批次轉換排程
│       ├── loader.rs       # .vss/.vsd/.vssx/.vsdx/.zip 遞迴載入與去重
│       ├── vsdbin.rs       # OLE2 (CFB) 與 LZSS 二進位解壓解碼器
│       ├── vsdmodel.rs     # 傳統 Visio 二進位物件與 Geometry 解析
│       ├── vsdxmodel.rs    # OpenXML (.vssx/.vsdx) 解析器
│       ├── model.rs        # 統一文件、Shape、Z-Order 與樣式資料模型
│       ├── render.rs       # SVG 生成與 resvg/tiny-skia PNG 點陣化引擎
│       ├── gdiplus.rs      # Win32 GDI+ EMF/WMF Metafile 轉換與最佳化 PNG 編碼
│       ├── drawio.rs       # draw.io <mxlibrary> XML 打包與過濾邏輯
│       ├── diagram.rs      # draw.io <mxfile> 可編輯架構圖匯出、連線錨點與座標轉換
│       └── icons.rs        # 內建點陣風 UI 圖示生成與貼圖管理
├── src/v2d/                # 早期 Python 參考實作（僅保留核心模組供對照）
└── tools/
    └── dump_master.py      # 除錯用 Master 結構檢視工具
```

---

## 風險、限制與注意事項 (Risks, Limitations & Caveats)

### 1. 格式與轉換限制
- **架構圖模式（`.drawio`）目前僅支援 `.vsdx` 頁面**：舊版二進位 `.vsd` 目前僅支援 Master 元件庫（`.xml` / `.svg` / `.png`）抽取；若有舊版 `.vsd` 架構圖需轉為 `.drawio`，請先以 Microsoft Visio 另存為 `.vsdx`。
- **複雜設備圖示為整合式圖元**：機櫃、伺服器面板與多層向量／EMF 圖示會輸出為獨立可拖曳、可編輯標籤文字的 `shape=image` 節點，無法在 draw.io 內單獨拆解設備面板內部的插槽或螺絲；一般方框、背景區塊、文字框與連線則會轉為 draw.io 原生可編輯元件。
- **進階 Visio 樣式差異**：動態 ShapeSheet 公式、未快取的 Theme 漸層或特殊字型（如僅本機安裝的字型）在 draw.io 開啟後可能與 Visio 原貌有些微落差，建議於 draw.io 內進行最後微調。
- **連線自動重連**：已綁定 Visio `<Connects>` 的線段會帶入 `source`/`target` 與 `exitX`/`exitY`/`entryX`/`entryY` 錨點；少數在 Visio 中未實際黏附接點（純座標對齊）的線段會以獨立幾何線段輸出。

### 2. 檔案體積與效能注意事項
- **`.drawio` 檔體積較大屬正常現象**：因內嵌高還原度設備 SVG/PNG，含數十個原廠設備的架構圖轉出後可能達 **數 MB 至十數 MB**（如內含大量 `.emf` 點陣化貼圖），於瀏覽器版 draw.io 開啟超大型檔案時可能需數秒載入；若要縮小體積，可將 `--dpi` 由 `150` 調降為 `96`～`120`。
- **批次輸出 PNG 之資源消耗**：面對大型原廠 `.zip` 壓縮檔並勾選 `.png` 時，點陣化與壓縮會消耗較多 CPU 與記憶體，建議先以 `.drawio` / `.xml` 轉換為主，必要時再輸出獨立 `.png`。

### 3. 平台相依與安全性說明
- **僅限 Windows 10 / 11 執行**：由於 EMF/WMF Metafile 解碼直接呼叫 Win32 GDI+ API（[gdiplus.rs](rust/src/gdiplus.rs)），目前版本無法直接在 Linux 容器或 macOS 上解碼 `.emf` 圖示（若需遷移至 Linux 容器，需改以 `LibreOffice` 或其他渲染後端取代 GDI+）。
- **Windows SmartScreen 提醒**：Release 隨附的 [Visio2Draw.exe](Visio2Draw.exe) 未包含商業 EV 程式碼簽章，初次從網路下載執行時可能觸發 Windows Defender SmartScreen「已保護您的電腦」提示；對安全性有嚴格要求者，建議依上方「從原始碼建置」自行透過 `cargo build --release` 編譯驗證。
- **機密檔案防護**：本工具 **100% 離線於本機執行**，不會上傳任何 Visio 或轉換檔案至外部伺服器；但請注意**切勿將含公司內部網路拓樸或敏感 IP 的 `.vsdx` / `.drawio` 檔案誤提交至公開 Git 儲存庫**。

---

## 授權條款 (License)

本專案採用 [MIT License](LICENSE) 授權。
