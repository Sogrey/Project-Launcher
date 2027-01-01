# Project Launcher

基于 **Tauri 2 + Vue 3 + Rust** 的本地项目启动器。按**命名工作区**管理多个 Node.js 项目，支持多脚本并行启停、实时日志与端口快捷打开。

界面为深色科技风（网格底纹），主区域三栏布局：**项目列表 | 运行中 | 日志 / 异常**。

## 功能特性

- **命名工作区** — 工作区是分组名称（不是目录）；可按业务创建多个工作区并本地持久化
- **三栏看板**
  - 左：项目列表（常驻，不因启动而移出）
  - 中：运行中（每个「项目 + 脚本」一条）
  - 右上：选中运行任务的实时日志；右下：异常退出记录
- **多脚本并行** — 同一项目可同时跑多个命令（如 `dev` + `build`）；结束后自动离开「运行中」
- **项目管理抽屉** — 点击左侧项目：运行状态表（红黄绿指示灯）、包管理器/构建工具、脚本启停/重启（图标按钮；日志在右侧，不在抽屉内）
- **自定义命令** — 抽屉内可临时输入 `package.json` 之外的命令（初始化、脚手架、全局安装等），在项目目录执行；一次性运行、不写入项目配置，日志/端口/停止与内置脚本一致
- **脚本过滤** — 自动忽略 `package.json` 里以 `//`、`#`、`@` 等非法字符开头的“注释脚本”
- **一键启停 / install** — 支持 npm / pnpm / yarn（按项目自动检测：`packageManager` 字段 → 锁文件 → 默认 npm）；可停单脚本、停项目全部脚本、一键全停
- **Rust 项目支持** — 含 `Cargo.toml` 的目录自动识别为 Rust 项目：内置 `cargo run / check / build / clippy / test` 等任务与 `cargo fetch` 下载依赖；build·check·clippy 类同样走并发限流排队
- **Python 项目支持（uv）** — 含 `pyproject.toml` 的目录自动识别为 Python 项目：`uv sync` 安装依赖、`[project.scripts]` 入口命令直接运行、依赖含 pytest 时提供测试任务；未安装 uv 时提示安装
- **Go 项目支持** — 含 `go.mod` 的目录自动识别为 Go 项目：`go run .` 直接运行、`go build ./...` / `go test ./...` / `go vet ./...`；「拉取依赖」执行 `go mod download`；未安装 go 时提示安装
- **Java 项目支持（Maven / Gradle）** — 含 `pom.xml` 识别为 Maven 项目（`mvn spring-boot:run` / `exec:java` / `package` / `test`）；含 `build.gradle(.kts)` / `settings.gradle(.kts)` 识别为 Gradle 项目（一律通过项目自带 `gradlew` 包装器执行，不依赖全局 Gradle，Unix 下自动补执行位）；run 任务从入口推断：Spring Boot 优先，次选 exec-maven-plugin / application 插件；未检测到工具链时提示安装
- **项目类型徽标** — 项目列表与详情抽屉的名称旁显示开发框架类型徽标（Rust、Python、Go、Java、Vue、Next、React、Node.js 等，按脚本内容/manifest 推断）；详情页附「框架 · 包管理器/构建工具」标签，快速识别项目类型
- **智能日志焦点** — 点击中间列查看对应日志；批量启动时不会抢当前焦点（`focusRunIfIdle`）
- **彩色实时日志** — xterm.js + ResizeObserver；端口按脚本从日志中提取并隔离显示
- **可选目录导入** — 扫描某根目录下的 `package.json` / `Cargo.toml` / `pyproject.toml` / `go.mod` / `pom.xml` / `build.gradle(.kts)` / `settings.gradle(.kts)` 并入当前工作区
- **系统托盘** — 关闭窗口最小化到托盘，托盘菜单可一键全停

## 技术栈

