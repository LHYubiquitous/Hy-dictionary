# Hy-dictionary

English: [README.md](README.md) | **简体中文**

## 简介与开发背景

**Hy-dictionary** 是一款基于 **Tauri 2 + Rust（`hy-core` / `mdictlib`）** 构建的跨平台词典、双语阅读与翻译工具，现已覆盖 **桌面端（macOS / Windows / Linux）**、**浏览器插件（Chrome / Edge / Brave / Safari MV3）**、**移动端（iOS / Android）** 与 **微信小程序（`miniprogram/`）**。

项目源于英语及多语种精读中的实际需求：将**本地多格式离线词库检索、多语种词形与短语识别、逐句双语对照翻译、文档/PDF/拍照翻译，以及按需触发的流式 AI 补充**整合在同一工作区中，兼顾查阅效率与系统学习体验。

### 核心特性

- **开箱即用的开源词库中心与多格式引擎（`hy-core`）**
  - **内置 45,000 词条 MIT 英汉核心词典**：首次启动自动注册，无需导入即可离线查词。
  - **一键获取开源词库（`⚙` → Dictionaries → Get Open Dictionaries）**：内置 **计算机、数理统计、AI/机器学习、医学生物、金融经济、法律、俄汉核心、德汉核心** 领域包，并支持一键下载社区开源大词库（**ECDICT 77 万英汉、CC-CEDICT 12.5 万汉英、HanDeDict 16.1 万汉德**），提供 SHA-256 校验与流式取消。
  - **多格式本地词库导入**：支持用户本地 `.mdx` / `.mdd` / `.css`、`.hydict.tsv.gz`、StarDict（`.ifo`/`.idx`/`.dict.dz`）、ABBYY Lingvo `.dsl`/`.dsl.dz` 与 ECDICT `.csv`；首次打开生成持久化索引，支持拖拽排序优先级、自定义别名，以及按词典独立配置检索、显示和返回条数上限（`Top N`）。
- **多语种统一检索（EN / ZH / RU / DE）**
  - 支持英语、中文、俄语、德语词形还原与缩写/句子边界识别（如 `went` → `go`、`back out of`、德语 `ß ↔ ss` 与可分动词过去分词、俄语变格变位），优先匹配完整短语词条；未直接收录的多词短语会自动顶部给出译文、下方展示命中的子短语词条。
  - 多行段落与列表默认输出保留原始换行与项目符号的**逐句对照（`Bilingual`）**，支持切换合并译文（`Merged`）。
- **句内划词预览与多标签并行查阅**
  - 在整句面板、词典释义、文档/PDF 或拍照识别结果中，单击单词或拖拽选中短语（自动补齐完整单词边界），弹出悬浮预览卡同步展示译文与词典义项；点击 **`Open in Tab ↗`** 在新标签页展开完整词条。
- **结构化视图与完整原文并存**
  - 提供按词性/性数分组、完整呈现全部义项的 **Structured（双语结构化视图）**，并支持随时切换至沙盒隔离的 **Rendered（原版排版视图）** 与 **Raw（原始源码视图）**。
- **拍照翻译与文档 / PDF 双语阅读**
  - **Photo Translate**：支持截图粘贴（`⌘/Ctrl+V`）、拖拽图片、选图与移动端拍照，上传即自动识别翻译；macOS/iOS 内置 **Apple Vision** 离线 OCR（支持 `en`/`zh`/`ru`/`de` 与图文叠加边界框），Windows 内置 **WinRT** 离线 OCR，也可切换多模态 **Vision AI**。
  - **Document Translate**：支持导入或直接拖拽 `.pdf`、`.md`、`.txt`、`.html` 文件进行逐段/逐句双语阅读与导出（`.md` / `.html`），文本型 PDF 支持原文与双语译文同步分栏滚动与句内点选查词。
- **离线优先与按需触发的流式 AI 补充**
  - 本地词典查询完全离线运行；桌面端翻译优先调用本地引擎（支持一键安装 Argos 离线包：**EN ↔ ZH**、可选 **RU ↔ EN**、**DE ↔ EN**，带实时下载进度条；或连接本地 Ollama / LM Studio），在线翻译默认关闭。
  - 需要补充术语解释、语境义项、同义辨析、词源构词或句法拆解时，可勾选任务标签并手动点击 **`Ask AI`** 获取实时流式输出（来源标注为 AI 补充），切换标签页后请求仍在后台继续执行。
