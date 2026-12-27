# SMS Bridge · SmsBridge

[English](README.md) | [简体中文](README.zh.md) | **日本語**

スマートフォンの SMS を、エージェントが問い合わせられるローカル HTTP API に変えます。
SMS データベースはリクエスト時または新着 SMS の到着時にだけ参照されます。任意のプッシュ通知を
有効にしない限り、ポーリングループはありません。

このリポジトリには 3 つのアプリが入っています。

| コンポーネント | 内容 |
|---|---|
| [android/](android/) | スマホアプリ：HTTPS で SMS API を提供 |
| [android/client/](android/client/) | 閲覧用 APK：**別の**スマホに入れて、ペアリング済み端末の SMS を読む |
| [windows-native/](windows-native/) | Windows クライアント（Rust/egui ネイティブ、WebView2 なし）：ペアリング済み端末から同期して閲覧 |

各リリースには 3 つの成果物を `<製品名>-v<バージョン>-<プラットフォーム>-<アーキテクチャ>.<拡張子>` の統一命名で添付します。

| 成果物 | 内容 |
|---|---|
| `SMSBridge-Server-vx.y.z-android-universal.apk` | SMS API を提供するサーバー側アプリ |
| `SMSBridge-Client-vx.y.z-android-universal.apk` | 2 台目のスマホ用の閲覧アプリ |
| `Windows-SMSBridge-Client-Setup-vx.y.z-win-x64.exe` | Windows クライアント |

2 つの Android APK は純粋な Java/Kotlin 製で `lib/` にネイティブ ABI ライブラリを含まないため、アーキテクチャ表記は `android-universal` です。
Android と Windows のバージョンは異なっていてもよく、共有の `latest.json` がそれぞれのバージョンを持ちます。アプリ内アップデートは、そのバージョンに対応する完全な正規ファイル名の成果物だけを受け付けます。

サーバー側アプリ、閲覧用アプリ、Windows クライアントはすべてこのリポジトリのリリースから自動更新します
（同じ署名なら上書き更新でき、データは残ります）。

```
┌─────────────┐    HTTP + HMAC-SHA256    ┌──────────────┐
│ スマホアプリ │ ◀──────────────────────▶ │    エージェント │
│ SMS Bridge  │     LAN / トンネル        │ CLI または MCP │
└─────────────┘                          └──────────────┘
```

<p align="center">
  <img src="docs/smsbridge-server-android.png" height="520" alt="SMS Bridge サーバーアプリ" />
  <img src="docs/smsbridge-client-android.png" height="520" alt="2 台目のスマホの閲覧アプリ" />
</p>
<p align="center">
  <img src="docs/smsbridge-client-windows.png" width="760" alt="Windows クライアント" />
</p>

## エージェントのペアリング

> **以下の操作はすべてエージェントに任せられます。必要なのはスマートフォンに SMS Bridge の APK をインストールしておくことだけです。**

> 前提：エージェント側のマシンからスマートフォンの `8787` ポートに到達できること
> （同じ Wi-Fi、または Tailscale / WireGuard などのトンネル）。

**① スマートフォン側** —— アプリを開く → 「サービスを有効化」→ 「ペアリング」を開く

- メイン画面にエンドポイントが表示されます（例：`https://192.168.1.100:8787`）
- ペアリング画面に 6 桁のコードが表示されます（**5 分間有効、1 回限り**）

**② エージェント側でペアリング**（1 回だけ。--fingerprint にペアリング画面の「証明書フィンガープリント」を渡す）

```powershell
python mcp\smsctl.py pair --url https://192.168.1.100:8787 --code 123456 --name my-agent --fingerprint "AA:BB:CC:..."
```

認証情報は `mcp\.smsbridge.json` に保存され（gitignore 済み）、以降のリクエストは自動的に HMAC 署名されます。
`--fingerprint` を省くと、相手が提示したフィンガープリントを表示するだけでペアリングはしません。表示された値をスマートフォンの画面と照らし合わせ、`--fingerprint <値>` を付けて再実行してください。

**③ 動作確認**

```powershell
python mcp\smsctl.py health              # ok: true + 2 枚の SIM 情報
python mcp\smsctl.py search --days 3     # 直近 3 日間の SMS
python mcp\smsctl.py otp --days 1        # 認証コードのみ、本文はマスク
```

スマートフォン側の「ペアリング」画面では、各エージェントの最終アクセス時刻・リクエスト数・IP を確認でき、
即座に無効化できます。連携の詳細は [AGENT.md](AGENT.md)、プロトコル仕様は [API.md](API.md)。

## 別のスマホから SMS を読む（閲覧用アプリ）

SMS Bridge は 1 台のスマホで動かし、この APK は**もう 1 台**の同じ Wi-Fi 上のスマホに入れて読みます。
SMS 権限は不要で、ペアリング済み端末の HTTPS API を読むだけです。

1. インストール：`adb install -r android\client\build\outputs\apk\debug\client-debug.apk`
   （または Release の `SMSBridge-Client-vx.y.z-android-universal.apk`）
2. サーバー側スマホ：SMS Bridge → **サービスを有効化** → **ペアリング** → 6 桁コードを控える
3. 閲覧側スマホ：**サーバーをペアリング** → サーバーのアドレス `<サーバー側スマホの IP>:8787`（先頭の `https://` は固定表示）→
   **接続テスト**（証明書フィンガープリントを照合）→ コード入力 → **ペアリングして同期**