| 类型 | 技术 |
|------|------|
| 桌面框架 | Tauri 2.x |
| 前端 | Vue 3 + TypeScript + Pinia + Vite 5 |
| 终端 | xterm.js |
| UI 提示 | Element Plus（按需 Message） |
| 后端 | Rust（进程管理 / IPC / 持久化） |

## 前置依赖

- Node.js >= 18
- Rust >= 1.75
- Windows：Visual Studio Build Tools（含 C++ 工具链）

## 安装与运行

```bash
# 安装依赖
npm install

# 开发模式（推荐）
npm run tauri:dev

# 仅前端（无 Tauri 壳）
npm run dev
```

### 生产构建

```bash
npm run build          # 构建前端
npm run tauri:build    # 打包桌面应用
```

### 常用脚本

| 脚本 | 说明 |
|------|------|
| `npm run tauri:dev` | Tauri 开发模式 |
| `npm run tauri:build` | 构建安装包 |
| `npm run typecheck` | TypeScript 检查 |
| `npm run build` | 构建前端到 `dist/` |
| `npm run clean` | 清理构建产物 |

## 使用说明

### 工作区

1. 顶栏点击「工作区」
2. 输入名称创建分组（如「前台」「Demo」）
3. 切换工作区前会停止当前运行中的进程
4. 配置保存在应用本地 JSON，重启后恢复上次工作区

### 添加 / 移除项目

- **新增**：选择含 `package.json`（Node 项目）或 `Cargo.toml`（Rust 项目）的目录，加入当前工作区
- **从目录导入**：在工作区面板中批量扫描并入（跳过 `node_modules` / `target` / `.` 开头目录）
- **移除**：卡片 × 或抽屉「从工作区移除」（需确认；仅解绑关联，不删磁盘文件；运行中会先停止）
- **脚本识别**：只列出可运行脚本名（字母/数字/`_` 开头，且符合 `a-zA-Z0-9_:-`）；以 `//`、`#`、`@`、`/*` 等开头的伪注释 key 会被过滤
- **脚本同步**：应用启动时在后台重新读取各项目的 `package.json`（不阻塞开抽屉），新增/删除的脚本会自动更新

### 看板布局

| 区域 | 说明 |
|------|------|
| **项目列表** | 工作区内全部项目；可拖拽排序；点击打开管理抽屉（可打开目录 / 用已检测 IDE 打开） |
| **运行中** | 每个运行中的脚本一条；点击后在右上显示对应日志；有端口时显示可点击链接 |
| **日志输出** | 当前选中运行中或异常任务的输出；可点「取消」清除焦点 |
| **异常** | 非正常退出记录；点击在右上查看该任务日志（不打开抽屉）；可清除 |

关闭项目管理抽屉**不会**清除右侧日志焦点（二者独立）；需要时可在日志区点「取消」。

### 启动 / 停止

1. 在「项目列表」打开抽屉，可选先 `install`，再启动 `dev` / `build` 等（可并行）
2. 抽屉内可「打开目录」（资源管理器）或选择已安装的 IDE（VS Code / Cursor / Trae CN / CodeBuddy (CN|Intl) 等）。Windows 下优先读卸载注册表定位自定义安装路径，其次 PATH，最后才是常见默认目录
3. 无日志焦点时，新启动的任务会自动出现在右侧；已有焦点时保持当前任务（避免批量启动乱跳）
4. 也可在中间列手动点选要看的任务
5. 停止方式：运行中卡片 ■、抽屉内按脚本停止 / 停止全部、项目卡片 ■■、顶栏「一键全停」

### 端口

仅当**该脚本**的日志中检测到端口时才显示链接（按 run 隔离，不会把 `dev` 的端口挂到 `build` 上）。点击即可打开 `http://localhost:端口`。

### 自定义命令（package.json 之外）

项目初始化常常需要跑 `package.json` 里没有的命令（如脚手架初始化、全局安装、`git`/`python` 之类的准备步骤）。在项目抽屉底部「自定义命令」区块：

