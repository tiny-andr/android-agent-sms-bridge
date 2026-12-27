# 安卓「查短信」客户端（android/client）

把一台手机变成**只读**的短信查看终端：短信库留在跑 SMS Bridge 服务端的那台手机上，这个 APK 装在**另一台**手机上，通过固定证书的 HTTPS + HMAC 签名读取。

## 1. 三个部件怎么分工

| 目录 | 是什么 | 装在哪 |
|---|---|---|
| `android/app` | 短信桥**服务端**：读本机短信库，开 `https://<ip>:8787` 的 HTTPS API（[API.md](../API.md)） | 有短信的那台手机 |
| `android/client` | 本文档说的**查短信客户端**：只读、缓存、展示 | 另一台手机 |
| `windows-native` | Windows 桌面客户端（原生 Rust/egui），现行版本 | Windows |

本 APK 的 `applicationId` 是 `com.tinyandr.smsbridge.client`（debug 版加 `.debug`），和服务端 App 是两个独立应用，可以同机安装、互不影响。

**它不申请 `READ_SMS` / 通讯录权限**，也不碰本机短信库：只发 HTTPS 请求，本地只做缓存。

## 2. 与 Windows 客户端的功能对照

| 功能 | Windows 客户端 | 本 APK | 差异与原因 |
|---|---|---|---|
| 6 位码配对 + 证书指纹核对 | ✔ | ✔ | 一致；都是「先 probe 指纹，比对后才发送配对码」 |
| 导入已有凭据（client_id/token） | ✔ | ✔ | 一致 |
| 多手机、「全部设备」聚合 | ✔ | ✔ | 一致；列表按号码聚合会话 |
| 重命名 / 检查连接 / 删除设备 | ✔ | ✔ | 一致；设备名是**服务端手机**的备注（配对后默认填服务端机型） |
| 会话列表、未读数、按天分组的会话页 | ✔ | ✔ | 一致 |
| 搜索（号码或正文）、收件箱/已发送/未读筛选 | ✔ | ✔ | 一致 |
| SIM 卡槽筛选、运营商/卡号标签 | ✔ | ✔ | 一致；号码缺失时回退「卡1/卡2」 |
| 手动同步单台 / 全部 | ✔ | ✔ | 一致 |
| 定时同步 | ✔（`syncIntervalMin`，默认 15） | ✔ | **WorkManager 硬下限 15 分钟**，Doze 下还会再延后；选项为 关闭/15/30/60 |
| 新短信通知 | ✔ 桌面通知 | ✔ 通知渠道 `new_sms` | Android 需要 `POST_NOTIFICATIONS` 运行时权限：首次启动（开关默认开）或首次打开开关时申请一次 |
| 本地保留天数 / 清空缓存 | ✔ | ✔ | 一致（永久/30/90/365 天） |
| CSV 导出 | ✔（保存对话框） | ✔（系统「保存到」对话框） | 列、BOM、CRLF、公式注入防护一致 |
| 三套主题（深色玻璃 / 冷白 / 米白纸感） | ✔ | ✔ | 一致，切换立即生效 |
| 三语言（自动/简体中文/English/日本語） | ✔ | ✔ | 一致 |
| 开机自启 | ✔（`autoStart`） | ✘ 无设置项 | **不需要**：WorkManager 定时任务本身跨重启保留，重启后按原间隔继续 |
| 启动最小化到托盘 / 关闭到托盘 / 窗口控制 | ✔（`startHidden`、`closeToTray`） | ✘ | 安卓没有托盘概念；后台靠通知 + WorkManager |
| 界面缩放 | ✔（`uiScale` 0.85–1.5） | ✘ | 跟随系统「字体大小 / 显示大小」，不另造一套缩放 |
| 自更新 | ✔（内置检查 + 下载安装） | ✘ | 手动装新 APK；同签名可原地升级，数据保留 |
| OTP 模式 / 事件流 / 统计接口 | ✘ | ✘ | 那是给 Agent 用的接口，两个客户端都不暴露 |

## 3. 安全模型

1. **TOFU 证书固定**：首次「测试连接」抓取服务器叶子证书，算 SHA-256 显示给用户；用户与手机配对页上的指纹比对后，配对流程只在指纹完全一致时才发送 6 位码。之后每次请求都用这张证书校验（自定义 `X509TrustManager` 比较 DER 的 SHA-256），主机名验证让位于指纹固定 —— 局域网 IP 没有 CA 可签，指纹就是信任根。
2. **请求签名**：`X-Client-Id / X-Timestamp / X-Nonce / X-Signature`，签名内容 `METHOD\nPATH\nRAW_QUERY\nTIMESTAMP\nNONCE` 的 HMAC-SHA256。签名覆盖**原始 query 串**（参数顺序、编码都算），所以查询串编码错一个字符就会被 401 拒绝。时间窗 ±5 分钟，nonce 一次性。
3. **token 存储**：服务端签发的 token 用 Android Keystore 的 AES-256-GCM 加密后才落库（等价于 Windows 客户端的 DPAPI），解不开就当作凭据失效、引导重新配对。
4. **只读**：不调用任何写接口，不发短信；本地点「已读」只改本地 `seen` 标记，绝不回写手机。
5. **只走 HTTPS**：`android:usesCleartextTraffic="false"`，明文 HTTP 在系统层就被拒。

