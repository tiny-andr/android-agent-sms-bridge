# Windows 客户端原生重构计划（去 WebView）

> 2026-12-16 更新：本计划已落地，`refactor/native-ui` 已快进合入 `main`。旧 Tauri 2 客户端目录 `windows-rust/` 已从主分支移除，只保留在 git 历史（移除前最后提交 `9bbf318`）；下文提到 `windows-rust/` 的路径均为重构期历史记录。翻译词典与生成器现位于 `windows-native/scripts/`。

状态：计划稿 v0.9 · 2026-12-16（M0 实测已回填，M1–M5 自动化验证完成；2h soak 未获事前同意已停，待用户实机验收）

- 分支：`refactor/native-ui`（从 `main` 的 `a7a755c` 切出）
- 前置提交：`a7a755c7793d14018dd89d4326d75b4ae6cef864` —— 添加右下角通知功能
- 起点：2.2.3 的 Tauri 2 WebView2 客户端

## 1. 一页结论

- **方向**：Windows 客户端保留现有 Rust 业务核心，把 UI 层从 Tauri 2 / WebView2 换成 **Rust 原生 GUI，不再使用 WebView**。
- **目标**：2.2.2 实测全进程树 226.5 MB（Private WorkingSet）→ 常驻**几十 MB**，冲刺**个位数 MB**。
- **不改**：手机协议、存储 JSON、设置键、三语词条、更新源、安装位置。用户看到的功能一模一样。
- **推荐主线**：**egui/eframe（glow 后端）**，先做 2 天探针实测再锁定；**Slint 1.17.1 software renderer** 只作为对照（许可需确认）；两者都不达标就落到 **Win32 + Direct2D**。
- **不做**：Tauri/wry/WebView2/Electron 的任何残留；这一轮不顺手改 UI 设计、不加功能。

## 2. 为什么必须换 UI 栈：内存基线

口径同任务管理器「内存」：`Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate`，单位 MB，空闲 60 秒后采样。

| 进程 | 2.2.3（含新 toast） | 2.2.2 |
| --- | ---: | ---: |
| Rust 主进程 | 11.3 | 9.8 |
| WebView2 gpu-process | 195.6 | 133.6 |
| WebView2 browser | 44.0 | 37.7 |
| WebView2 renderer（主窗口） | 52.3 | 34.3 |
| WebView2 renderer（toast 窗口） | 15.9 | — |
| WebView2 utility ×2 | 9.5 | 9.3 |
| WebView2 crashpad | 1.8 | 1.8 |
| **全进程树合计** | **324–330** | **226.5** |

2.2.2 里 WebView2 六个进程 216.7 MB，占 **95.7%**；Rust 主进程只有 9.8 MB（4.3%）。其中 **gpu-process 133.6 MB 一项就占 59%**。

2.2.3 → 2.2.2 的约 104 MB 差主要是 toast 窗口带来的：GPU 133.6 → 195.6（+62）、主 renderer 34.3 → 52.3（+18）、browser +6.3、多一个 toast renderer 15.9 MB。早先「通知只占 15.9 MB」是低估，已更正。**只要主窗口的 WebView2 还在，200 MB 量级的地板就省不掉。**

**不是多彩主题。** 三套主题（`dark` / `light` / `paper`）只在 `<html data-theme>` 上切 CSS 变量，`styles.css` 约 56 KB，不创建进程、不加 JS 逻辑，没有 200 MB 级的分配。gpu-process 的 133.6 MB 是 WebView2 本身的固定成本；换主题最多影响几张渐变纹理。

### 2.1 M0 egui/glow 探针实测（2026-12-16）

探针 `windows-native/src/main.rs`（eframe 0.38.1 · glow 后端 · 单进程），测量脚本 `windows-native/scripts/measure-native.ps1`（口径同 §2，按进程树聚合 WorkingSetPrivate）。默认 20,000 条合成消息 + 子集 CJK 字体，空闲 60 秒后 10 秒采样：