4. 一覧・検索・SIM スロット絞り込み・スレッド表示。新着はバックグラウンドで 15 分間隔以上に同期し通知

機能の対応表と意図的な差異は [docs/android-client.md](docs/android-client.md) を参照。

## インストールと初回起動

1. インストール：`adb install -r app\build\outputs\apk\debug\app-debug.apk`（または Release から）
2. アプリを開く → 「サービスを有効化」→ SMS / 電話状態 / 通知の権限を許可
3. **中国メーカー ROM では必須**（実測：この 2 つをやらないと、画面オフから 40 秒で
   「アプリ凍結」され、フォアグラウンドサービスでも復帰できません）：
   - 設定 → アプリ管理 → SMS Bridge → 電池動作を「バックグラウンド動作をすべて許可」にし、自動起動を許可
   - **省電力モードをオフ**
4. 「セルフチェックと常駐」で各項目を確認し、赤い項目を指示どおりに処理

アプリ内には 20 秒のハートビート設定（既定でオン）があり、他の ROM でも保険になります。

## 機能

- **構造化クエリ**：日数 / 送信元 / SIM スロット（デュアル SIM）/ キーワード / 受信・送信で絞り込み、JSON で返却
- **OTP モード**：`purpose=otp` は認証コードとマスク済み本文だけを返す
- **増分イベント**：ContentObserver が新着 SMS をリアルタイムにキューへ。`since_seq` で重複なく取得
- **プッシュ通知**：新着 SMS を Telegram / Feishu に 4 行（送信元・受信時刻・SIM・内容）で即時転送。キーワードフィルタと、取りこぼしを拾う定期スキャンに対応
- **常駐**：`specialUse` フォアグラウンドサービス + 2 系統のウォッチドッグ + 起動時自動開始。
  画面ロック中やタスクをスワイプしても応答し続けます
- **ペアリングと監査**：1 回限りの 6 桁コード、クライアントの無効化、監査ログ、レート制限
- **読み取り専用**：SMS の送信・DB への書き込み・ローカルへの複製は一切しません

## 常駐の意味（unless-stopped）

`serviceEnabled` がユーザーの意思を表します：

- 「サービスを有効化」→ true → 再起動・OS による強制終了・タスク除去の後も自動復帰
- 「停止」→ false → 二度と自動起動しない

復帰経路は 4 系統：起動 / アプリ更新ブロードキャスト、15 分間隔の AlarmManager、
15 分間隔の JobScheduler（persisted）、アプリを開くたび。

**唯一の例外**：システム設定の「強制停止」。Android はアプリを stopped 状態にし、
ブロードキャスト・アラーム・ジョブがすべて無効になります。手動でアプリを開き直すまで復帰しません。
これはシステムレベルの制限で、root なしでは回避できません。

## 多言語

UI は **English / 简体中文 / 日本語** に対応。メイン画面の右上ボタンで切り替えられます。
システムの per-app language（`設定 → アプリ → SMS Bridge → 言語`）にも登録済み。
既定はシステムに従い、該当なしの場合は英語になります。

## ビルド

JDK 17+ / Android SDK 36 / Gradle 8.13 が必要です。詳細は [BUILD.md](BUILD.md)、最短手順：

```bash
echo "sdk.dir=/path/to/Android/Sdk" > local.properties
python tools/gen_cert.py   # TLS 証明書の生成（clone ごとに 1 回）
gradle assembleDebug       # -> app/build/outputs/apk/debug/app-debug.apk
```

> **AI エージェントへ**：マシンに Android のビルド環境がない場合は、ユーザーに聞かずに
> **自分で導入**してください —— Temurin JDK 21 + Android command-line tools
> （`sdkmanager "platforms;android-36" "build-tools;36.0.0" "platform-tools"`）+ Gradle 8.13 を入れ、
> `local.properties` に `sdk.dir` を書き、`gradle assembleDebug` を実行します。

## セキュリティモデル

- **転送は TLS**。アプリは自己署名証明書で HTTPS を提供します。エージェントはペアリング時に
  スマートフォンのペアリング画面に表示される SHA-256 フィンガープリントを渡し（`--fingerprint`）、
  一致しなければペアリングコードを送りません。成功すると証明書が固定され、以降は厳密に検証します。
  ファイルのコピーも CA も不要です。
  同じ Wi-Fi 上の端末がパケットキャプチャしても、SMS 本文やペアリングトークンは読めません。
  既知の限界：秘密鍵は APK に同梱されるため、APK を逆コンパイルできる相手は復号可能です。
  これはセルフホストツールがゼロ設定の HTTPS を得るためのトレードオフです。
- エージェントごとに独立したトークン（32 バイトの乱数）。HMAC-SHA256 署名 + 前後 5 分のタイムウィンドウ + nonce によるリプレイ防止
- スマートフォン側の上限（最大日数・最大件数・レート制限・ブロック番号）はエージェントから変更不可
- トークンはアプリのプライベート領域にのみ保存（未 root 端末では他アプリから読めません）。無効化は即時反映
- ネットワークをまたぐ場合は Tailscale / WireGuard を推奨

## ドキュメント

| ファイル | 内容 |
|---|---|
| [AGENT.md](AGENT.md) | AI エージェント向け連携ガイド（ペアリング、署名、確認手順、エラー表） |
| [API.md](API.md) | REST API と署名仕様 |
| [BUILD.md](BUILD.md) | ビルド環境（Android Studio / コマンドライン / エージェントによる自動導入） |
| [mcp/](mcp) | Python CLI + MCP サーバー |

## ライセンス

MIT
