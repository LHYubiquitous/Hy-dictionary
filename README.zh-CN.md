# Hy-dictionary

English: [README.md](README.md) | **简体中文**

## 简介与开发背景

**Hy-dictionary** 是一款基于 **Tauri 2 + Rust（`hy-core` / `mdictlib`）** 构建的跨平台桌面电子词典与翻译工具，支持 **macOS、Windows 与 Linux**。

项目源于英语精读与语言学习中的实际需求：市面上难以找到一款能够**同时纯净、快速地检索单词与句子多重含义**，并服务于系统学习词汇、短语与句法的电子词典。Hy-dictionary 将本地离线词库检索、英文词形与短语识别、逐句双语对照翻译以及按需触发的 AI 辅助分析整合在同一工作区中，兼顾查阅效率与深度学习体验。

### 核心特性

- **统一检索入口（单词、词形、短语与整句）**
  - 自动执行英文词形还原（如 `went` → `go`、`running` → `run`、`backed out of` → `back out of`）。
  - 优先匹配完整短语词条（如 `back out of`）；对于词库未直接收录的多词表达，顶部自动给出整句译文，下方继续列出命中的子短语词条。
  - 输入多行段落或带编号、项目符号列表的英文文本时，默认输出保留原始换行与列表结构的**逐句中英对照（`Bilingual`）**，支持切换为合并译文（`Merged`）。
- **句内划词预览与多标签并行查阅**
  - 在整句面板或词典释义中，单击单词或拖拽选中短语（自动补齐完整英文词边界），弹出悬浮预览卡同步展示译文与词典义项。
  - 点击 **`Open in Tab ↗`** 可在新标签页展开完整词条，保留当前阅读页面并支持多词条并行查阅。
- **结构化视图与完整原文并存**
  - 支持导入本地 `.mdx` / `.mdd` 词库及同目录 `.css`，首次打开生成持久化本地索引，后续启动毫秒级加载；多词典支持拖拽排序优先级、自定义别名，以及按词典独立配置检索开关、显示开关与返回条数上限（`Top N`）。
  - 提供按词性分组、完整呈现全部义项的 **Structured（双语结构化视图）**，并支持随时切换至沙盒隔离的 **Rendered（原版排版视图）** 与 **Raw（原始源码视图）**。
- **离线优先与按需触发的流式 AI 补充**
  - 本地词典查询完全离线运行；翻译优先调用本地引擎（支持一键安装 Argos 本地英译中模型，或连接本地 Ollama / LM Studio），在线翻译默认关闭。
  - 需要补充术语解释、语境义项、同义辨析、词源构词或句法拆解时，可勾选任务标签并手动点击 **`Ask AI`** 获取实时流式输出（来源标注为 AI 补充）；切换标签页后请求仍在后台继续执行并显示状态指示。
- **桌面效率特性与原生安全存储**
  - 支持顶栏开关 **剪贴板监听（`📋`）**、内置可筛选的 **本地历史记录（`🕒`）** 与输入框 **`↑` / `↓`** 历史回溯；所有 API Key 均存储于操作系统原生安全凭据库。

---

## 一、快速下载与安装