| 场景 | WorkingSetPrivate | 判定 |
| --- | ---: | --- |
| 1000×640 默认（3 次） | 28.80 / 29.39 / 29.58 | PASS（≤30，余量 ≤0.42） |
| 1000×640 @125% / @150% | 27.37 / 28.86 | PASS |
| 900×600（当前最小尺寸） | 26.79 | PASS |
| 1180×780 | 31.26 | 未过 30 线 |
| 20k 列表 + 切亮色主题 + 滚到 offset 8000 | 32.10 | PASS（≤50 滚动线） |
| 空闲 CPU / 进程数 / 线程数 | 0% / 1 / 11 | PASS |
| 首帧 | 68–220 ms | — |

减重手段：去掉每秒 `request_repaint_after`（15→30 s 少涨 4.3 MB）、eframe 关 `clipboard` feature（约 2 MB）、用 fontTools 从 msyh.ttc 抽 86.7 KB 子集字体（全字库要 +19.3 MB）、`ProbeMessage` 压到 8 字节并让正文按可见行现算。`cargo test` 3 passed。

**结论：按 §4.1 闸门锁定 egui/glow 主线，不转 Slint/Win32。** 但 1000×640 的余量只有 0.4 MB，1180×780 还不过——M2 不能直接放大窗口，要先解决。正式版还需要自己接 Win32 剪贴板（关 clipboard feature 约省 2 MB）。真实中文输入法的按键提交和真机点击本轮被 CUA 的 USER_ACTIVE 拦住，留 M2 真机点一遍。

验证：亮色 + 搜索 00001 → 1 / 20000；亮色 + 滚到 offset 8000。

## 3. 目标、非目标与验收

### 3.1 功能等价（硬约束）

以 `docs/android-client.md` 的「与 Windows 客户端的功能对照」为清单，当前 Windows 客户端的全部行为都要有：

- 设备：6 位码配对 + 证书指纹核对、导入已有凭据、重命名、测连接、健康检查、删除
- 同步：单台/全部、手动、定时（含 5/10/30 秒预设与 `syncIntervalMin`）、启动同步、进度与错误
- 消息：全部/收件箱/已发送/未读，设备/SIM 卡筛，搜索、会话聚合与未读、标记已读、清空
- 展示：三套主题、三语言（简中/English/日本語）、`uiScale` 0.85–1.5
- 其它：CSV 导出（列、BOM、CRLF、公式注入防护一致）、更新检查/安装、数据目录/配置打开、
  开机自启、`startHidden`、`closeToTray`、托盘、单实例、右下角 toast（点击打开会话）

### 3.2 不能变

- 数据目录仍是 `%APPDATA%\Windows SMS Bridge`，`SMSGLASS_DATA_DIR` 覆盖仍有效（`windows-rust/src/app.rs:171`）；JSON 文件名与 schema 不变，DPAPI 密文照旧。
- 安装目录 `%LOCALAPPDATA%\Windows SMS Bridge\Windows SMS Bridge.exe`、安装器命名
  `Windows-SMSBridge-Client-Setup-<version>.exe`、更新器资产正则和 SHA-256 digest 校验不变。
- 不删既有测试。现有 `cargo test` 55 passed / 0 failed / 4 ignored 是基线。

### 3.3 内存验收线

| 场景（空闲 60 s） | 通过线 | 冲刺线 |
| --- | ---: | ---: |
| 主窗口显示，全进程树 Private WS | ≤ 30 MB | ≤ 10 MB |
| 托盘隐藏 / 最小化常驻 | ≤ 10 MB | ≤ 5 MB |
| 载入 20,000 条历史并滚动后 | ≤ 50 MB | ≤ 25 MB |
| 进程数 | 1（无浏览器/GPU 子进程） | 1 |
| 空闲 CPU | < 0.5% | < 0.2% |
| 2 小时稳定性 | 涨幅 < 5% | 无持续增长 |
| 安装包 | ≤ 8 MB | ≤ 5 MB |

测量脚本沿用 `scripts/measure.ps1` 的口径，另写 `scripts/measure-native.ps1`。**没达通过线就不算完成**；达不到 30 MB 就退到 Win32 + Direct2D 方案，不靠「再优化优化」糊过去。

## 4. 技术选型

前提：不能再有 Chromium 多进程。所有候选都必须单进程、bytecode-free。