## 4. 配对步骤

1. **服务端手机**：打开 SMS Bridge → **启用服务** → **配对管理** → 记下 6 位配对码（5 分钟有效、一次性）和页面上的证书指纹。
2. **查短信手机**：打开 App → **配对服务端** → 「服务端地址」填 `<服务端手机IP>:8787`（前面的 `https://` 已固定显示）→ 点**测试连接**，核对显示的指纹与手机页面上的一致 → 填 6 位码 → **配对并同步**。
3. 常见失败：配对码错误/过期（重新生成）、证书变了（手机重装过 App，需重新配对）、超时（两台手机不在同一 Wi-Fi / 服务未启动）、连不上（IP 或端口不对）。
4. 配对成功后自动做一次全量同步；之后每次启动按需增量同步。

名字的归属：配对页填的「短信桥手机服务端名称」只存在本机（顶部设备芯片上显示的那个名字），不会发给服务端；
服务端「配对管理」里这个客户端显示的是它自己的机型（如 `OPPO PKB110`），和 Windows 客户端用电脑名一个道理。
重新配对沿用原备注，服务端侧会生成一个新的客户端条目，旧条目可在服务端删掉。

## 5. 构建

```powershell
# debug（applicationId 带 .debug，可和服务端 App 同机安装）
gradle -p android :client:assembleDebug --no-daemon

# 产物
android\client\build\outputs\apk\debug\client-debug.apk

# release 复用仓库签名（android/tools/gen_signing.py 生成 keystore/release.p12）
gradle -p android :client:assembleRelease --no-daemon

# 或者用仓库根目录的打包脚本，直接落到 dist\
.\build.ps1 -Reader          # -> dist\SMSBridge-Client-v2.2.6-android-universal.apk
```

Android 版本号跟随仓库大版本（当前 `2.2.6`，reader `versionCode = 226`，服务端 `versionCode = 13`）；Windows 客户端当前同为 `2.2.6`。三个产物同一 Release 发布，共享 `latest.json`（各条目带自己的版本号），文件名统一为 `<产品名称>-v<版本号>-<平台>-<架构>.<扩展名>`：

| 产物 | 说明 |
|---|---|
| `SMSBridge-Server-v2.2.6-android-universal.apk` | 服务端 App |
| `SMSBridge-Client-v2.2.6-android-universal.apk` | 本文档说的查短信客户端 |
| `Windows-SMSBridge-Client-Setup-v2.2.6-win-x64.exe` | Windows 客户端 |

两个 APK 都不含 `lib/` 原生 ABI 库，属于对所有 Android 设备通用的纯 Java/Kotlin 包，因此架构标签是 `android-universal`。产品名、平台、架构只在 `android/release-identity.json` 定义：Gradle 将它编进 updater 的 `BuildConfig`，`scripts/release-artifacts.ps1` 为打包和 `latest.json` 派生同一文件名；应用内更新按清单条目版本精确匹配完整文件名，不再接受旧式 `-Android-<版本>` 前缀。

## 6. 验证（测试）

### 6.1 单元 + 集成测试

```powershell
gradle -p H:\Project\hermes-android-sms\android :client:testDebugUnitTest --no-daemon
```

测试全部跑在 JVM 上（`src/test/`），不需要真机：

> 当前结果：**14 个测试类 / 124 个用例 / 0 失败**（约 1.5 秒）。其中本目录的集成测试 29 个
> （`FakeBridgeServerSelfTest` 8、`ApiIntegrationTest` 10、`TlsPinningIntegrationTest` 5、`SyncEngineIntegrationTest` 6）。

- `harness/FakeBridgeServer`：进程内 TLS 服务器（`SSLServerSocket` + 手写 HTTP/1.1，不依赖 `com.sun.net.httpserver`——安卓单测编译类路径里没有 `jdk.httpserver` 模块），用真实的自签证书起服务，**真的**校验 HMAC 签名、±5 分钟时间窗、nonce 重放，实现 `/v1/health`、`/v1/pair`、`/v1/sms`（分页）、`/v1/whoami`、`/v1/revoke-self`，并记录每个请求供断言。
- `harness/FakeBridgeServerSelfTest`：先证明假服务器不是橡皮章（未签名 401、重放 nonce 401、过期时间戳 401、篡改签名 401）。
- `net/ApiIntegrationTest`：probe 指纹/pretty 格式/health 解析、配对成功与错误码、中文正文与 `slot/sub_id/carrier/sim_number` 解析、中文搜索词的编码与签名、whoami、错 token 与 revoke 后的 401。
- `net/TlsPinningIntegrationTest`：服务器换成另一张证书时 —— probe 如实报告新指纹、配对在发送 6 位码**之前**就失败（假服务器收到 0 个请求）、已固定旧指纹的 health/sms 报 `code=tls` 且提示可读。
- `sync/SyncEngineIntegrationTest`：全量同步按 `days=pullDays` 分页拉完 450 条（offset 0/200/400）、增量同步只发 `since_id`、重复全量同步记为「更新」、401 时缓存与游标不动。