- **桌面效率特性与多端生态**
  - **外部复制弹窗、菜单栏/托盘常驻与全局快捷键**：支持双击复制（`2× ⌘C / Ctrl+C`）或单次复制自动在鼠标附近弹出快查浮窗，配合全局快捷键（默认 `⌥⇧C` 开关弹窗、`⌥⇧D` 呼出主窗口）、顶栏剪贴板监听（`📋`）、本地历史（`🕒`）与原生安全密钥存储。
  - **浏览器插件（Chrome / Edge / Brave / Safari MV3）**：支持通过本地回环桥接复用桌面端 `.mdx` 词库与离线模型，同时提供独立模式、`Aa` 悬浮球沉浸式网页双语翻译（兼容 EdStem、表格、Shadow DOM 与同源 iframe）及侧栏拍照翻译。
  - **移动端与微信小程序**：提供 Android APK、iOS 未签名 IPA，以及基于微信云开发的免域名小程序源码（详见 [miniprogram/README.md](miniprogram/README.md)）。

---

## 一、快速下载与安装（`v0.3.1`）

此补丁修复官方 MDBG 导出内容变动导致的 CC-CEDICT 反复安装失败；其余 12 个可下载词典包继续使用固定 SHA-256 校验。

前往 **[GitHub Releases（v0.3.1）](https://github.com/LHYubiquitous/Hy-dictionary/releases/tag/v0.3.1)** 下载对应平台安装包（含 `SHA256SUMS.txt` 校验文件）：

### Windows（x64）
1. 下载 **`Hy-dictionary_0.3.1_x64-setup.exe`**（推荐，用户级安装，无需管理员权限）或 `Hy-dictionary_0.3.1_x64_en-US.msi`。
2. 双击运行安装。如 Windows SmartScreen 弹出未签名提示，点击 **「更多信息」→「仍要运行」**。
3. 需系统已具备 WebView2 Runtime（Windows 10/11 默认自带，缺失时安装器会自动引导安装）。

### macOS（Apple Silicon · M1–M4）

- **方式 1（推荐，一行命令自动安装，自动校验 SHA-256 且不触发浏览器「已损坏」拦截）**：
  打开「终端」（`⌘ + 空格` 搜 `终端`）粘贴回车：
  ```bash
  curl -fsSL https://raw.githubusercontent.com/LHYubiquitous/Hy-dictionary/main/scripts/install-macos.sh | sh
  ```
- **方式 2（手动下载 `.dmg` 安装）**：
  1. 下载 **`Hy-dictionary_0.3.1_aarch64.dmg`**，双击挂载后将 `Hy-dictionary.app` 拖入 `Applications`（应用程序）。
  2. 当前版本为 ad-hoc 自签名（未经过 Apple 公证）。在 Apple Silicon + macOS Sequoia（15.x）上，通过浏览器下载的应用会因 `com.apple.quarantine` 隔离属性弹出「已损坏，无法打开」；在终端执行一次清除隔离属性命令后重新打开即可：
     ```bash
     xattr -cr /Applications/Hy-dictionary.app
     ```

### Linux（x64）
按发行版任选一种格式：
- **Ubuntu / Debian（`.deb`）**：
  ```bash
  sudo apt install ./Hy-dictionary_0.3.1_amd64.deb
  ```
- **Fedora / RHEL / openSUSE（`.rpm`）**：
  ```bash
  sudo dnf install ./Hy-dictionary-0.3.1-1.x86_64.rpm
  ```
- **通用便携版（`.AppImage`）**：
  ```bash
  chmod +x Hy-dictionary_0.3.1_amd64.AppImage
  ./Hy-dictionary_0.3.1_amd64.AppImage
  ```
- **推荐安装的可选运行依赖**（用于系统密钥库保存 API Key 及剪贴板监听）：
  ```bash
  # Debian / Ubuntu
  sudo apt install -y libsecret-tools wl-clipboard xclip
  ```

### 浏览器插件（Chrome / Edge / Brave / Safari）
- **Chromium 内核浏览器**：下载 **`hy-dictionary-chromium-v0.3.1.zip`** 并解压，打开 `chrome://extensions`（或 `edge://extensions`），开启右上角 **「开发者模式」**，点击 **「加载已解压的扩展程序」** 并选择解压目录。
- **Safari**：按 [extension/safari/README.md](extension/safari/README.md) 使用 `node extension/scripts/build_safari.mjs` 生成 Xcode 工程构建。

### 移动端（Android & iOS）
- **Android（`arm64-v8a`）**：从 Releases 下载 **`Hy-dictionary-0.3.1-android-arm64-debug.apk`**（或已签名 `-release.apk`）直接安装；支持系统文件选择器导入词库、拍照翻译、系统划词菜单 `Look up in Hy-dictionary` 与双语导出分享。
- **iOS（`arm64` 未签名）**：从 Releases 下载 **`Hy-dictionary-0.3.1-ios-arm64-unsigned.ipa`**，使用 **SideStore** 或 **Sideloadly** 自签侧载安装；内置 Apple Vision 离线 OCR、iOS Keychain 安全存储与「文件」App 导入导出。

### 微信小程序（免域名云开发版）
- 源码位于 `miniprogram/`，支持不配置备案域名通过微信云开发（CloudBase）部署，具体导入与云函数配置步骤见 [miniprogram/README.md](miniprogram/README.md)。

---

## 二、首次使用配置步骤

> **说明**：软件内置 45,000 词条 MIT 开源英汉词典与多套专业领域开源包，不包含任何受版权保护的商业词典数据；如需使用本地商业词库，请自行导入合法持有的文件。

### 1. 使用开源词库或导入本地词典
1. 软件首次启动会自动注册内置的 **Hy-Core Open English-Chinese（45k · MIT）**，打开即可离线查词。
2. 点击右上角 **`⚙`** 打开设置 → **Dictionaries**：
   - 在 **Get Open Dictionaries** 区域，可按领域筛选并一键安装内置开源词包（计算机、数理统计、AI/ML、医学、金融、法律、俄汉核心、德汉核心）或下载社区大词库（**ECDICT 770k**、**CC-CEDICT 125k**、**HanDeDict 161k**）。
   - 点击右上角 **`+ Import…`** 导入本地 `.mdx` / `.hydict.tsv.gz` / StarDict（`.ifo`）/ `.dsl` / `.csv` 词典：
     - `.mdx` 同目录同名 `.mdd` 资源包（含大小写差异如 `.MDD`）及松散 `.css` / 字体 / 图片会自动配对加载。
3. 在词典列表中你可以**拖拽整行**调整优先级（顶部为 `#1`）、编辑别名，并独立控制每本词典的 **Search**、**Display** 与 **Top N**。

### 2. 配置整句与多语种翻译（可选）
进入 **`⚙` → Translation**，桌面端翻译遵循 **「离线引擎优先，在线引擎默认关闭」**：

- **方式 A：Argos 本地离线翻译（推荐）**
  1. 确保电脑已安装 **Python 3.10–3.12**（注意不支持 3.9 或 3.13+）：
     - **Windows**：从 [python.org](https://www.python.org/downloads/) 安装 Python 3.12，或执行 `winget install Python.Python.3.12`
     - **macOS**：`brew install python@3.12`
     - **Ubuntu / Debian**：`sudo apt install -y python3.12 python3.12-venv`
  2. 在 **Offline Engine** 保持 `Argos Local (Offline NMT)`：
     - 点击 **EN ↔ ZH Pack** 的 **`Install`** 安装双向英汉模型（约 138 MB，界面显示实时下载进度条）。
     - 按需安装可选 **Russian Pack (RU ↔ EN)**（约 117 MB）或 **German Pack (DE ↔ EN)**（约 287 MB），安装 **EN ↔ ZH** 后可自动离线中转俄↔汉与德↔汉。
  3. 安装器会自动创建独立轻量虚拟环境（不含 PyTorch / Stanza），若官方 PyPI 超时会自动依次回退国内镜像，模型从 `argos-net.com` CDN 下载且 Windows 自动继承系统代理。

- **方式 B：本地大模型翻译（Ollama / LM Studio）**
  1. 将 **Offline Engine** 切换为 `Local LLM (Ollama / LM Studio)`。
  2. 填写本地地址（默认 `http://127.0.0.1:11434/v1`）与已拉取的模型名（如 `qwen2.5:7b`、`gemma3:4b`），点击 **`Save`**。

- **方式 C：在线兜底翻译（桌面默认关闭 / 移动端默认开启）**
  1. 在桌面端勾选 **Enable online translation**（仅在离线引擎不可用时触发）。
  2. 支持 `MyMemory (Free)`、`Google Translate (Free)`、`DeepL API (Free / Pro)`、`AI Profile (Reuse)` 与 `Custom HTTP Provider`。

### 3. 配置 AI 补充（可选 · 仅手动触发）
1. 进入 **`⚙` → AI Providers**，支持 **Gemini、OpenAI、DeepSeek、Zhipu、OpenRouter、Antigravity、Ollama、Custom** 多配置卡片与拖拽排序。
2. 展开对应卡片：
   - 远程接口：输入 API Key 后点击 **`Save Key`**（仅存入系统安全凭据库，不写明文 JSON）。
   - 本地接口（`127.0.0.1` / `localhost` / 局域网）：API Key 可留空。
   - 点击 **`Fetch`** 自动拉取可用模型列表，选中后点击 **`Save`**。
3. 使用时，在查询结果底部的 **AI Supplement** 栏勾选所需任务（术语补全 / 语境义项 / 同义替换 / 词源构词 / 句子拆解 / 俚语缩写），点击 **`Ask AI`** 实时流式输出，切换标签页时会在后台继续完成。

### 4. 拍照翻译、文档阅读与桌面划词 / 插件联动
- **拍照翻译（`📷`）**：进入 Photo Translate 后可直接 `⌘/Ctrl+V` 粘贴截图、拖入图片、选图或拍照；macOS/iOS 可直接使用离线 Apple Vision OCR，Windows 使用 WinRT OCR，也可切换 Vision AI。
- **文档与 PDF 双语阅读（`📄`）**：进入 Document Translate，直接拖入或导入 `.pdf` / `.md` / `.txt` / `.html`，点击 **`Translate All`** 逐段翻译，支持分栏对照与导出 `.md` / `.html`。
- **复制弹窗与系统托盘（`⚙` → Display → Copy Popup）**：开启后可在双击复制（`2× ⌘C / Ctrl+C`）时弹出鼠标旁快查浮窗，支持从菜单栏/托盘图标快速开关。
- **浏览器插件联动（`⚙` → Browser Extension）**：开启本地回环桥接后，复制 Pairing Token 粘贴到浏览器插件 Options 页并点击 `Test Connection`，即可在网页上直接调用桌面本地词库与离线翻译引擎。

---

## 三、常用功能与快捷键

### 视图与交互
- **三视图切换**（`⚙` → Display）：
  - **Structured**：按词性分组的中英释义卡片（默认折叠长释义，可一键展开全部义项）。
  - **Rendered**：在禁脚本 `<iframe sandbox="allow-same-origin">` 内还原词典原生 HTML/CSS 排版，支持内部词条跳转（`entry://`），拦截外部跳转与恶意脚本。
  - **Raw**：完整未经修改的词条源码。
- **查询模式**（搜索框左侧下拉）：`Auto`（自动判断词/句；未命中直接词条的多词短语会同时展示整句翻译与下方子短语词典命中）、`Word`（强制查词典）、`Sentence`（强制整句翻译）。
- **划词速查**：在例句、释义、文档/PDF 或整句面板中**单击单词**或**拖拽选中短语**，自动扩展为完整单词并弹出预览浮窗，可点 `Open in Tab ↗` 在新标签页深入查阅。
- **双语对照**：整句翻译支持 `Bilingual`（逐句对照，保留列表符号与换行）与 `Merged`（合并译文）切换及一键 `Copy`。
- **剪贴板监听（`📋`）与复制弹窗**：点击顶栏 `📋` 开关（上限 4,000 字符），可在后台弹窗快查或自动填入主窗口。
- **本地历史（`🕒`）**：支持关键词过滤、单条删除、清空，以及 `⚙` → Display 自定义保留条数（10–2000，默认 100）。

### 快捷键速查

| 快捷键 | 功能 |
| --- | --- |
| `Enter` | 立即执行搜索 / 翻译 |
| `Shift + Enter` | 搜索框内换行（输入多行段落） |
| `↑` / `↓`（搜索框首/末行） | 按时间顺序回溯历史查询，返回末尾时恢复当前输入 |
| `Esc` | 关闭浮窗/设置弹窗，或在搜索框内清空当前查询 |
| `Ctrl + K` / `Ctrl + L`（macOS 用 `Cmd`） | 快速聚焦并全选搜索框 |
| `Ctrl + T`（macOS 用 `Cmd + T`） | 新建标签页 |
| `Ctrl + W`（macOS 用 `Cmd + W`） | 关闭当前标签页（至少保留 1 个） |
| `Ctrl + ,`（macOS 用 `Cmd + ,`） | 打开 / 关闭设置面板 |
| `⌥⇧C` / `⌥⇧D`（可自定义全局快捷键） | 开关复制弹窗 / 呼出或隐藏主窗口 |

---

## 四、本地数据路径与安全边界

所有用户配置、索引侧车文件与搜索历史均仅存于本机应用数据目录：

| 平台 | 本地数据目录 | API Key 安全存储方式 |
| --- | --- | --- |
| **macOS** | `~/Library/Application Support/dev.hy.dictionary/` | macOS Keychain（`security`） |
| **Windows** | `%APPDATA%\dev.hy.dictionary\` | Windows Credential Manager（原生 `advapi32`） |
| **Linux** | `~/.local/share/dev.hy.dictionary/` | FreeDesktop Secret Service（`secret-tool`） |
| **iOS / Android** | 应用沙盒 `AppData` 目录 | iOS Keychain / Android Keystore |

- 词典目录仅记录本地路径引用，并在 `indexes/` 下生成索引缓存文件。
- 词典 HTML 渲染强制清理 `<script>`、`<iframe>`、事件处理器与外部 URL，所有本地资源通过独立协议（macOS/Linux/iOS 为 `hyres://localhost`，Windows WebView2 / Android 为 `http://hyres.localhost`）受限分发，禁止路径穿越。

---

## 五、常见问题排查（FAQ）

<details>
<summary><strong>1. macOS 打开提示「已损坏，无法打开，你应该将它移到废纸篓」？</strong></summary>

安装包并未损坏。当前预览版采用 ad-hoc 自签名（尚未接入 Apple 公证），通过 Chrome/Safari 下载后会带上系统隔离标记 `com.apple.quarantine`，macOS Sequoia 会直接将其拦截并显示「已损坏」。

- 推荐使用一行脚本安装（自动校验 SHA-256 且无隔离标记）：
  ```bash
  curl -fsSL https://raw.githubusercontent.com/LHYubiquitous/Hy-dictionary/main/scripts/install-macos.sh | sh
  ```
- 或手动将 `Hy-dictionary.app` 拖入「应用程序」后，在终端执行一次：
  ```bash
  xattr -cr /Applications/Hy-dictionary.app
  ```
</details>

<details>
<summary><strong>2. 离线 Argos 安装提示找不到 Python 3.10–3.12？</strong></summary>

`ctranslate2` / `argostranslate` 官方预编译轮子依赖 Python 3.10–3.12（系统自带的 Python 3.9 或过新的 3.13+ 不兼容）。请按上方「二.2 方式 A」安装 Python 3.12 后重试，或直接改用 `Local LLM (Ollama)` / 在线兜底翻译。
</details>

<details>
<summary><strong>3. Windows 下载离线模型或调用 AI/DeepL 超时？</strong></summary>

桌面端支持 Windows 自动继承系统代理（注册表 `Internet Settings`），并内置 PyPI 清华/阿里云镜像自动回退与 `argos-net.com` CDN 断点续传。如你使用代理软件，请确认已开启「系统代理」或配置了 `HTTPS_PROXY` 环境变量，然后重新点击下载即可继续断点续传（已装好的 Python 环境会自动复用）。
</details>

<details>
<summary><strong>4. Linux 上无法保存 API Key 或剪贴板监听无反应？</strong></summary>

请安装密钥库与剪贴板命令行工具：
- 密钥库：`sudo apt install libsecret-tools`（并确保 GNOME Keyring 或 KWallet Secret Service 已解锁运行）
- 剪贴板：Wayland 桌面安装 `wl-clipboard`，X11 桌面安装 `xclip` 或 `xsel`。
</details>

<details>
<summary><strong>5. 切换到 Rendered 视图时词典排版没有样式？</strong></summary>

检查 `.mdx` 同目录下是否存在对应的 `.mdd` 或伴生 `.css` 文件；如导入词典后才补放 `.mdd`，请在 `⚙` → Dictionaries 移除该词典后重新导入一次。
</details>

---

## 六、从源码构建（开发者指南）

### 环境要求
- **Rust**：`1.97.1`（或 `>= 1.92`，Edition 2024）
- **Node.js**：`20+`（CI 使用 `22`）
- **平台构建依赖**：
  - **Windows**：Microsoft C++ Build Tools（MSVC）+ WebView2 Runtime
  - **macOS**：Xcode Command Line Tools
  - **Linux（Ubuntu / Debian）**：
    ```bash
    sudo apt-get update && sudo apt-get install -y \
      libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev \
      patchelf libssl-dev libgtk-3-dev libxdo-dev
    ```

### 克隆、测试与打包
```bash
git clone https://github.com/LHYubiquitous/Hy-dictionary.git
cd Hy-dictionary

# 1. 运行 Rust 核心与桌面后端测试
cargo test --locked --manifest-path core/Cargo.toml
cargo test --locked --manifest-path app/src-tauri/Cargo.toml --lib

# 2. 安装前端依赖、校验 UI 与行为测试，并构建当前平台桌面安装包
cd app
npm ci
npm test
node scripts/test_open_dict_ui.mjs
node scripts/test_photo_doc_drop.mjs
npx tauri build

# 3. 浏览器插件测试与打包（仓库根目录执行）
cd ..
node --test extension/scripts/test.mjs
node extension/scripts/build.mjs

# 4. 微信小程序包校验与测试（可选）
node miniprogram/scripts/verify_package.mjs
node --test miniprogram/tests/*.test.mjs
```

桌面打包输出位置：
- macOS：`app/src-tauri/target/release/bundle/{macos,dmg}/`
- Windows：`app/src-tauri/target/release/bundle/{nsis,msi}/`
- Linux：`app/src-tauri/target/release/bundle/{deb,rpm,appimage}/`
- 浏览器插件：`extension/dist/{chromium,safari-webext,hy-dictionary-chromium-v0.3.1.zip}`

---

## 七、项目文档与后续路线图

- 产品规格与设计决策：[PRD.md](PRD.md) · [CrossPlatform_Dictionary_PRD_v0.2.md](CrossPlatform_Dictionary_PRD_v0.2.md) · [DECISIONS.md](DECISIONS.md) · [ARCHITECTURE.md](ARCHITECTURE.md)
- 开发进度与验证记录：[STATUS.md](STATUS.md) · [ROADMAP.md](ROADMAP.md) · [LICENSE_AUDIT.md](LICENSE_AUDIT.md)
- 专题实现文档：
  - **浏览器插件（Chrome/Edge/Brave MV3 + Safari）**：[docs/PLAN_BROWSER_EXTENSION.md](docs/PLAN_BROWSER_EXTENSION.md) · [extension/safari/README.md](extension/safari/README.md)
  - **移动端（iOS + Android · Tauri 2 Mobile）**：[docs/PLAN_MOBILE.md](docs/PLAN_MOBILE.md)
  - **开源词库中心 / 拍照与文档翻译 / 俄语德语 / 微信小程序**：[docs/PLAN_OPEN_DICT_PACKS.md](docs/PLAN_OPEN_DICT_PACKS.md) · [docs/PLAN_PHOTO_AND_DOC_TRANSLATE.md](docs/PLAN_PHOTO_AND_DOC_TRANSLATE.md) · [docs/PLAN_MULTILANG_RU_ZH.md](docs/PLAN_MULTILANG_RU_ZH.md) · [docs/PLAN_MULTILANG_DE.md](docs/PLAN_MULTILANG_DE.md) · [miniprogram/README.md](miniprogram/README.md)