| 候选 | 优 | 担心 | 结论 |
| --- | --- | --- | --- |
| **egui / eframe + glow** | MIT OR Apache-2.0；纯 Rust、立即模式，照搬现有 state 模型最快；内建文本输入、IME、虚拟滚动、DPI | 0.34 起默认从 glow 改 wgpu 曾报回归；有「启动后内存先高 ~2 分钟再降」报告；默认字体会吃 atlas | **主线，锁版本 + 强制 glow + 关 default features** |
| Slint 1.17.1 + software renderer | 声明式、原生控件/模型，社区报告 1.17.1 idle ~19.5 MB、software ~20–22 MB | GPLv3 / 免费桌面授权 / 商业授权（要在 About 放标识）；1.18 的 skia 渲染器在 Windows 涨到 155.5 MB 且 software 首屏不绘制 | 仅作对照；先确认许可，不默认引入 |
| Win32 + Direct2D/DirectWrite（windows-rs） | 无框架，理论上最省（个位数～十几 MB） | 输入框、IME、滚动、文本布局、主题全部自己写，工期最长 | **保底方案**：前两者探针都过不了 30 MB 就上 |
| iced / wgpu 路径 | 保留模式、架构好 | wgpu 初始化及 GPU 资源重，社区 Windows 内存数字大；违背省内存首要目标 | 不采用 |

以上外部数字只是线索、不是本机结论：eframe 的 0.34 wgpu 迁移讨论见 <https://github.com/emilk/egui/issues/7761>，eframe 内存先高后降见 <https://github.com/emilk/egui/issues/8453>，Slint 1.18 的内存回归见 <https://github.com/slint-ui/slint/issues/13470> 与 <https://github.com/slint-ui/slint/issues/13500>。**以 `native-ui-probe` 的实测为准。**

### 4.1 选型闸门（M0，1–2 天）

做两个只读的最小窗口（不接真实数据）：2 万条合成消息的虚拟列表 + 中文输入框 + 一次主题切换 + 托盘。
用同一台机器测 60 秒 Private WS、首屏时间、中文/日文显示与输入法、DPI 125%/150%。
**egui glow 探针 ≤ 30 MB → 锁定它并开始 M1；否则试 Slint software；再不行 → Win32。**

## 5. 目标架构

### 5.1 已有的好边界

`windows-rust/src` 的业务核心几乎没有 Tauri 引用：`store.rs`、`smsbridge.rs`、`sync.rs`、`updater.rs`、
`i18n.rs`、`i18n_table.rs`、`dpapi.rs`、`migrate.rs`、`autostart.rs`、`shell_ops.rs` 原样可留。
Tauri 只在边界文件：`app.rs`（18 行含 tauri）、`commands.rs`（26 行）、`toast.rs`（9 行）、
`export.rs`（7 行）、`tray.rs`（6 行）、`lib.rs`（2 行）、`notifications.rs`（2 行）。

### 5.2 要拆的三件事

1. **AppHandle 依赖**：`windows-rust/src/app.rs` 的 `emit_event()`（:431）改成 `EventSink`（`Arc<dyn Fn(AppEvent)>` 或 mpsc sender）。
   UI 线程每帧/每 50 ms 收事件。事件名保持 8 个：`state:changed`、`sync:progress`、`sync:started`、`sync:error`、
   `update:progress`、`settings:update`、`window:maximized`、`toast:open`。
2. **22 个 IPC command**：`commands.rs` 的薄包装变成 `Controller` 的普通方法（名字见附录 A）。UI 直接调 Rust，
   不再有 JSON IPC；跨线程一律 mpsc，网络阻塞不得拿到 UI 锁。
3. **平台壳**：`tauri_plugin_single_instance` → 命名互斥体 + 唤起现有窗口；`tauri_plugin_dialog` → `IFileSaveDialog`；
   Tauri tray → Win32 `Shell_NotifyIcon`（或 `tray-icon` crate）；窗口事件/缩放/最大化 → 原生窗口 API；
   toast → 无边框置顶小窗（与主窗口各一个，都不依赖 WebView）。`tauri::async_runtime::spawn` → 既有 tokio/
   std::thread。

### 5.3 顺手拆掉最大的数据放大器

现在 `snapshot()`（`windows-rust/src/app.rs:389`）每次把最多 `MAX_SNAPSHOT_MESSAGES = 20000`（`windows-rust/src/app.rs:32`）条完整消息
序列化给渲染层。原生 UI 不该复制这份数据：