### 6.2 测试证书夹具（已提交，一般不用重跑）

两张自签证书放在 `android/client/src/test/resources/`，用 JDK 自带的 keytool 生成（密码都是 `testpass`，别名 `server`）：

```powershell
& C:\Java\jdk-21\bin\keytool.exe -genkeypair -alias server -keyalg RSA -keysize 2048 `
    -validity 3650 -dname "CN=test-server" -ext "SAN=IP:127.0.0.1" -ext "EKU=serverAuth" `
    -storetype PKCS12 -storepass testpass -keypass testpass `
    -keystore android\client\src\test\resources\test-server.p12

& C:\Java\jdk-21\bin\keytool.exe -genkeypair -alias server -keyalg RSA -keysize 2048 `
    -validity 3650 -dname "CN=test-server-alt" -ext "SAN=IP:127.0.0.1" -ext "EKU=serverAuth" `
    -storetype PKCS12 -storepass testpass -keypass testpass `
    -keystore android\client\src\test\resources\test-server-alt.p12
```

指纹（SHA-256，小写 hex，写在 `CertFixtures.kt` 里，重生成证书必须同步改）：

| 文件 | SHA-256 |
|---|---|
| `test-server.p12` | `23e2637fe9acf3c2c12886fec7953eb366bd554a61debe0205d49a8d383dd4d3` |
| `test-server-alt.p12` | `28968ee37b50d5181dcc651e692a971f98f81c4a4c14cd3fb2c3dcda743f3d2b` |

### 6.3 APK 产物校验

```powershell
$apk = "android\client\build\outputs\apk\debug\client-debug.apk"
$buildTools = "C:\Android\Sdk\build-tools\36.0.0"

# 包名 / 版本 / 权限
& "$buildTools\aapt2.exe" dump badging $apk | Select-String "package:|uses-permission"

# 明文流量开关（应为 false）
& "$buildTools\aapt2.exe" dump xmltree --file AndroidManifest.xml $apk |
    Select-String "usesCleartextTraffic"
```

期望：包名 `com.tinyandr.smsbridge.client.debug`；清单里**没有** SMS / CONTACTS 相关权限；`usesCleartextTraffic=false`。本 App 自己只声明 `INTERNET`、`ACCESS_NETWORK_STATE`、`POST_NOTIFICATIONS`（合并后的最终列表见下）。

实测（2026-12，`aapt2 dump badging` / `dump xmltree`）：

```
package: name='com.tinyandr.smsbridge.client.debug' versionCode='1' versionName='1.0.0-debug'
minSdkVersion:'26'  targetSdkVersion:'36'
uses-permission: INTERNET / ACCESS_NETWORK_STATE / POST_NOTIFICATIONS
uses-permission: WAKE_LOCK / RECEIVE_BOOT_COMPLETED / FOREGROUND_SERVICE   ← androidx.work 合并进来的
uses-permission: com.tinyandr.smsbridge.client.debug.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION  ← AGP 自动生成
usesCleartextTraffic=false   allowBackup=false
```

前三项是本 App 自己声明的；`WAKE_LOCK` / `RECEIVE_BOOT_COMPLETED` / `FOREGROUND_SERVICE` 由 WorkManager 的清单合并带入（`RECEIVE_BOOT_COMPLETED` 正是「重启后自动恢复定时同步」的来源），**没有** `READ_SMS` / `READ_CONTACTS`。

## 7. 已知限制

- 定时同步最小间隔 15 分钟（WorkManager 限制），Doze 下可能更晚；要「立刻刷新」用手动同步。
- 服务端手机被厂商 ROM 冻结 / 省电模式杀掉时同步会失败，界面显示可读错误，恢复后手动或等下一轮重试。
- 手机开着「验证码安全保护」时，服务端对所有第三方读取者返回空（`verification_code_blocked=true`），客户端会提示去手机设置关闭。
- 单次同步最多 20 页 × 200 条；首次全量按「每次回溯」天数拉取。
- 没有自更新，升级要重装 APK。
- 只读：不能回复短信。
- 需要两台手机在同一局域网（跨网络请走 Tailscale / WireGuard 之类隧道）。