- 输入命令后点「运行」（或回车），会在**项目目录**下执行；Windows 走 `cmd /C`，其他平台走 `sh -c`
- **一次性执行，不保存记录**：不会写入项目配置，重启应用后不会保留历史命令
- 运行中的自定义命令与内置脚本一样：右侧查看日志、自动识别端口，可在「运行状态」表停止，也计入「停止全部」与「一键全停」
- 支持 `&&` 串联多条命令；为避免歧义不支持换行（请用 `&&` 连接）

### Rust 项目

- 目录同时含 `package.json` 与 `Cargo.toml` 时**优先按 Node 项目**处理（如 Tauri 应用根目录）；仅有 `Cargo.toml` 且含 `[package]` 段则识别为 Rust 项目
- Rust 项目抽屉内提供固定 cargo 任务：`run` / `run --release`（不限流）、`check` / `build` / `build --release` / `clippy` / `test`（编译类，走 build 并发限流排队）
- 「下载依赖」执行 `cargo fetch`（仅下载不编译）；首次 `run` / `build` 也会自动拉取并编译依赖
- 项目名取自 `Cargo.toml` 的 `[package] name`，无则回退为目录名
- 运行、停止、日志、异常、「停止全部」与 Node 项目完全一致；日志自动着色（`CARGO_TERM_COLOR=always`）

### Python 项目（uv）

- 目录含 `pyproject.toml`（且有 `[project]` / `[tool.poetry]` / `[tool.uv]` 段）且无 `package.json` / `Cargo.toml` 时识别为 Python 项目
- 「安装依赖」= `uv sync`（创建/更新 `.venv` 并安装依赖）
- 任务集按项目自动生成：`uv sync` + 每个 `[project.scripts]` 入口命令（`uv run <名>`）+ 依赖含 pytest 时的 `uv run pytest`；均不限流
- 项目名取自 `pyproject.toml` 的 `[project] name`，无则回退为目录名
- 未安装 uv 时打开抽屉会提示安装（https://docs.astral.sh/uv/）；运行其他任意命令可走「自定义命令」
- 目录扫描会跳过 `.venv` / `venv`

### Go 项目

- 目录含 `go.mod` 且无更高优先级 manifest（`package.json` / `Cargo.toml` / `pyproject.toml`）时识别为 Go 项目
- 抽屉内提供固定 go 任务：`go run .`（不限流）、`go build ./...` / `go test ./...`（编译类，走 build 并发限流排队）、`go vet ./...`
- 「拉取依赖」执行 `go mod download`（仅下载到本地缓存不编译）
- 项目名取自 `go.mod` 的 `module` 路径末段（如 `github.com/sogrey/demo` → `demo`），无则回退为目录名
- 未安装 go 时打开抽屉会提示安装（https://go.dev/dl/）

### Java 项目（Maven / Gradle）

- 目录含 `pom.xml` 识别为 **Maven** 项目；含 `build.gradle` / `build.gradle.kts` / `settings.gradle` / `settings.gradle.kts` 识别为 **Gradle** 项目（均需无更高优先级 manifest）
- **Gradle 任务一律通过项目自带 `gradlew`（Windows 为 `gradlew.bat`）执行**，不依赖全局 Gradle；缺失包装器时启动被拒并提示先在项目目录运行 `gradle wrapper` 生成，抽屉也会显示环境警告
- 任务集按项目自动生成：`mvn package -DskipTests` / `mvn test`、`gradlew build` / `gradlew test`（编译类限流排队）——run 任务从入口推断：Spring Boot 工程（pom/构建脚本含 `spring-boot`）提供 `mvn spring-boot:run` / `gradlew bootRun`，配置 exec-maven-plugin 的工程提供 `mvn exec:java`，Gradle application 插件工程提供 `gradlew run`；均无可执行入口时不展示 run，可走「自定义命令」
- 「下载依赖」Maven 执行 `mvn dependency:resolve`，Gradle 执行 `gradlew dependencies`
- Maven 项目名取自 `pom.xml` 首个 `<artifactId>`；Gradle 项目名取自 `rootProject.name`；均回退为目录名
- 未检测到 mvn / 全局 gradle（仅缺包装器时）会提示安装指引