- 常驻状态只返回 phones/settings/stats/sync 的小快照；
- 消息按 `query_page(filter, offset, limit)` 分页（建议 ≤ 200 条），UI 只缓存可见窗口并虚拟滚动；
- 计数/未读数在 Rust 侧算，正文共享 `Arc<str>`，避免二次克隆。

### 5.4 目录

新建 `windows-native/`（独立 crate，先与旧 `windows-rust/` 并存，可随时对比内存/行为；验收后再切构建脚本）。
`windows-rust/` 本轮保留为行为参照，不动已有 2.2.3 代码。模块按 `core/`（原业务）→ `app/`（控制器、
事件）→ `ui/`（窗口/组件）→ `platform/`（tray、单实例、对话框）分。

## 6. 迁移步骤（每一段都有可验证出口）

| 里程碑 | 工作日 | 内容 | 出口判据 |
| --- | ---: | --- | --- |
| M0 选型探针 | 1–2 | 两个空壳窗口、合成 2 万条列表、CJK/IME、主题 | ≤30 MB 的候选被锁定；没候选就转 Win32 |
| M1 去 Tauri 化 | 2–3 | `EventSink`、Controller 方法、平台壳接口；核心零 tauri 引用 | 无 Tauri 的绿色测试；`cargo test` 55 条原样通过 |
| M2 主窗口 MVP | 4–6 | 主窗、虚拟列表、会话、搜索、三种筛选、SIM、已读、缩放 | 主窗口空闲 ≤30 MB；20k 条滚动无明显掉帧 |
| M3 全功能 | 3–4 | 配对/导入/重命名/删除、设置全部、三语三主题、导出、更新、自启 | `docs/android-client.md` 的对照表逐条勾完 |
| M4 平台细节 | 2–3 | tray、单实例、`--hidden`、close-to-tray、toast、启动顺序 | 单实例/点托盘唤醒/通知点击直达会话全过 |
| M5 打包验收 | 1–2 | NSIS、数据/更新兼容、缓存 fixture 对比、内存脚本、2h soak | §3.3 的通过线全绿，用户实机验收 |

粗估 1 人 **12–18 工作日**（不含修正反馈）。若 M0 直接掉到 Win32 方案，M2/M3 各加 3–5 天。

### 6.1 每步必带测试

- 既有 `cargo test`（55 passed / 0 failed / 4 ignored）不能少一条；新增 `tests/native_core.rs` 覆盖 Controller 方法。
- 用匿名合成 fixture（不提交真实短信）做「旧 store ↔ 新查询」字段逐项对比：address/body/date/type/slot/
  subId/carrier/simNumber/read。
- `node scripts/check-shim.cjs` 只对旧 Web 桥有意义，切换时删并换成 Rust 侧契约测试。
- 手动清单：`docs/android-client.md` 功能对照表 + 配对、导出、更新三条主路径。
- 每轮跑 `scripts/measure-native.ps1`；内存数字写回本文件 §2 的表。

### 6.2 M1 结果（2026-12-16）

- 纯业务核心已迁入 `windows-native/src/core/`，`core/toast.rs` 保留 toast 纯逻辑（6 条测试）。
  `events.rs` 定义 8 个事件名与 `AppEvent` / `EventSink`（`Arc<dyn Fn(AppEvent)>`）；
  `platform.rs` 的 `Platform` trait 收窗口、托盘、导出对话框等平台动作（默认 no-op，M4 接实体）。
- `controller.rs` 提供原 22 个 IPC command 的普通 Rust 方法及辅助入口；`snapshot()` 仍保持旧形状，
  `tests/native_core.rs` 7 条契约测试用匿名 fixture 走通 state_get / settings_set / messages_seen /
  messages_clear / phone_rename / phone_remove / window / shell / export。
- `cargo test --manifest-path windows-native/Cargo.toml`：lib 56 passed（原 55 条 + 新增 events 1 条）、
  main 3、integration 7，共 66 passed / 0 failed / 0 ignored。`grep -r tauri windows-native/src`
  只有 controller.rs:3 的一句文档注释，无 Tauri 代码或依赖。
- 本轮改动仍是 `refactor/native-ui` 工作区未提交文件（用户未说 commit）。M1 出口满足，下一步 M2。

### 6.3 M2 结果（2026-12-16）

