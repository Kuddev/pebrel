<p align="center">
  <img src="extra/logo/nebula.png" alt="Pebrel アイコン" width="128" height="128" />
</p>

<h1 align="center">Pebrel</h1>

<p align="center">
  <strong>高速で GPU アクセラレーションに対応した、クロスプラットフォームのターミナル・SSH ワークスペース・ネイティブ AI CLI ハブ。</strong>
</p>

<p align="center">
  Rust と GPUI で構築され、Windows、macOS、Linux、Android で動作します。
</p>

<p align="center">
  <a href="https://github.com/Kuddev/pebrel/releases/latest"><img src="https://img.shields.io/github/v/release/Kuddev/pebrel?style=flat-square&color=2f81f7&logo=github" alt="最新リリース" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Kuddev/pebrel?style=flat-square&color=3fb950" alt="ライセンス" /></a>
  <a href="https://github.com/Kuddev/pebrel/stargazers"><img src="https://img.shields.io/github/stars/Kuddev/pebrel?style=flat-square&color=ffd33d&logo=github" alt="Stars" /></a>
  <a href="https://pebrel.com/docs/"><img src="https://img.shields.io/badge/Docs-pebrel.com-0969da?style=flat-square&logo=readthedocs&logoColor=white" alt="ドキュメント" /></a>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white" alt="Discord" /></a>
  <a href="https://linux.do"><img src="https://img.shields.io/badge/%E5%8F%8B%E9%93%BE-linux.do-ffb003?style=flat-square&logo=discourse&logoColor=white" alt="linux.do" /></a>
</p>

<p align="center">
  <a href="#ダウンロード"><strong>ダウンロード</strong></a> ·
  <a href="https://pebrel.com/docs/"><strong>ドキュメント</strong></a> ·
  <a href="CHANGELOG.md"><strong>変更履歴</strong></a> ·
  <a href="CONTRIBUTING.md"><strong>コントリビュート</strong></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <strong>日本語</strong>
</p>

<p align="center">
  <img src="docs/screenshots/nebula-top-tabs.png" alt="Pebrel のターミナルタブ" width="1040" />
</p>

## 💖 スポンサー

<table>
  <tr>
    <td align="center" width="240">
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><img src="extra/logo/sponsor_aiapi.png" alt="AIAPI" width="200" /></a><br />
      <a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR"><strong>AIAPI</strong></a>
    </td>
    <td>
      <p><strong>このプロジェクトをスポンサーしてくださっている AIAPI に、心より感謝します！</strong></p>
      <p>AIAPI は、Web 上で最も安定した AI モデルのリレーの構築に取り組んでおり、個人開発者、技術チーム、企業に統一された API を提供しています。性能を落とさず、制限もかけない Claude と GPT のモデルを提供しており、機能の削減も希釈も一切なく、100% 純粋なネイティブ性能を実現しています。動的なマルチルートのスケジューリングによる高可用性、レイテンシーと課金の完全な透明性、そしていつでも頼れる一流のアフターサポートに支えられ、AIAPI は公式料金と比べて API のコストを 40%〜98% 削減します。</p>
      <p><a href="https://cn.aiapi.bot/invite?code=MCYLZ5H6FR">AIAPI を見る</a></p>
    </td>
  </tr>
</table>

ビジネス上の協力やスポンサーについてのお問い合わせ先：[fickleheartedkeys@163.com](mailto:fickleheartedkeys@163.com)

<p align="center">
  <strong>Pebrel WeChat コミュニティ</strong>
</p>

<p align="center">
  <a href="extra/community/wechat-group-2026-12-16.jpg"><img src="extra/community/wechat-group-2026-12-16.jpg" alt="Pebrel の WeChat グループの QR コード（2026 年 12 月 16 日以降は無効）" width="300" /></a>
</p>

<p align="center">
  2026 年 12 月 16 日より前に WeChat でスキャンして参加してください。画像をクリックすると原寸で表示されます。
</p>

## 主な特徴