前往 **[GitHub Releases（v0.1.0）](https://github.com/LHYubiquitous/Hy-dictionary/releases/tag/v0.1.0)** 下载对应平台安装包（含 `SHA256SUMS.txt` 校验文件）：

### Windows（x64）
1. 下载 **`Hy-dictionary_0.1.0_x64-setup.exe`**（推荐，用户级安装，无需管理员权限）或 `Hy-dictionary_0.1.0_x64_en-US.msi`。
2. 双击运行安装。如 Windows SmartScreen 弹出未签名提示，点击 **「更多信息」→「仍要运行」**。
3. 需系统已具备 WebView2 Runtime（Windows 10/11 默认自带，缺失时安装器会自动引导安装）。

### macOS（Apple Silicon · M1–M4）

- **方式 1（推荐，一行命令自动安装，自动校验 SHA-256 且不触发浏览器「已损坏」拦截）**：
  打开「终端」（`⌘ + 空格` 搜 `终端`）粘贴回车：
  ```bash
  curl -fsSL https://raw.githubusercontent.com/LHYubiquitous/Hy-dictionary/main/scripts/install-macos.sh | sh
  ```
- **方式 2（手动下载 `.dmg` 安装）**：
  1. 下载 **`Hy-dictionary_*_aarch64.dmg`**，双击挂载后将 `Hy-dictionary.app` 拖入 `Applications`（应用程序）。
  2. 当前版本为 ad-hoc 自签名（未经过 Apple 公证）。在 Apple Silicon + macOS Sequoia（15.x）上，通过浏览器下载的应用会因 `com.apple.quarantine` 隔离属性弹出「已损坏，无法打开」；在终端执行一次清除隔离属性命令后重新打开即可：
     ```bash
     xattr -cr /Applications/Hy-dictionary.app
     ```

### Linux（x64）
按发行版任选一种格式：
- **Ubuntu / Debian（`.deb`）**：
  ```bash
  sudo apt install ./Hy-dictionary_0.1.0_amd64.deb
  ```
- **Fedora / RHEL / openSUSE（`.rpm`）**：
  ```bash
  sudo dnf install ./Hy-dictionary-0.1.0-1.x86_64.rpm
  ```
- **通用便携版（`.AppImage`）**：
  ```bash
  chmod +x Hy-dictionary_0.1.0_amd64.AppImage
  ./Hy-dictionary_0.1.0_amd64.AppImage
  ```
- **推荐安装的可选运行依赖**（用于系统密钥库保存 API Key 及剪贴板监听）：
  ```bash
  # Debian / Ubuntu
  sudo apt install -y libsecret-tools wl-clipboard xclip
  ```

---

## 二、首次使用配置步骤

> **说明**：安装包不包含词典数据，请导入本地合法持有的 `.mdx` / `.mdd` 文件。

### 1. 导入本地词典（必选）
1. 点击右上角 **`⚙`** 打开设置，进入 **Dictionaries**。
2. 点击 **`+ Import .mdx…`** 选择你的 `.mdx` 文件：
   - 同目录同名 `.mdd` 资源包（含大小写差异如 `.MDD`）会自动配对。
   - 同目录的松散 `.css` / 字体 / 图片也会被安全加载到 `Rendered` 视图。
3. 在词典列表中你可以：
   - **拖拽整行**调整词典展示优先级（顶部为 `#1`）。
   - 直接编辑名称栏设置自定义简称（别名）。
   - 独立控制每本词典的 **Search（是否参与检索）**、**Display（是否展示结果）** 和 **Top N（单源最多返回条数）**。

### 2. 配置整句与短语翻译（可选）
进入 **`⚙` → Translation**，翻译遵循 **「离线引擎优先，在线引擎默认关闭」**：

- **方式 A：Argos 本地离线英译中（推荐，约 70 MB）**
  1. 确保电脑已安装 **Python 3.10–3.12**（注意不支持 3.9 或 3.13+）：
     - **Windows**：从 [python.org](https://www.python.org/downloads/) 安装 Python 3.12，或执行：
       ```powershell
       winget install Python.Python.3.12
       ```
     - **macOS**：
       ```bash
       brew install python@3.12
       ```
     - **Ubuntu / Debian**：
       ```bash
       sudo apt install -y python3.12 python3.12-venv
       ```
  2. 在 **Offline Engine** 保持 `Argos Local (EN → ZH)`，点击 **`Download (~70 MB)`**。
  3. 安装器会自动创建独立轻量虚拟环境（不含 PyTorch / Stanza / MiniSBD）：
     - 若官方 PyPI 超时，自动依次回退清华源 / 阿里云镜像。
     - 模型从官方 `argos-net.com` CDN 下载并支持断点续传；Windows 下会自动读取系统代理设置。

- **方式 B：本地大模型翻译（Ollama / LM Studio，支持中英互译）**
  1. 将 **Offline Engine** 切换为 `Local LLM (Ollama / LM Studio)`。
  2. 填写本地地址（默认 `http://127.0.0.1:11434/v1`）与已拉取的模型名（如 `qwen2.5:7b`、`gemma3:4b`），点击 **`Save`**。

- **方式 C：在线兜底翻译（默认关闭）**
  1. 勾选 **Enable online translation**（仅在离线引擎不可用时触发）。
  2. 选择服务商并点击 **`Save`**：
     - `MyMemory (Free)`：免 API Key，直接可用。
     - `DeepL API (Free / Pro)`：输入密钥点 `Save Key` 存入系统密钥库，自动识别免费版（`:fx`）与付费版及中英方向。
     - `AI Profile (Reuse)`：直接复用下方已配置的 AI 模型进行中英互译。
     - `Custom HTTP Provider`：兼容自建 LibreTranslate 接口。

### 3. 配置 AI 补充（可选 · 仅手动触发）
1. 进入 **`⚙` → AI Providers**，支持 **Gemini、OpenAI、DeepSeek、Antigravity、Ollama、Custom** 多配置卡片与拖拽排序。
2. 展开对应卡片：
   - 远程接口：输入 API Key 后点击 **`Save Key`**（仅存入系统安全凭据库，不写明文 JSON）。
   - 本地接口（`127.0.0.1` / `localhost` / 局域网）：API Key 可留空。
   - 点击 **`Fetch`** 自动拉取可用模型列表，选中后点击 **`Save`**。
3. 使用时，在查询结果底部的 **AI Supplement** 栏勾选所需任务（术语补全 / 语境义项 / 同义替换 / 词源构词 / 句子拆解 / 俚语缩写），点击 **`Ask AI`** 实时流式输出，切换标签页时会在后台继续完成。

---

## 三、常用功能与快捷键

### 视图与交互
- **三视图切换**（`⚙` → Display）：
  - **Structured**：按词性分组的中英释义卡片（默认折叠长释义，可一键展开全部义项）。
  - **Rendered**：在禁脚本 `<iframe sandbox="allow-same-origin">` 内还原词典原生 HTML/CSS 排版，支持内部词条跳转（`entry://`），拦截外部跳转与恶意脚本。
  - **Raw**：完整未经修改的词条源码。
- **查询模式**（搜索框左侧下拉）：`Auto`（自动判断词/句；未命中直接词条的多词短语会同时展示整句翻译与下方子短语词典命中）、`Word`（强制查词典）、`Sentence`（强制整句翻译）。
- **划词速查**：在例句、释义或整句面板中**单击单词**或**拖拽选中短语**，自动扩展为完整英文单词并弹出预览浮窗，可点 `Open in Tab ↗` 在新标签页深入查阅。
- **双语对照**：整句翻译支持 `Bilingual`（逐句对照，保留列表符号与换行）与 `Merged`（合并译文）切换及一键 `Copy`。
- **剪贴板监听（`📋`）**：默认关闭；点击主界面顶栏 `📋` 开启后，复制文本即可自动查词/翻译（上限 4,000 字符）。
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

---

## 四、本地数据路径与安全边界

所有用户配置、索引侧车文件与搜索历史均仅存于本机应用数据目录：

| 平台 | 本地数据目录 | API Key 安全存储方式 |
| --- | --- | --- |
| **macOS** | `~/Library/Application Support/dev.hy.dictionary/` | macOS Keychain（`security`） |
| **Windows** | `%APPDATA%\dev.hy.dictionary\` | Windows Credential Manager（原生 `advapi32`） |
| **Linux** | `~/.local/share/dev.hy.dictionary/` | FreeDesktop Secret Service（`secret-tool`） |

- 词典目录仅记录 `.mdx`/`.mdd` 的本地路径引用，并在 `indexes/` 下生成 `.aaidx` 索引文件。
- 词典 HTML 渲染强制清理 `<script>`、`<iframe>`、事件处理器与外部 URL，所有本地资源通过独立协议（macOS/Linux 为 `hyres://localhost`，Windows WebView2 为 `http://hyres.localhost`）受限分发，禁止路径穿越。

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

`v0.1.0` 已支持 Windows 自动继承系统代理（注册表 `Internet Settings`），并内置 PyPI 清华/阿里云镜像自动回退与 `argos-net.com` CDN 断点续传。如你使用代理软件，请确认已开启「系统代理」或配置了 `HTTPS_PROXY` 环境变量，然后重新点击下载即可继续断点续传（已装好的 Python 环境会自动复用）。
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

# 1. 运行 Rust 核心与 P1 回归测试（24 项）
cargo test --locked --manifest-path core/Cargo.toml

# 2. 运行桌面后端单元测试（11 项）
cargo test --locked --manifest-path app/src-tauri/Cargo.toml --lib

# 3. 安装前端 CLI 依赖并校验 UI 语法与 DOM 绑定
cd app
npm ci
npm test

# 4. 构建当前平台的桌面安装包
npx tauri build
```

打包输出位置：
- macOS：`app/src-tauri/target/release/bundle/{macos,dmg}/`
- Windows：`app/src-tauri/target/release/bundle/{nsis,msi}/`
- Linux：`app/src-tauri/target/release/bundle/{deb,rpm,appimage}/`

---

## 七、项目文档与后续路线图

- 产品规格与设计决策：[PRD.md](PRD.md) · [CrossPlatform_Dictionary_PRD_v0.2.md](CrossPlatform_Dictionary_PRD_v0.2.md) · [DECISIONS.md](DECISIONS.md) · [ARCHITECTURE.md](ARCHITECTURE.md)
- 开发进度与验证记录：[STATUS.md](STATUS.md) · [ROADMAP.md](ROADMAP.md) · [LICENSE_AUDIT.md](LICENSE_AUDIT.md)
- 下一阶段并行研发计划：
  - **浏览器插件（Chrome/Edge/Brave MV3 + Safari macOS/iOS）**：[docs/PLAN_BROWSER_EXTENSION.md](docs/PLAN_BROWSER_EXTENSION.md) · [Safari 扩展使用与打包指南](extension/safari/README.md)
  - **移动端（iOS + Android · Tauri 2 Mobile）**：[docs/PLAN_MOBILE.md](docs/PLAN_MOBILE.md)