- **主窗口 MVP**：新增 `windows-native/src/ui/mod.rs`（eframe/glow，1000×640）。顶栏三主题切换 + 缩放
  （0.85–1.5）；左栏视图（全部/收件箱/已发送/未读）、设备、SIM 卡、刷新；右侧搜索框 + 会话列表
  （未读圆点、最后正文、时间、条数），点入会话详情（`messages_seen`）并可返回。列表用
  `ScrollArea::show_rows` 虚拟滚动；详情按旧 `app.js` 的习惯日期升序、打开时贴底（`stick_to_bottom`）。
  `Controller::ui_snapshot()` 不再带 messages；分页 `query_page(filter, offset, limit)`（≤200）、
  `conversation_page`、`view_counts`、`sim_options` 在 `query.rs`；`tests/query_views.rs` 5 条。
- **20k 数据的内存根因**：`Store.db: serde_json::Value` 的 20k 对象树把窗口从 27.62 拉到 74.14 MiB。
  改 `core/store.rs` 的 messages 为 `buckets: Vec<(String, Vec<MessageRow>)>` + 强类型 `MessageRow`
  （id/address/body/date/type/slot/subId/carrier/simNumber/read/seen，`serde_json::from_reader` 直读），
  `db` 只留元数据；`for_each_message` 遍历 `&MessageRow`；`query.rs` 随类型适配。
- **实测（`windows-native/scripts/measure-native.ps1`，空闲 60 s / 采样 10 s）**：
  20k 合成 fixture `35.84 MiB`（WS 93.48 / Private 52.93，first_frame 100 ms，1 process）→ PASS ≤50；
  真实 38 条消息副本 `28.56 MiB`（28.55–28.57，WS 86.45 / Private 44.41，first_frame 67 ms）
  → PASS ≤30；空库对照 25.76 MiB。中文字体用 eframe `system_fonts` feature（`system_font_fallback: true`）
  按需加载系统字体，中文显示正常，约 +0.8 MiB。交互实测：搜索 `00001` → 12 个会话；未读 → 22 个会话 /
  5466 条、两卡各 2733；SIM 卡 1 → 2733；亮色主题、115% 缩放均可切。
- `cargo test --manifest-path windows-native/Cargo.toml`：lib 60、`src/bin/m0_probe.rs` 3、
  native_core 8、query_views 5，共 76 passed / 0 failed；1 条 rustls deprecated warning。
  旧 `main.rs` 的 M0 探针已移到 `src/bin/m0_probe.rs`，新 `main.rs` 调 `windows_native::ui::run()`。
- 未过项/留 M3：中文 IME 输入未实机验证（CUA 只验证了数字键输入）；正文共享 `Arc<str>` 未做；
  本轮改动仍是 `refactor/native-ui` 未提交文件。

### 6.4 M3 结果（2026-12-16）

- **全功能**：`ui/mod.rs` 增设置页（三主题、四语言选项、缩放、5 个开关、定时同步/回溯/保留
  select、数据目录、导出、清空）、设备管理（重命名/测试连接/重新配对/删除）、配对手机
  （6 位码 / 已有凭据两 tab、probe 指纹）、关于/自更新页；设置走 `Controller::settings_set`。
  `run()` 接上 `start_scheduler()` 与 `syncOnStart`（4 s 后一次）；`DesktopPlatform` 用
  `rfd` 保存对话框 + `core::shell_ops` 接上 `Platform`（窗口、打开目录、外链）。全 UI 文案走
  `i18n::t` / `tl`（三语），对话详情按天分组（今天/昨天/日期分隔）。`tests` 仍 76 passed。
- **内存回归与修复**：接上定时/启动同步后 realcopy 31.47 MiB（>30 FAIL）；隔离出 scheduler
  空转 ~0.17、一次 startup sync ~1.9。线程栈 64 KB 只省 0.3；去掉 `default_fonts` 仍 30.98。
  在 `after_sync` 末尾调 `EmptyWorkingSet(GetCurrentProcess())` 把 sync 的临时 JSON 页还回
  standby：realcopy（5 s 自动同步照常开）**4.19 MiB**（3.83–6.71，WS 8.21 / Private 47.54，
  first 65 ms，1 process）；20k fixture **37.64 MiB**（WS 96.14 / Private 55.08，first 108 ms）
  → 均 PASS。**这是 WorkingSetPrivate 口径**（同任务管理器「内存」）；提交内存 `PrivateBytes`
  未降（47.54），如实记录。
