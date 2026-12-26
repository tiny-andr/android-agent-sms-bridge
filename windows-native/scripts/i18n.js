/**
 * Translation dictionaries for the native Windows client (tray, dialogs,
 * notifications, CSV export and painted UI labels).
 *
 * The key is the Chinese sentence used in the code, so a missing translation is
 * visible instead of silently empty. `{name}` style placeholders are filled by
 * the second argument of t().
 *
 * This file is the source of truth: edit it, then run
 * `node scripts/gen-rust-i18n.cjs` from windows-native/ to regenerate
 * `src/core/i18n_table.rs`.
 */
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.I18N = factory();
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  const EN = {
    /* ── time & numbers ─────────────────────────────────────────────── */
    '昨天': 'Yesterday',
    '今天': 'Today',
    '{m} 月 {d} 日': '{m}/{d}',
    '{y} 年 {m} 月 {d} 日': '{y}/{m}/{d}',
    '刚刚': 'just now',
    '{n} 分钟前': '{n} min ago',
    '{n} 小时前': '{n} h ago',
    '{n} 天前': '{n} d ago',
    '从未同步': 'Never synced',
    '刚刚同步': 'Synced just now',
    '{n} 分钟前同步': 'Synced {n} min ago',
    '{n} 小时前同步': 'Synced {n} h ago',
    '{n} 天前同步': 'Synced {n} d ago',
    '未知号码': 'Unknown number',
    '更新到 {v}': 'Update to {v}',
    '发现新版本 {v}': 'Version {v} is available',
    '已是最新版本': 'You are on the latest version',
    '检查更新失败：{msg}': 'Update check failed: {msg}',
    '正在下载更新…': 'Downloading update…',
    '更新失败：{msg}': 'Update failed: {msg}',
    '更新已下载，正在安装并重启…': 'Update downloaded — installing and restarting…',
    '重试更新': 'Retry update',
    '没有可用的更新': 'No update is available',
    '正在检查更新，请稍候': 'Checking for updates — please wait',
    '无法开始检查更新：{msg}': 'Could not start the update check: {msg}',
    '无法开始下载更新：{msg}': 'Could not start the update download: {msg}',
    '无法启动安装程序：{msg}': 'Could not start the installer: {msg}',
    '应用正在退出，已停止接受新任务': 'The app is exiting and no longer accepts new work',
    '更新已取消': 'The update was cancelled',
    '更新到 {v} 会先下载安装包，然后静默安装并重启本程序。继续？':
      'Updating to {v} downloads the installer, installs it silently and restarts this app. Continue?',
    '验证码保护已开启': 'Verification protection is on',
    '验证码短信被系统隐藏，同步会漏掉它们': 'the system hides OTP messages, so sync misses them',
    '全部卡': 'All SIMs',
    '卡{n}': 'SIM {n}',
    '卡{n} · {tail}': 'SIM {n} · {tail}',
    '尾号 {tail}': 'ending {tail}',
    '{n} 张卡': '{n} SIMs',

    /* ── window chrome ──────────────────────────────────────────────── */
    'Windows SMS Bridge · 短信桥': 'Windows SMS Bridge',
    '短信桥': 'SMS Bridge',
    '设备': 'Devices',
    '设备管理': 'Device management',
    '同步': 'Sync',
    '同步中': 'Syncing',
    '同步中…': 'Syncing…',
    '手机': 'Phone',
    '配对手机': 'Pair phone',
    '视图': 'Views',
    '当前设备': 'Current device',
    '设置': 'Settings',
    '关于': 'About',
    '尚未同步': 'Not synced yet',
    '搜索号码或内容': 'Search number or text',
    '选择一条会话': 'Select a conversation',
    '左侧是手机里的短信，右侧会显示完整对话。':
      'Messages from the phone are on the left, the full thread on the right.',
    '所有内容只保存在这台电脑本地。': 'Everything stays on this computer.',
    '关闭': 'Close',
    '最小化': 'Minimise',
    '最大化': 'Maximise',
    '关闭到托盘': 'Close to tray',
    '配对新手机': 'Pair a new phone',
    '切换主题': 'Switch theme',
    '切换深浅主题': 'Switch light/dark theme',
    '切换到米白主题': 'Switch to the paper theme',
    '切换到冷白主题': 'Switch to the cool-white theme',
    '切换到深色主题': 'Switch to the dark theme',
    '缩小 5%': 'Zoom out 5%',
    '放大 5%': 'Zoom in 5%',
    '开始配对': 'Start pairing',
    '稍后再说': 'Later',
    '欢迎使用 Windows SMS Bridge': 'Welcome to Windows SMS Bridge',
    '可从已有的 .smsbridge.json 复制 base_url / client_id / token，凭据会用 Windows DPAPI 加密后保存在本机。':
      'You can copy base_url / client_id / token from an existing .smsbridge.json; the credentials are encrypted with Windows DPAPI and stored on this machine.',
    '启动失败：{msg}': 'Failed to start: {msg}',
    '把这台电脑和手机连起来，短信会自动同步到本地。':
      'Connect this computer to your phone — messages sync here automatically.',
    '支持同时配对多台手机。': 'You can pair several phones at the same time.',
    '手机安装 {app}，点「启用服务」并授予短信权限':
      'Install {app} on the phone, tap “Enable service” and grant SMS permission',
    '短信桥 (SmsBridge)': 'SMS Bridge (SmsBridge)',
    '确保电脑与手机在 {wifi}，记下手机上显示的 IP':
      'Make sure the PC and the phone are on the {wifi}, then note the IP shown on the phone',
    '同一 Wi-Fi': 'same Wi-Fi',
    '打开手机的 {pair} 页面，把 6 位配对码填进来':
      'Open the {pair} screen on the phone and enter the 6-digit code',
    '配对': 'Pairing',
    '自动': 'Auto',
    '已关闭': 'Off',
    '取消': 'Cancel',
    '确认': 'Confirm',

    /* ── views ──────────────────────────────────────────────────────── */
    '全部短信': 'All messages',
    '收件箱': 'Inbox',
    '已发送': 'Sent',
    '未读': 'Unread',

    /* ── device rail & sidebar ──────────────────────────────────────── */
    '全部设备': 'All devices',
    '{n} 台': '{n} devices',
    '所有已配对手机': 'All paired phones',
    '需重新配对': 'Re-pair needed',
    '未同步': 'Not synced',
    '立即同步这台手机': 'Sync this phone now',
    '还没有配对设备，点右侧「配对手机」开始': 'No paired phone yet — use “Pair phone” on the right',
    '还没有配对设备': 'No paired phone yet',
    '点上方「配对手机」开始': 'Use “Pair phone” above to start',
    '{n} 台手机 · {m} 条短信': '{n} phones · {m} messages',
    '电量 {n}%': 'Battery {n}%',
    '短信': 'Messages',
    '在线': 'Online',
    '本地短信': 'Local messages',
    '上次同步': 'Last sync',
    '自动同步': 'Auto-sync',
    '关闭定时同步': 'Turn auto-sync off',
    '关闭自动同步': 'Off',
    '每 {n} 分钟': 'Every {n} min',
    '每 {n} 秒': 'Every {n} s',
    '{n} 台手机': '{n} phones',

    /* ── conversation list ──────────────────────────────────────────── */
    '没有匹配的短信': 'No matching messages',
    '换个关键词试试': 'Try another keyword',
    '这个视图下还没有短信': 'Nothing in this view yet',
    '还没有同步任何短信': 'No messages synced yet',
    '点上方同步按钮开始': 'Use the sync button above to start',
    '我：': 'Me: ',
    '（空短信）': '(empty message)',
    ' · 已发送': ' · Sent',
    '{n} 条': '{n}',
    '未知机型': 'Unknown model',

    /* ── thread ─────────────────────────────────────────────────────── */
    '每 {n} 分钟自动同步': 'Auto-sync every {n} min',
    '每 {n} 秒自动同步': 'Auto-sync every {n} s',
    '自动同步已关闭': 'Auto-sync off',
    '正在同步…': 'Syncing…',
    '同步「{name}」（Ctrl+R）': 'Sync “{name}” (Ctrl+R)',
    '同步全部设备（Ctrl+R）': 'Sync all devices (Ctrl+R)',
    '立即同步（Ctrl+R）': 'Sync now (Ctrl+R)',
    '复制号码': 'Copy number',
    '复制短信内容': 'Copy message text',
    '复制所选内容': 'Copy selected text',
    '短信内容已复制': 'Message copied',
    '已复制所选内容': 'Selected text copied',
    '右键可复制短信': 'Drag to select text, right-click to copy',
    '导出为 CSV': 'Export as CSV',
    '号码已复制': 'Number copied',
    '{n} 条 · 最后一条 {when}': '{n} messages · last {when}',

    /* ── pairing ────────────────────────────────────────────────────── */
    '在手机上打开短信桥 → 启用服务 → 配对，获取 6 位配对码':
      'On the phone: open SMS Bridge → enable the service → Pairing, then copy the 6-digit code',
    '重新配对': 'Re-pair',
    '为「{name}」换一枚新密钥': 'Issue a new key for “{name}”',
    '这台手机的旧密钥已失效（换证书后会这样）。在手机上重新生成配对码，配对后会沿用现有的短信缓存。':
      'This phone’s key is no longer valid (this happens after a certificate change). Generate a new code on the phone — your cached messages are kept.',
    '配对成功后，这台电脑会获得一枚独立密钥，手机的配对列表里可以看到并随时吊销它。':
      'After pairing, this computer gets its own key. It shows up in the phone’s pairing list and can be revoked there at any time.',
    '手机名称': 'Phone name',
    '仅本机备注，不发给手机': 'Local label only, not sent to the phone',
    '手机端会把这台电脑显示为「{name}」': 'The phone lists this computer as "{name}"',
    '手机地址（IP:端口）': 'Phone address (IP:port)',
    '6 位配对码（5 分钟内有效）': '6-digit code (valid for 5 minutes)',
    '例如：主力机 · 一加': 'e.g. Living room · Pixel',
    '例如：备用机': 'e.g. Backup phone',
    '配对码': 'Pairing code',
    '已有凭据': 'Existing credentials',
    '手机地址': 'Phone address',
    '测试连接': 'Test connection',
    '配对并同步': 'Pair & sync',
    '导入并同步': 'Import & sync',
    '正在连接手机…': 'Connecting to the phone…',
    '连接失败': 'Connection failed',
    '处理中…': 'Working…',
    '请输入手机上显示的 6 位配对码': 'Enter the 6-digit code shown on the phone',
    '正在配对…': 'Pairing…',
    '请填写 client_id 和 token': 'Fill in client_id and token',
    '正在验证凭据…': 'Verifying credentials…',
    '连接成功 · {model} · Android {android} · 电量 {battery}% · 已配对 {clients}':
      'Connected · {model} · Android {android} · battery {battery}% · {clients} paired',
    '证书指纹 {fp}': 'Certificate fingerprint {fp}',
    '已配对「{name}」{fp}，正在拉取短信': 'Paired “{name}”{fp}, fetching messages',
    '，证书 {fp}…': ', cert {fp}…',
    '已导入「{name}」': 'Imported “{name}”',

    /* ── settings ───────────────────────────────────────────────────── */
    '同步节奏、开机启动与本地数据': 'Sync rhythm, startup and local data',
    '外观主题': 'Appearance',
    '深色玻璃 / 冷白玻璃 / 米白纸感': 'Dark glass / cool-white glass / warm paper',
    '深色': 'Dark',
    '冷白': 'Cool white',
    '米白': 'Paper',
    '语言': 'Language',
    '界面语言，切换后立即生效': 'Interface language, applied immediately',
    '界面缩放': 'Display scale',
    '整体放大或缩小界面（文字、间距一起变），觉得字小就调大':
      'Scale the whole interface — text and spacing together. Too small? Turn it up.',
    '开机自动启动': 'Start with Windows',
    '登录 Windows 后静默在托盘运行': 'Runs quietly in the tray after you sign in',
    '启动后最小化': 'Start minimized',
    '不弹出主窗口，只在托盘里待命': 'Stay in the tray instead of opening the window',
    '关闭窗口时最小化到托盘': 'Close to tray',
    '保持后台同步，不退出程序': 'Keep syncing in the background instead of quitting',
    '启动时自动同步': 'Sync on launch',
    '打开程序后立刻拉取一次': 'Fetch once right after the app starts',
    '新短信桌面通知': 'Desktop notifications',
    '新短信到达时在桌面右下角弹出提醒卡片': 'Show a card in the bottom-right corner when new messages arrive',
    '定时同步': 'Auto-sync',
    '后台按间隔自动拉取新短信': 'Pull new messages on a schedule',
    '每次同步回溯': 'History window',
    '从手机读取最近多少天的短信（手机端上限 30 天）':
      'How many days to read (the phone caps it at 30)',
    '本地保留': 'Keep locally',
    '超过期限的本地副本自动清理': 'Delete local copies older than this',
    '每 5 秒': 'Every 5 s',
    '每 10 秒': 'Every 10 s',
    '每 30 秒': 'Every 30 s',
    '每分钟': 'Every minute',
    '每 5 分钟': 'Every 5 min',
    '每 15 分钟': 'Every 15 min',
    '每 30 分钟': 'Every 30 min',
    '每小时': 'Every hour',
    '1 天': '1 day',
    '3 天': '3 days',
    '7 天': '7 days',
    '30 天': '30 days',
    '永久': 'Forever',
    '90 天': '90 days',
    '1 年': '1 year',
    '本地消息 {n} 条 · 数据目录 {dir}': '{n} local messages · data folder {dir}',
    '配对密钥使用 Windows DPAPI 加密存储，仅当前系统账户可解。':
      'Pairing keys are encrypted with Windows DPAPI and only this Windows account can read them.',
    '数据目录': 'Data folder',
    '导出 CSV': 'Export CSV',
    '清空本地缓存': 'Clear local cache',

    /* ── about ──────────────────────────────────────────────────────── */
    '短信桥 · Windows 端客户端': 'SMS Bridge · Windows client',
    '传输方式': 'Transport',
    '局域网内 HTTPS（手机端自签名证书）+ HMAC-SHA256 请求签名。首次配对会把手机证书固定下来（TOFU），之后每次请求都用这张证书校验，正文全程加密；配对弹窗里的指纹可与手机配对页逐段比对。签名另行保证「请求确实来自已配对客户端、内容未被篡改」。跨网络请走 Tailscale / WireGuard。':
      'HTTPS on the LAN (self-signed certificate on the phone) plus HMAC-SHA256 request signing. The first pairing pins that certificate (TOFU) and every later request is verified against it, so message bodies travel encrypted end to end. Compare the fingerprint in the pairing dialog with the one on the phone. Signing separately proves the request came from a paired client and was not modified. For remote access use Tailscale / WireGuard.',
    '本地存储': 'Local storage',
    '短信缓存在本机 userData 目录；配对 token 由 Windows DPAPI 加密，仅当前 Windows 账户可解密；手机证书指纹随设备记录保存。本程序只读，不会向手机写入任何内容。':
      'Messages are cached in this app’s userData folder. The pairing token is encrypted with Windows DPAPI and only this Windows account can decrypt it; the pinned certificate fingerprint is stored with the device. The app is read-only — it never writes to the phone.',

    /* ── toasts & menus ─────────────────────────────────────────────── */
    '已开启开机自启': 'Autostart enabled',
    '已关闭开机自启': 'Autostart disabled',
    '定时同步：每 {n} 分钟': 'Auto-sync: every {n} min',
    '定时同步：每 {n} 秒': 'Auto-sync: every {n} s',
    '已关闭定时同步': 'Auto-sync disabled',
    '已导出 {n} 条到 CSV': 'Exported {n} messages to CSV',
    '已导出 {n} 条': 'Exported {n} messages',
    '本地缓存已清空': 'Local cache cleared',
    '同步失败': 'Sync failed',
    '部分同步成功 · 新增 {a} 条 · {e} 台设备失败':
      'Partly synced · {a} new · {e} device(s) failed',
    '同步完成 · 新增 {n} 条短信': 'Synced · {n} new messages',
    '同步完成 · 没有新短信': 'Synced · nothing new',
    '已切换到深色主题': 'Switched to the dark theme',
    '已切换到米白主题': 'Switched to the paper theme',
    '已切换到冷白主题': 'Switched to the cool-white theme',
    '已复制地址': 'Address copied',
    '已移除': 'Removed',
    '立即同步': 'Sync now',
    '复制地址': 'Copy address',
    '重新配对（换新密钥/证书）': 'Re-pair (new key / certificate)',
    '重命名': 'Rename',
    '给这台手机起个名字': 'Name this phone',
    '删除这台手机': 'Remove this phone',

    /* ── main process ───────────────────────────────────────────────── */
    '打开主界面': 'Open window',
    '立即同步全部': 'Sync all now',
    '开机自启': 'Start with Windows',
    '退出': 'Quit',
    '已配对手机 · {n}': 'Paired phones · {n}',
    '还没有配对任何手机': 'No phone paired yet',
    '先在手机上打开短信桥 App 并启用服务，然后点击右上角「配对手机」。':
      'Open SMS Bridge on the phone, enable the service, then click “Pair phone” at the top right.',
    '正在从 {name} 读取 · 已获取 {n} 条': 'Reading from {name} · {n} fetched',
    ' · 已同步': ' · synced',
    '新短信 · {addr}': 'New message · {addr}',
    '{n} 条新短信': '{n} new messages',
    '配对凭据已失效：右键这台设备选「重新配对（换新密钥/证书）」':
      'Credentials expired — right-click this device and choose “Re-pair (new key / certificate)”',
    '手机不存在': 'Phone not found',
    '这台手机还没有配对凭据，请重新配对': 'This phone has no credentials yet — pair it again',
    '请填写手机地址': 'Enter the phone address',
    '地址格式不正确，例如 https://192.168.1.5:8787': 'Invalid address, e.g. https://192.168.1.5:8787',
    '手机没有提供 TLS 证书': 'The phone did not present a TLS certificate',
    '手机没有响应（超时）。确认同一 Wi-Fi、App 服务已启动、省电模式已关闭':
      'The phone did not respond (timeout). Check the same Wi-Fi, that the service is running, and battery optimisation is off.',
    '手机端的服务不是 HTTPS：请把手机 App 更新到 1.0.1 及以上':
      'The phone is not serving HTTPS — update the Android app to 1.0.1 or newer',
    '连接被拒绝：手机上的短信桥服务可能未启动': 'Connection refused — the bridge service may be stopped',
    '网络不可达：请确认电脑与手机在同一局域网': 'Network unreachable — are both on the same Wi-Fi?',
    '手机端健康检查失败': 'Health check failed',
    '配对失败': 'Pairing failed',
    '配对码错误或已过期（5 分钟有效、一次性）': 'Wrong or expired code (5 minutes, single use)',
    '配对响应缺少凭据': 'Pairing response is missing credentials',
    '请求失败 ({path})': 'Request failed ({path})',
    '手机端返回错误': 'The phone returned an error',
    '连接被重置：手机端可能被系统冻结': 'Connection reset — the phone may have frozen the app',
    '时间': 'Date', '号码': 'Number', '方向': 'Direction', '卡槽': 'Slot',
    '运营商': 'Carrier', '内容': 'Message', '发': 'Out', '收': 'In',
    '按日期筛选': 'Filter by date',
    '全部日期': 'All dates',
    '当天': 'Today',
    '三天内': 'Last 3 days',
    '一周内': 'Last 7 days',
    '一个月内': 'Last 30 days',
    '{range}没有短信': '{range}: no messages',
    '查看全部日期': 'Show all dates',
  };

  const JA = {
    '昨天': '昨日',
    '今天': '今日',
    '{m} 月 {d} 日': '{m}月{d}日',
    '{y} 年 {m} 月 {d} 日': '{y}年{m}月{d}日',
    '刚刚': 'たった今',
    '{n} 分钟前': '{n}分前',
    '{n} 小时前': '{n}時間前',
    '{n} 天前': '{n}日前',
    '从未同步': '未同期',
    '刚刚同步': 'たった今同期しました',
    '{n} 分钟前同步': '{n}分前に同期',
    '{n} 小时前同步': '{n}時間前に同期',
    '{n} 天前同步': '{n}日前に同期',
    '未知号码': '不明な番号',
    '更新到 {v}': '{v} に更新',
    '发现新版本 {v}': '新しいバージョン {v} があります',
    '已是最新版本': '最新バージョンです',
    '检查更新失败：{msg}': '更新の確認に失敗しました：{msg}',
    '正在下载更新…': 'アップデートをダウンロード中…',
    '更新失败：{msg}': '更新に失敗しました：{msg}',
    '更新已下载，正在安装并重启…': 'アップデートをダウンロードしました。インストールして再起動します…',
    '重试更新': '更新を再試行',
    '没有可用的更新': '利用可能なアップデートはありません',
    '正在检查更新，请稍候': 'アップデートを確認中です。しばらくお待ちください',
    '无法开始检查更新：{msg}': 'アップデートの確認を開始できません：{msg}',
    '无法开始下载更新：{msg}': 'アップデートのダウンロードを開始できません：{msg}',
    '无法启动安装程序：{msg}': 'インストーラーを起動できません：{msg}',
    '应用正在退出，已停止接受新任务': 'アプリは終了中のため、新しい処理を受け付けません',
    '更新已取消': 'アップデートはキャンセルされました',
    '更新到 {v} 会先下载安装包，然后静默安装并重启本程序。继续？':
      '{v} に更新します。インストーラーをダウンロードし、サイレントインストール後に再起動します。続行しますか？',
    '验证码保护已开启': '確認コード保護が有効',
    '验证码短信被系统隐藏，同步会漏掉它们': '認証コードSMSはシステムに隠され、同期で取得できません',
    '全部卡': 'すべてのSIM',
    '卡{n}': 'SIM {n}',
    '卡{n} · {tail}': 'SIM {n} · {tail}',
    '尾号 {tail}': '下4桁 {tail}',
    '{n} 张卡': '{n} SIM',

    'Windows SMS Bridge · 短信桥': 'Windows SMS Bridge',
    '短信桥': 'SMS Bridge',
    '设备': '端末',
    '设备管理': '端末管理',
    '同步': '同期',
    '同步中': '同期中',
    '同步中…': '同期中…',
    '手机': 'スマホ',
    '配对手机': '端末をペアリング',
    '视图': 'ビュー',
    '当前设备': '現在の端末',
    '设置': '設定',
    '关于': '概要',
    '尚未同步': '未同期',
    '搜索号码或内容': '番号・本文を検索',
    '选择一条会话': '会話を選択',
    '左侧是手机里的短信，右侧会显示完整对话。':
      '左側が端末のメッセージ、右側が会話全体です。',
    '所有内容只保存在这台电脑本地。': 'データはすべてこの PC 内に保存されます。',
    '关闭': '閉じる',
    '最小化': '最小化',
    '最大化': '最大化',
    '关闭到托盘': 'トレイに閉じる',
    '配对新手机': '新しい端末をペアリング',
    '切换主题': 'テーマを切り替え',
    '切换深浅主题': 'ライト／ダークを切り替え',
    '切换到米白主题': 'ペーパーテーマに切り替え',
    '切换到冷白主题': 'クールホワイトテーマに切り替え',
    '切换到深色主题': 'ダークテーマに切り替え',
    '缩小 5%': '5% 縮小',
    '放大 5%': '5% 拡大',
    '开始配对': 'ペアリングを開始',
    '稍后再说': 'あとで',
    '欢迎使用 Windows SMS Bridge': 'Windows SMS Bridge へようこそ',
    '可从已有的 .smsbridge.json 复制 base_url / client_id / token，凭据会用 Windows DPAPI 加密后保存在本机。':
      '既存の .smsbridge.json から base_url / client_id / token をコピーできます。認証情報は Windows DPAPI で暗号化してこの PC に保存されます。',
    '启动失败：{msg}': '起動に失敗しました: {msg}',
    '把这台电脑和手机连起来，短信会自动同步到本地。':
      'この PC とスマホをつなぐと、メッセージは自動でこの PC に同期されます。',
    '支持同时配对多台手机。': '複数のスマホを同時にペアリングできます。',
    '手机安装 {app}，点「启用服务」并授予短信权限':
      'スマホに {app} をインストールし、「サービスを有効化」を押して SMS 権限を許可',
    '短信桥 (SmsBridge)': 'SMS Bridge (SmsBridge)',
    '确保电脑与手机在 {wifi}，记下手机上显示的 IP':
      'PC とスマホが{wifi}にあることを確認し、スマホに表示される IP を控える',
    '同一 Wi-Fi': '同じ Wi-Fi',
    '打开手机的 {pair} 页面，把 6 位配对码填进来':
      'スマホの{pair}画面を開き、6 桁のコードを入力',
    '配对': 'ペアリング',
    '自动': '自動',
    '已关闭': 'オフ',
    '取消': 'キャンセル',
    '确认': 'OK',

    '全部短信': 'すべて',
    '收件箱': '受信',
    '已发送': '送信済み',
    '未读': '未読',

    '全部设备': 'すべての端末',
    '{n} 台': '{n}台',
    '所有已配对手机': 'ペアリング済みの端末',
    '需重新配对': '再ペアリングが必要',
    '未同步': '未同期',
    '立即同步这台手机': 'この端末を今すぐ同期',
    '还没有配对设备，点右侧「配对手机」开始': 'ペアリング済みの端末がありません — 右の「端末をペアリング」から',
    '还没有配对设备': 'ペアリング済みの端末がありません',
    '点上方「配对手机」开始': '上の「端末をペアリング」から開始',
    '{n} 台手机 · {m} 条短信': '{n}台 · {m}件',
    '电量 {n}%': 'バッテリー {n}%',
    '短信': 'メッセージ',
    '在线': 'オンライン',
    '本地短信': 'ローカル',
    '上次同步': '最終同期',
    '自动同步': '自動同期',
    '关闭定时同步': '自動同期をオフ',
    '关闭自动同步': 'オフ',
    '每 {n} 分钟': '{n}分ごと',
    '每 {n} 秒': '{n}秒ごと',
    '{n} 台手机': '{n}台',

    '没有匹配的短信': '一致するメッセージはありません',
    '换个关键词试试': '別のキーワードをお試しください',
    '这个视图下还没有短信': 'このビューにはまだメッセージがありません',
    '还没有同步任何短信': 'まだメッセージを同期していません',
    '点上方同步按钮开始': '上の同期ボタンから開始してください',
    '我：': '自分: ',
    '（空短信）': '（空のメッセージ）',
    ' · 已发送': ' · 送信済み',
    '{n} 条': '{n}',
    '未知机型': '不明な機種',

    '每 {n} 分钟自动同步': '{n}分ごとに自動同期',
    '每 {n} 秒自动同步': '{n}秒ごとに自動同期',
    '自动同步已关闭': '自動同期はオフ',
    '正在同步…': '同期中…',
    '同步「{name}」（Ctrl+R）': '「{name}」を同期 (Ctrl+R)',
    '同步全部设备（Ctrl+R）': 'すべての端末を同期 (Ctrl+R)',
    '立即同步（Ctrl+R）': '今すぐ同期 (Ctrl+R)',
    '复制号码': '番号をコピー',
    '复制短信内容': 'メッセージをコピー',
    '复制所选内容': '選択したテキストをコピー',
    '短信内容已复制': 'メッセージをコピーしました',
    '已复制所选内容': '選択したテキストをコピーしました',
    '右键可复制短信': 'ドラッグでテキストを選択し、右クリックでコピー',
    '导出为 CSV': 'CSV に書き出す',
    '号码已复制': '番号をコピーしました',
    '{n} 条 · 最后一条 {when}': '{n}件 · 最終 {when}',

    '在手机上打开短信桥 → 启用服务 → 配对，获取 6 位配对码':
      '端末で SMS Bridge を開く → サービスを有効化 → ペアリングで 6 桁のコードを取得',
    '重新配对': '再ペアリング',
    '为「{name}」换一枚新密钥': '「{name}」の鍵を再発行',
    '这台手机的旧密钥已失效（换证书后会这样）。在手机上重新生成配对码，配对后会沿用现有的短信缓存。':
      'この端末の鍵は無効になりました（証明書の変更後に起こります）。端末で新しいコードを発行してください。既存のキャッシュは保持されます。',
    '配对成功后，这台电脑会获得一枚独立密钥，手机的配对列表里可以看到并随时吊销它。':
      'ペアリングすると、この PC 専用の鍵が発行されます。端末のペアリング一覧に表示され、いつでも失効できます。',
    '手机名称': '端末名',
    '仅本机备注，不发给手机': '本機のメモのみ、端末には送信されません',
    '手机端会把这台电脑显示为「{name}」': '端末ではこの PC は「{name}」と表示されます',
    '手机地址（IP:端口）': '端末アドレス (IP:ポート)',
    '6 位配对码（5 分钟内有效）': '6 桁のコード（5 分間有効）',
    '例如：主力机 · 一加': '例: リビング · Pixel',
    '例如：备用机': '例: 予備機',
    '配对码': 'ペアリングコード',
    '已有凭据': '既存の認証情報',
    '手机地址': '端末アドレス',
    '测试连接': '接続テスト',
    '配对并同步': 'ペアリングして同期',
    '导入并同步': '読み込んで同期',
    '正在连接手机…': '端末に接続中…',
    '连接失败': '接続できません',
    '处理中…': '処理中…',
    '请输入手机上显示的 6 位配对码': '端末に表示された 6 桁のコードを入力してください',
    '正在配对…': 'ペアリング中…',
    '请填写 client_id 和 token': 'client_id と token を入力してください',
    '正在验证凭据…': '認証情報を確認中…',
    '连接成功 · {model} · Android {android} · 电量 {battery}% · 已配对 {clients}':
      '接続しました · {model} · Android {android} · バッテリー {battery}% · ペアリング済み {clients}',
    '证书指纹 {fp}': '証明書フィンガープリント {fp}',
    '已配对「{name}」{fp}，正在拉取短信': '「{name}」をペアリングしました{fp}。メッセージを取得中',
    '，证书 {fp}…': '、証明書 {fp}…',
    '已导入「{name}」': '「{name}」を読み込みました',

    '同步节奏、开机启动与本地数据': '同期の間隔、起動オプション、ローカルデータ',
    '外观主题': 'テーマ',
    '深色玻璃 / 冷白玻璃 / 米白纸感': 'ダークガラス / クールホワイト / ペーパー',
    '深色': 'ダーク',
    '冷白': 'クールホワイト',
    '米白': 'ペーパー',
    '语言': '言語',
    '界面语言，切换后立即生效': '表示言語（すぐに反映されます）',
    '界面缩放': '表示倍率',
    '整体放大或缩小界面（文字、间距一起变），觉得字小就调大':
      '画面全体を拡大・縮小します（文字も余白も一緒に）。小さいと感じたら上げてください。',
    '开机自动启动': 'Windows 起動時に開始',
    '登录 Windows 后静默在托盘运行': 'サインイン後はトレイで静かに動作します',
    '启动后最小化': '最小化して起動',
    '不弹出主窗口，只在托盘里待命': 'ウィンドウを開かずトレイに常駐します',
    '关闭窗口时最小化到托盘': '閉じたらトレイへ',
    '保持后台同步，不退出程序': '終了せずバックグラウンドで同期を続けます',
    '启动时自动同步': '起動時に同期',
    '打开程序后立刻拉取一次': '起動直後に一度取得します',
    '新短信桌面通知': 'デスクトップ通知',
    '新短信到达时在桌面右下角弹出提醒卡片': '新着メッセージを右下のカードで通知します',
    '定时同步': '自動同期',
    '后台按间隔自动拉取新短信': '一定間隔で新しいメッセージを取得します',
    '每次同步回溯': '取得する期間',
    '从手机读取最近多少天的短信（手机端上限 30 天）':
      '何日前まで読み込むか（端末側の上限は 30 日）',
    '本地保留': 'ローカル保存',
    '超过期限的本地副本自动清理': 'この期間を超えたローカルコピーを削除します',
    '每 5 秒': '5秒ごと',
    '每 10 秒': '10秒ごと',
    '每 30 秒': '30秒ごと',
    '每分钟': '1分ごと',
    '每 5 分钟': '5分ごと',
    '每 15 分钟': '15分ごと',
    '每 30 分钟': '30分ごと',
    '每小时': '1時間ごと',
    '1 天': '1日',
    '3 天': '3日',
    '7 天': '7日',
    '30 天': '30日',
    '永久': '無期限',
    '90 天': '90日',
    '1 年': '1年',
    '本地消息 {n} 条 · 数据目录 {dir}': 'ローカル {n}件 · データフォルダ {dir}',
    '配对密钥使用 Windows DPAPI 加密存储，仅当前系统账户可解。':
      'ペアリングキーは Windows DPAPI で暗号化され、この Windows アカウントだけが復号できます。',
    '数据目录': 'データフォルダ',
    '导出 CSV': 'CSV 書き出し',
    '清空本地缓存': 'ローカルキャッシュを消去',

    '短信桥 · Windows 端客户端': 'SMS Bridge · Windows クライアント',
    '传输方式': '通信',
    '局域网内 HTTPS（手机端自签名证书）+ HMAC-SHA256 请求签名。首次配对会把手机证书固定下来（TOFU），之后每次请求都用这张证书校验，正文全程加密；配对弹窗里的指纹可与手机配对页逐段比对。签名另行保证「请求确实来自已配对客户端、内容未被篡改」。跨网络请走 Tailscale / WireGuard。':
      'LAN 内は HTTPS（端末の自己署名証明書）+ HMAC-SHA256 署名です。初回ペアリング時に証明書を固定（TOFU）し、以降のリクエストはその証明書で検証されるため、本文は常に暗号化されます。ペアリング画面のフィンガープリントと端末側の表示を比べてください。署名はリクエストがペアリング済みのクライアント由来で改ざんされていないことを別途保証します。外部から使う場合は Tailscale / WireGuard を経由してください。',
    '本地存储': 'ローカル保存',
    '短信缓存在本机 userData 目录；配对 token 由 Windows DPAPI 加密，仅当前 Windows 账户可解密；手机证书指纹随设备记录保存。本程序只读，不会向手机写入任何内容。':
      'メッセージはこのアプリの userData に保存されます。ペアリングトークンは Windows DPAPI で暗号化され、この Windows アカウントだけが復号できます。証明書のフィンガープリントは端末ごとに保存します。本アプリは読み取り専用で、端末には一切書き込みません。',

    '已开启开机自启': '自動起動を有効にしました',
    '已关闭开机自启': '自動起動を無効にしました',
    '定时同步：每 {n} 分钟': '自動同期: {n}分ごと',
    '定时同步：每 {n} 秒': '自動同期: {n}秒ごと',
    '已关闭定时同步': '自動同期をオフにしました',
    '已导出 {n} 条到 CSV': '{n}件を CSV に書き出しました',
    '已导出 {n} 条': '{n}件を書き出しました',
    '本地缓存已清空': 'ローカルキャッシュを消去しました',
    '同步失败': '同期に失敗しました',
    '部分同步成功 · 新增 {a} 条 · {e} 台设备失败':
      '一部のみ同期 · 新着 {a}件 · {e}台が失敗',
    '同步完成 · 新增 {n} 条短信': '同期完了 · 新着 {n}件',
    '同步完成 · 没有新短信': '同期完了 · 新着なし',
    '已切换到深色主题': 'ダークテーマに切り替えました',
    '已切换到米白主题': 'ペーパーテーマに切り替えました',
    '已切换到冷白主题': 'クールホワイトテーマに切り替えました',
    '已复制地址': 'アドレスをコピーしました',
    '已移除': '削除しました',
    '立即同步': '今すぐ同期',
    '复制地址': 'アドレスをコピー',
    '重新配对（换新密钥/证书）': '再ペアリング（鍵・証明書の更新）',
    '重命名': '名前を変更',
    '给这台手机起个名字': 'この端末の名前',
    '删除这台手机': 'この端末を削除',

    '打开主界面': 'ウィンドウを開く',
    '立即同步全部': 'すべて今すぐ同期',
    '开机自启': '自動起動',
    '退出': '終了',
    '已配对手机 · {n}': 'ペアリング済み · {n}',
    '还没有配对任何手机': 'ペアリング済みの端末はありません',
    '先在手机上打开短信桥 App 并启用服务，然后点击右上角「配对手机」。':
      'スマホで SMS Bridge を開いてサービスを有効にし、右上の「端末をペアリング」を押してください。',
    '正在从 {name} 读取 · 已获取 {n} 条': '{name} から読み込み中 · {n}件取得',
    ' · 已同步': ' · 同期済み',
    '新短信 · {addr}': '新着メッセージ · {addr}',
    '{n} 条新短信': '新着 {n}件',
    '配对凭据已失效：右键这台设备选「重新配对（换新密钥/证书）」':
      '認証情報が無効です — この端末を右クリックし「再ペアリング」を選んでください',
    '手机不存在': '端末が見つかりません',
    '这台手机还没有配对凭据，请重新配对': 'この端末には認証情報がありません。再ペアリングしてください',
    '请填写手机地址': '端末のアドレスを入力してください',
    '地址格式不正确，例如 https://192.168.1.5:8787': 'アドレスの形式が正しくありません（例: https://192.168.1.5:8787）',
    '手机没有提供 TLS 证书': '端末が TLS 証明書を提示しませんでした',
    '手机没有响应（超时）。确认同一 Wi-Fi、App 服务已启动、省电模式已关闭':
      '端末が応答しません（タイムアウト）。同じ Wi-Fi、サービス起動、省電力設定を確認してください。',
    '手机端的服务不是 HTTPS：请把手机 App 更新到 1.0.1 及以上':
      '端末が HTTPS ではありません。Android アプリを 1.0.1 以降に更新してください',
    '连接被拒绝：手机上的短信桥服务可能未启动': '接続が拒否されました。サービスが停止している可能性があります',
    '网络不可达：请确认电脑与手机在同一局域网': 'ネットワークに到達できません。同じ LAN か確認してください',
    '手机端健康检查失败': 'ヘルスチェックに失敗しました',
    '配对失败': 'ペアリングに失敗しました',
    '配对码错误或已过期（5 分钟有效、一次性）': 'コードが違うか期限切れです（5分間・1回限り）',
    '配对响应缺少凭据': 'ペアリング応答に認証情報がありません',
    '请求失败 ({path})': 'リクエストに失敗しました ({path})',
    '手机端返回错误': '端末がエラーを返しました',
    '连接被重置：手机端可能被系统冻结': '接続がリセットされました。端末がアプリを凍結した可能性があります',
    '时间': '日時', '号码': '番号', '方向': '方向', '卡槽': 'スロット',
    '运营商': '通信事業者', '内容': '本文', '发': '送', '收': '受',
    '按日期筛选': '日付で絞り込む',
    '全部日期': 'すべての日付',
    '当天': '当日',
    '三天内': '3日以内',
    '一周内': '1週間以内',
    '一个月内': '1か月以内',
    '{range}没有短信': '{range}のメッセージはありません',
    '查看全部日期': 'すべての日付を表示',
  };

  /**
   * English singular forms. Chinese does not mark number, so one dictionary
   * entry cannot serve n = 1; these variants are picked by t() whenever the
   * caller passes n === 1 or m === 1. Values are functions when a sentence
   * carries two independent counts (phones and messages).
   */
  const EN_ONE = {
    '{n} 台手机': '{n} phone',
    '{n} 条': '{n}',
    '{n} 条新短信': '{n} new message',
    '{n} 条 · 最后一条 {when}': (v) =>
      `${v.n} ${v.n === 1 ? 'message' : 'messages'} · last ${v.when}`,
    '{n} 台手机 · {m} 条短信': (v) =>
      `${v.n} ${v.n === 1 ? 'phone' : 'phones'} · ${v.m} ${v.m === 1 ? 'message' : 'messages'}`,
    '同步完成 · 新增 {n} 条短信': '{n} new message synced',
    '已导出 {n} 条': 'Exported {n} message',
    '已导出 {n} 条到 CSV': 'Exported {n} message to CSV',
    '本地消息 {n} 条 · 数据目录 {dir}': '{n} local message · data folder {dir}',
    '正在从 {name} 读取 · 已获取 {n} 条': 'Reading from {name} · {n} fetched',
  };

  let current = 'en';

  function normalize(value) {
    const v = String(value || '').toLowerCase();
    if (v.startsWith('zh')) return 'zh';
    if (v.startsWith('ja')) return 'ja';
    if (v.startsWith('en')) return 'en';
    return '';
  }

  /** 'auto' → follow the system locale, anything else is taken literally. */
  function resolveLang(setting, systemLocale) {
    const forced = normalize(setting);
    if (forced) return forced;
    return normalize(systemLocale) || 'en';
  }

  function setLang(lang) {
    current = ['zh', 'en', 'ja'].includes(lang) ? lang : 'en';
    return current;
  }

  function getLang() { return current; }

  function t(key, vars) {
    if (current === 'zh') return fill(key, vars);
    const table = current === 'ja' ? JA : EN;
    let text = table[key] != null ? table[key] : EN[key] != null ? EN[key] : key;
    if (current === 'en' && vars && (vars.n === 1 || vars.m === 1)) {
      const one = EN_ONE[key];
      if (one != null) text = typeof one === 'function' ? one(vars) : one;
    }
    return fill(text, vars);
  }

  function fill(text, vars) {
    if (!vars) return text;
    return String(text).replace(/\{(\w+)\}/g, (m, k) => (vars[k] != null ? String(vars[k]) : m));
  }

  /**
   * Translate a rendered HTML fragment: every dictionary phrase that survives
   * as literal text (or inside title="…") is swapped for its translation.
   * Placeholder keys are skipped — those go through t() at their source.
   */
  const HTML_KEYS = Object.keys(EN)
    .filter((k) => k.indexOf('{') === -1 && k.length > 0)
    .sort((a, b) => b.length - a.length);

  const CJK = /[一-鿿]/;
  const ATTRS = ['title', 'placeholder', 'aria-label'];
  let pattern = null;

  function escapeRe(text) {
    return String(text).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  }

  function phrasePattern() {
    if (!pattern) {
      pattern = new RegExp(HTML_KEYS.map(escapeRe).join('|'), 'g');
    }
    return pattern;
  }

  /**
   * Translate one text node / attribute value.
   *
   * Whole-phrase match only — a substring pass would happily turn the word
   * 短信 inside a sentence into "Messages" and wreck the sentence.
   */
  function localizeText(text) {
    if (current === 'zh') return text;
    const raw = String(text);
    if (!CJK.test(raw)) return raw;
    const core = raw.trim();
    if (!core) return raw;

    const table = current === 'ja' ? JA : EN;
    const direct = table[core];
    if (direct) return raw.replace(core, direct);

    // Paragraphs written across several source lines carry newlines and
    // indentation into the DOM; compare them with whitespace collapsed.
    const norm = normalizeKey(raw);
    if (!norm) return raw;
    const flat = normalizedTable(current).get(norm);
    return flat || raw;
  }

  function normalizeKey(text) {
    // Chinese has no word spaces, so a line break in the source becomes a
    // stray space in the DOM; drop whitespace entirely on both sides.
    return String(text).replace(/\s+/g, '');
  }

  const normTables = new Map();
  function normalizedTable(lang) {
    if (normTables.has(lang)) return normTables.get(lang);
    const table = lang === 'ja' ? JA : EN;
    const map = new Map();
    for (const [key, value] of Object.entries(table)) {
      if (key.indexOf('{') !== -1) continue;
      map.set(normalizeKey(key), value);
    }
    normTables.set(lang, map);
    return map;
  }

  /**
   * Walk a rendered subtree and translate text nodes plus the few attributes
   * that carry copy. Centralised so every render path is covered without
   * sprinkling t() through the template strings.
   */
  /**
   * Source copy kept aside so the UI can switch language at runtime: a text
   * node translated to English no longer contains the Chinese key, so it could
   * never be re-translated to Japanese without remembering the original.
   */
  const sourceText = new WeakMap();
  const sourceAttrs = new WeakMap();

  function localizeDom(root) {
    if (current === 'zh' || !root || typeof document === 'undefined') return;
    const filter = {
      acceptNode(node) {
        const el = node.nodeType === 1 ? node : node.parentElement;
        if (el && el.closest && el.closest('[data-no-i18n]')) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      },
    };
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, filter);
    const nodes = [];
    let node = walker.nextNode();
    while (node) { nodes.push(node); node = walker.nextNode(); }
    for (const n of nodes) {
      if (n.nodeType === 3) {
        if (!sourceText.has(n)) {
          const v = n.nodeValue;
          if (v && CJK.test(v)) sourceText.set(n, v);
        }
        const src = sourceText.get(n);
        if (src) {
          const next = localizeText(src);
          if (next !== n.nodeValue) n.nodeValue = next;
        }
      } else if (n.nodeType === 1) {
        if (!sourceAttrs.has(n)) {
          const bag = {};
          for (const attr of ATTRS) {
            const val = n.getAttribute(attr);
            if (val && CJK.test(val)) bag[attr] = val;
          }
          if (Object.keys(bag).length) sourceAttrs.set(n, bag);
        }
        const bag = sourceAttrs.get(n);
        if (bag) {
          for (const [attr, val] of Object.entries(bag)) {
            const next = localizeText(val);
            if (next !== n.getAttribute(attr)) n.setAttribute(attr, next);
          }
        }
      }
    }
  }

  /**
   * Restore every node to its Chinese source, then translate again — so a
   * language switch works on the live DOM instead of needing a refresh.
   */
  function relocalizeDom(root) {
    if (!root || typeof document === 'undefined') return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, null);
    const nodes = [];
    let node = walker.nextNode();
    while (node) { nodes.push(node); node = walker.nextNode(); }
    for (const n of nodes) {
      if (n.nodeType === 3) {
        const src = sourceText.get(n);
        if (src != null && n.nodeValue !== src) n.nodeValue = src;
      } else if (n.nodeType === 1) {
        const bag = sourceAttrs.get(n);
        if (bag) {
          for (const [attr, val] of Object.entries(bag)) {
            if (n.getAttribute(attr) !== val) n.setAttribute(attr, val);
          }
        }
      }
    }
    localizeDom(root);
  }

  function localize(html) {
    if (current === 'zh') return html;
    let out = String(html == null ? '' : html);
    if (!/[一-鿿]/.test(out)) return out;
    for (const key of HTML_KEYS) {
      if (out.indexOf(key) === -1) continue;
      out = out.split(key).join(t(key));
    }
    return out;
  }

  const LANGUAGES = [
    { id: 'auto', label: 'Auto' },
    { id: 'zh', label: '简体中文' },
    { id: 'en', label: 'English' },
    { id: 'ja', label: '日本語' },
  ];

  return { t, localize, localizeText, localizeDom, relocalizeDom, setLang, getLang, resolveLang, normalize, LANGUAGES, EN, JA };
});