## 项目结构

```
Project-Launcher/
├── src/
│   ├── components/
│   │   ├── Dashboard.vue        # 三栏看板 + 工作区 + 右侧日志/异常
│   │   ├── ProjectDetail.vue    # 项目管理抽屉（编排壳，按类型挂载 kind 面板）
│   │   ├── LogPanel.vue         # xterm 日志面板
│   │   └── project-detail/
│   │       ├── ScriptListSection.vue  # 脚本列表（类型无关公共区块）
│   │       └── kinds/                 # 各类型面板（新增类型加一个组件）
│   │           ├── NodeKindPanel.vue
│   │           ├── RustKindPanel.vue
│   │           ├── PythonKindPanel.vue
│   │           ├── GoKindPanel.vue
│   │           ├── MavenKindPanel.vue
│   │           └── GradleKindPanel.vue
│   ├── stores/project.ts        # 工作区 / 项目 / 多进程运行状态
│   ├── style.css                # 全局科技风主题与网格底纹
│   ├── utils/toast.ts
│   ├── App.vue
│   └── main.ts
├── src-tauri/
│   ├── src/
│   │   ├── commands.rs          # IPC 薄壳：进程管理 / 扫描路由 / 配置
│   │   ├── project_kinds/       # 类型适配器注册表（新增类型加一个模块）
│   │   │   ├── mod.rs           #   trait + KindRegistry
│   │   │   ├── node.rs
│   │   │   ├── rust.rs
│   │   │   ├── python.rs
│   │   │   ├── go.rs
│   │   │   ├── maven.rs
│   │   │   └── gradle.rs
│   │   └── main.rs
│   └── tauri.conf.json
├── package.json
└── vite.config.ts
```

## 开发提示

1. **后端**：`src-tauri/src/commands.rs`  
   - 进程以 `runId = pathId@script` 为键  
   - 入队检查与 insert 在同一把锁内（避免 TOCTOU）；拒绝入队时先释放锁再 `kill_process_tree`  
   - 同时运行上限：`MAX_RUNNING_PROCESSES`（默认 20）
   - **仅 build 类限流**：`build` / `compile` / `bundle` / `typecheck` 等默认并发 3，超出自动排队顺延；`dev` / `start` / `serve` / `install` 等不限流
   - 设置页可改 build 并发（1–8）；启动 build 前若可用内存过低会警告（可继续并加入排队）
   - 子进程在 Windows 上以 BelowNormal 优先级运行
2. **前端状态**：`src/stores/project.ts`  
   - `selectProject` → 开/关抽屉  
   - `selectRun` → 右侧日志焦点  
   - `focusRunIfIdle` → 仅在无焦点或原焦点已结束时自动切换  
   - `epoch` / `pendingStopEpoch` → 忽略重启后的陈旧 stop/exit 事件
3. **UI**：`src/components/` + `src/style.css`

### Run ID 格式

进程标识为 `{pathId}@{script}`：

- `pathId`：路径中字母/数字保留，其余字符编码为 `_HEX_`（如 `-` → `_2D_`），前后端算法一致
- `script`：白名单脚本名、`install`，或一次性自定义命令的运行 key（`custom_xxx`，仅存在于本次会话内存）

**升级说明**：早期版本曾把所有非字母数字统一替换为 `_`，与当前 `_HEX_` 编码不兼容。runId **仅存在于内存**（配置里存的是项目路径，不是 pathId）；升级后重启应用即可。若有外部工具监听 `project:log` / `project:exited` / `project:stopped` 等事件，请按新格式解析 payload 中的 id 字段（历史命名仍为 `project_id`，值为 runId）。

调试：`npm run tauri:dev`；可用 WebView 开发者工具。

## 许可证

MIT License

## 贡献

欢迎提交 Issue 和 Pull Request：  
[https://github.com/Sogrey/Project-Launcher](https://github.com/Sogrey/Project-Launcher)