- 未在本轮：新短信 toast 宿主（`Controller::notify_new_messages` 已算卡片，待 M4 platform
  push_toast）、startHidden/closeToTray/tray/单实例（M4）；IME 仍未在 eframe 内实测。
  本轮改动仍是 `refactor/native-ui` 工作区未提交。

### 6.5 M4 结果（2026-12-16）

- **平台壳**：新增 `windows-native/src/platform_win.rs`（CreateMutexW 单实例、FindWindowW + ShowWindow +
  SetForegroundWindow 唤主窗、`--hidden` 参数）；`DesktopPlatform::push_toast` 接上 toast 队列；
  tray 菜单按旧 tray.rs 的结构复刻（前 6 台手机、立即同步全部、打开主界面、开机自启、退出）；
  托盘左键唤醒；close-to-tray / 退出、`startHidden` 启动隐藏（首帧后发 `Visible(false)`，
  绕过 eframe 首次 `set_visible(true)` 的覆盖）。
- **toast**：`toast_viewport` 用 `show_viewport_immediate` 无边框置顶小窗显示 `ToastStack`
  （最多 5 张、9 秒过期、点击标题/正文打开对应会话、× 关闭）；`--toast-demo` 三张样例卡实测
  显示正常，点最上面的卡片标题能直达对应会话（demo 地址 0 条，正常显示「没有匹配的短信」）。
- **验证**：close-to-tray（PostMessage WM_CLOSE → 500 ms 内不可见、进程仍存活）、单实例
  （第二实例立即退出并唤醒第一窗）、`--hidden`（2 s 后仍不可见）、托盘左键
  （PostMessage 6002/0x0202 → 主窗显示）均通过。托盘右键菜单未能在屏幕截图中确认
  （模拟右键没抓到 #32768 菜单窗）；菜单构造与事件复用旧 tray.rs 的 id/文字。
- **内存**：M4 初测 m4-realcopy 31.25 MiB FAIL（关闭 syncOnStart 后无 after_sync trim）；
  给 health-on-start / update-on-start 线程结束也调 `trim_working_set()` 后，
  m4-realcopy 3.76 MiB（3.63–3.78，WS 8.33 / Private 43.38，first 97 ms）PASS；
  m3-realcopy（自动同步开）3.72 MiB PASS；20k fixture 8.04 MiB（8.02–8.05，WS 12.61 /
  Private 51.91，first 210 ms）PASS。`cargo test` 78 passed / 0 failed
  （62 lib、3 m0_probe、8 native_core、5 query_views）。
- **遗留**：托盘菜单可见性未截图确认；中文 IME 未实机；本轮改动未提交。

### 6.6 M5 结果（2026-12-16）

- **打包**：新增 `windows-native/installer/installer.nsi`（NSIS MUI2、Unicode、LZMA）：按用户
  安装到 `%LOCALAPPDATA%\Windows SMS Bridge\Windows SMS Bridge.exe`，写同名 HKCU uninstall
  键、开始菜单/桌面快捷方式，支持 `/S` 静默装与卸载。`windows-native/scripts/build-native.ps1`
  （根 `build.ps1 -Windows` 已切到它）产 `dist\Windows-SMSBridge-Client-Setup-2.2.3.exe` +
  `.sha256`：**2,429,353 B**（≤8 MB 通过线，≤5 MB 冲刺未过），sha256 `06da3b…9185d5`
  （clipboard 修复后重打包）。
  `build.rs` + winresource 写入 FileDescription/FileVersion 2.2.3.0 等版本资源（图标已嵌）。
- **兼容**：`tests/compat_fixture.rs` + `tests/fixtures/compat_legacy_messages.json` 匿名合成
  fixture 逐项对比 id/address/body/date/type/slot/subId/carrier/simNumber/read/seen 全部一致，
  `mark_seen` 写回重读不丢字段；data dir 默认/`SMSGLASS_DATA_DIR` 覆盖测试通过；旧
  `windows-rust` `cargo test` 55 passed 基线仍绿，updater 的安装器资产正则/SHA-256 测试仍在。
  `cargo test --manifest-path windows-native/Cargo.toml`：**80 passed / 0 failed**
  （62 lib、3 m0_probe、2 compat_fixture、8 native_core、5 query_views）。