Pebrel（旧称 Nebula）は、ローカルのシェル、リモートの SSH/SFTP ホスト、プロジェクトファイル、AI コマンドラインツールを、デスクトップと Android にまたがる GPU アクセラレーション対応のネイティブワークスペースに統合します。

- **ネイティブ GPU ワークスペース** — Rust と GPUI による描画、サイドバー／上部タブ、ドラッグ可能な分割ペイン、レイアウト保存、フロスト／半透明テーマ、Windows でのバックグラウンド常駐、11 の UI 言語に対応（[ワークスペース](https://pebrel.com/docs/workspace/)、[テーマ](https://pebrel.com/docs/themes/)）。
- **ファーストクラスの AI CLI ハブ** — 専用アイコンとアクティビティ表示、フック連携による進捗・注意シグナル、発生元ペインに紐付いた通知、クリップボード画像の貼り付け、WebView を使わないネイティブの Markdown／LaTeX 回答リーダー（[AI ワークフロー](https://pebrel.com/docs/agents/)、[ドキュメント](https://pebrel.com/docs/documents/)）。
- **プラグイン不要のインテリジェント補完** — シェルプラグインや AI リクエストなしで、Git ブランチ、プロジェクトスクリプト、SSH エイリアス、WSL ディストリビューション、カレントディレクトリのファイルを自動検出。Inline・List・Hybrid モードを選択可能（[補完](https://pebrel.com/docs/completions/)）。
- **組み込みの SSH・SFTP・バージョン管理** — 複数項目での SSH ホスト検索、SSH config エイリアス、踏み台・プロキシ、SFTP 閲覧・転送、ローカルファイルツリー、統合 Git/SVN 操作（[SSH](https://pebrel.com/docs/ssh/)、[SFTP](https://pebrel.com/docs/sftp/)、[VCS](https://pebrel.com/docs/vcs/)）。
- **デスクトップ + Android コンパニオン** — OpenSSH/SFTP、tmux、セルフホストリレー経由の QR ペアリングを備えたネイティブ Android プレビューアプリ（[モバイル](https://pebrel.com/docs/mobile/)）。
- **Lua 設定と自動化対応** — 検証とライブリロードを備えた Lua 設定（既存の TOML 設定も互換維持）と、自動化向けの CLI ランタイム制御（[設定](https://pebrel.com/docs/configuration/)、[Runtime](https://pebrel.com/docs/runtime/)）。

## ダウンロード

**[最新のリリース](https://github.com/Kuddev/pebrel/releases/latest)** からお使いの環境に合ったパッケージを選んでください。

| プラットフォーム | アーキテクチャ | パッケージ | チャネル |
| --- | --- | --- | --- |
| Windows 10 1809+ / 11 | `x64`, `ARM64` | インストーラー（`-setup.exe`）、ポータブル版 `.zip` | Stable |
| macOS 14+ *（CI は macOS 15 で検証）* | Apple Silicon (`arm64`), Intel (`x64`) | `.dmg` | Preview |
| Linux（`glibc 2.35+`） | `x64` | `.AppImage`, `.deb`, ポータブル版 `.tar.gz` | Preview |
| Android | ユニバーサル（`arm64-v8a`, `x86_64`） | `.apk` | Preview |
| セルフホストリレー | Linux（`x86_64`, `aarch64`） | `Pebrel-v<version>-relay-manual.tar.gz` | Preview |

- **Windows**：`-setup.exe` を実行するか、`.zip` を展開して同梱ディレクトリごと保持したまま `pebrel.exe` を起動してください。
- **macOS**：`.dmg` を開いて Pebrel を「アプリケーション」にドラッグしてください。アドホック署名のプレビュー版では初回起動時に **システム設定 → プライバシーとセキュリティ** で **このまま開く** が必要な場合があります。
- **Linux**：`.deb` をインストールするか、`.AppImage` に実行権限を付与、または `.tar.gz` を展開してください。
- **Android とリレー**：スマートフォンに `.apk` をインストールします。セルフホストリレー経由でデスクトップとペアリングするには、モバイルアプリ側で SSH ホストを設定してリレーをインストールした後、デスクトップの **Settings → Phone connection → Relay** で同じホストを選んでペアリング QR コードをスキャンしてください。詳しくは [モバイルガイド](https://pebrel.com/docs/mobile/) と [オフラインリレー導入手順](mobile/relay-native/INSTALL.md) をご覧ください。

詳細なシステム要件、ネイティブトレイ／ショートカット連携、旧 Nebula からのアップグレード手順は [INSTALL.md](INSTALL.md) および [インストールガイド](https://pebrel.com/docs/installation/) を参照してください。

## 機能ハイライト

### AI CLI ワークフローと分割ペイン

Claude Code、Codex、OpenCode、ローカルシェルを並べて同時に操作できます。ペインごとの作業ディレクトリ、フックによるアクティビティ表示、ペイン連動通知、オプションのセッション復元、ローカル／WSL／SSH へのクリップボード PNG 画像貼り付けに対応しています。

<p align="center">
  <img src="docs/screenshots/split-ai-workflows.png" alt="分割ペインで動作する OpenCode、Claude Code、Codex" width="1040" />
</p>

<details>
<summary>AI アクティビティサイドバーのプレビュー</summary>

<p align="center">
  <img src="docs/screenshots/ai-sidebar.png" alt="AI アクティビティのサイドバー" width="300" />
</p>

</details>

### プラグイン不要のインテリジェント補完

Git リポジトリ、npm／プロジェクトスクリプト、SSH 設定、WSL ディストリビューション、カレントディレクトリから候補をリアルタイムに提示します。初回入力から機能し、シェル補完プラグインや AI 呼び出しは不要です。設定で **Inline**、**List**、**Hybrid** から選べます。

<p align="center">
  <img src="docs/screenshots/intelligent-completion.gif" alt="Pebrel での Git、npm、SSH、WSL、cat の初回使用時の補完" width="960" />
</p>

<details>
<summary>履歴補完との違い</summary>

履歴補完はすでに実行したコマンドを呼び出します（例：`echo dep` → `echo deployment finished`）。上のインテリジェント補完は過去の履歴に頼らず、現在の環境から直接候補を発見します。

<p align="center">
  <img src="docs/screenshots/history-completion.gif" alt="履歴補完で以前に実行したコマンドを呼び出している様子" width="960" />
</p>

</details>

### ネイティブ SSH・SFTP とドキュメント組版

保存済みホスト、SSH config エイリアス、踏み台、プロキシ、秘密鍵／対話認証、ホスト鍵検証をネイティブに備えています。リモート SFTP の閲覧・転送に加え、WebView を使わないネイティブの Markdown／数式組版やライト・ダーク・半透明テーマを切り替えられます。

<p align="center">
  <img src="docs/screenshots/ssh.gif" alt="ネイティブの SSH セッション" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/native-math-rendering.png" alt="WebView を使わないネイティブの Markdown と数式レンダリング" width="1040" />
</p>

<p align="center">
  <img src="docs/screenshots/themes.png" alt="Pebrel のアプリケーションテーマ" width="1040" />
</p>

## 設定とビルド

### Lua による設定

```sh
pebrel config init --language en-US
pebrel config check
```

Lua 設定は `require 'pebrel'` と `pebrel.config_builder()` を使用し、ライブリロードとエラー時の前回有効設定への自動フォールバックを備えています。既存の TOML 設定も引き続きサポートされます。詳しくは [docs/lua-configuration.md](docs/lua-configuration.md) と [設定ドキュメント](https://pebrel.com/docs/configuration/) をご覧ください。

### ソースからのビルド

固定された Rust ツールチェーンと各プラットフォームの依存関係を導入した状態で（[INSTALL.md](INSTALL.md) を参照）実行します：

```sh
cargo build --release --locked -p pebrel --bin pebrel --features gpui-shell
```

`gpui-shell` が既定の製品インターフェースです。旧レンダラーは明示的な `legacy-shell` フィーチャーを指定した場合のみビルドされます。

## ドキュメント

詳細なガイドは **[pebrel.com/docs](https://pebrel.com/docs/)** で公開しています：

| トピック | ガイド |
| --- | --- |
| はじめに | [クイックスタート](https://pebrel.com/docs/quickstart/) · [インストール](https://pebrel.com/docs/installation/) |
| ターミナルと AI | [ワークスペース](https://pebrel.com/docs/workspace/) · [AI ワークフロー](https://pebrel.com/docs/agents/) · [補完](https://pebrel.com/docs/completions/) · [Runtime](https://pebrel.com/docs/runtime/) |
| リモートとモバイル | [SSH](https://pebrel.com/docs/ssh/) · [SFTP](https://pebrel.com/docs/sftp/) · [Android とリレー](https://pebrel.com/docs/mobile/) |
| カスタマイズとヘルプ | [設定](https://pebrel.com/docs/configuration/) · [テーマ](https://pebrel.com/docs/themes/) · [トラブルシューティング](https://pebrel.com/docs/troubleshooting/) |
| 開発・設計 | [アーキテクチャ](docs/architecture.md) · [国際化](docs/internationalization.md) |

## 連絡先

<p>
  <a href="https://discord.gg/VFn4rcxmhn"><img src="https://img.shields.io/badge/Discord-Join%20Community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Pebrel Discord に参加" /></a>
  <a href="https://github.com/Kuddev/pebrel/issues"><img src="https://img.shields.io/badge/GitHub-Issues-24292f?style=for-the-badge&logo=github&logoColor=white" alt="GitHub Issues" /></a>
  <a href="https://pebrel.com"><img src="https://img.shields.io/badge/Website-pebrel.com-2f81f7?style=for-the-badge&logo=googlechrome&logoColor=white" alt="pebrel.com" /></a>
</p>

<p>
  <a href="https://trendshift.io/repositories/127463?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-127463" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/trendshift/repositories/127463/daily?language=Rust" alt="Kuddev/pebrel | Trendshift" width="220" /></a>
</p>

<p>
  <a href="https://atomgit.com/kettys/pebrel"><img src="https://atomgit.com/kettys/pebrel/star/badge.svg" alt="AtomGit Stars" /></a>
  <a href="https://hub.xerj.org/contributors/Kuddev"><img src="https://hub.xerj.org/contributors/Kuddev/badge.svg" alt="XERJ Corpus Hub contributor" /></a>
</p>

## コミュニティ

- **[linux.do](https://linux.do)** - 活気ある開発者コミュニティです。

## コントリビュートとセキュリティ

- Pull Request を歓迎します。提出前に [CONTRIBUTING.md](CONTRIBUTING.md) と [docs/architecture.md](docs/architecture.md) をお読みください。
- 脆弱性の非公開報告については [SECURITY.md](SECURITY.md) を参照してください。

<a href="https://github.com/Kuddev/pebrel/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=Kuddev/pebrel" alt="Pebrel コントリビューター" />
</a>

## 謝辞

Pebrel はオープンソースのターミナル、UI、フォントコンポーネントの上に構築されています。出所、著作権、ライセンスの表示は [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) と [licenses/](licenses/) に保存されています。

<p>Pebrel の開発に追加のサポートを提供してくださっている <a href="https://molchuan.com/"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="extra/logo/acknowledgement_1molchuan_dark.png">
  <img alt="1molchuan" src="extra/logo/acknowledgement_1molchuan_light.png" width="120">
</picture></a> に感謝します。</p>

## ライセンス

Pebrel は **[GNU General Public License v3.0](LICENSE)**（`GPL-3.0-or-later`）の下で公開されています。

## ⭐ スターの推移

<a href="https://star-history.com/#Kuddev/pebrel&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
    <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=Kuddev/pebrel&type=Date" />
  </picture>
</a>