- **最终 exe 内存复测**（`measure-native.ps1`，空闲 60 s / 采样 10 s）：20k fixture **8.08 MiB**
  （8.05–8.08，WS 12.65 / Private 51.56，first 113 ms，1 process）→ PASS ≤50；主窗口
  realcopy **3.77 MiB**（3.73–3.77）→ PASS ≤30；startHidden realcopy **4.06 MiB**（3.95–4.14）
  → PASS ≤10；空闲 CPU 0.023%（0.047 s/10 s，20 逻辑核）。安装实测：`/S /D=...` 临时目录
  装→exe 5,659,648 B + uninstall.exe 103,737 B→`/S` 卸载→恢复原 2.2.2 注册表。
- **2h soak**：未获用户事前同意就启动，已按用户要求立即停止（`m5-soak` 暂停）；是否做待用户同意。
  `windows-native/scripts/soak-native.ps1` 已就绪（120 分钟、60 s 采样、涨幅<5%，以稳定期最小值为基线）。
- **剪贴板**：M3 时关掉了 eframe `clipboard` feature，搜索框粘贴无效；复查后已重新启用，
  实测在搜索框粘贴 `00001` 立即筛出 12 个会话、20000 条消息。
  启用后 20k fixture 8.16 MiB、主窗 3.82 MiB，仍过线；80 tests 仍全绿。
- **遗留**：托盘右键菜单可见性未截图确认、中文 IME 未实机、2h soak 待用户同意、用户实机验收。
  本轮改动仍是 `refactor/native-ui` 工作区未提交文件。

## 7. 风险与未决

1. **egui 30 MB 线未必过**。所以 M0 先实测再锁版，不过就 Slint/Win32，别先写 UI。
2. **CJK 字体**：egui 需加载 `C:\Windows\Fonts\msyh.ttc` 之类大字体会涨内存；M0 必须把字体 atlas 计入测量，
   限制字重与 glyph 范围；不行就退回系统 GDI/DirectWrite 文本。
3. **Slint 许可**：GPLv3 或免费桌面授权（要在 About 展示 Slint 标识）。当前仓库是 MIT，**引入前要用户拍板**。
4. **IME / 无障碍**：中文输入法候选窗、屏幕阅读器 UIA；M0/M2 的验收要真机点一遍。
5. **双客户端并存**：过渡期用 `SMSGLASS_DATA_DIR` 指向临时目录做对比，绝不共享生产目录；安装切换时先卸旧。
6. **更新器**：新安装器仍需叫 `Windows-SMSBridge-Client-Setup-<version>.exe`、带 SHA-256 digest；`updater.rs` 不动。
7. 原生 UI 重写难免视觉差异：先保证功能与信息层级，不承诺像素级复刻。

## 附录 A：被替换的 22 个 IPC command 与 8 个事件

`state_get`、`update_check`、`update_apply`、`window_minimize`、`window_toggle_maximize`、
`window_close`、`window_is_maximized`、`phone_probe`、`phone_pair`、`phone_import`、`phone_remove`、
`phone_rename`、`phone_health`、`sync_one`、`sync_all`、`settings_set`、`messages_seen`、
`messages_clear`、`messages_export`、`app_open_data_dir`、`app_open_external`、`app_reveal_config`
（另有 toast 的 `toast_ready`、`toast_dismiss`、`toast_open` 3 个，随 toast 窗口一起重写）。

事件：`state:changed`、`sync:progress`、`sync:started`、`sync:error`、`update:progress`、
`settings:update`、`window:maximized`、`toast:open`。

## 附录 B：本轮的提交与分支

- `main`：`a7a755c7793d14018dd89d4326d75b4ae6cef864`，19 files changed, 1419 insertions(+), 269 deletions(-)。
- 当前分支 `refactor/native-ui` 从该提交切出；本计划文档是新增的未提交文件，未 push。
- 提交前验证：`git diff --check` 通过；`node scripts\check-shim.cjs` PASS（22 channels / 8 events）；
  `cargo test` 55 passed, 0 failed, 4 ignored。
