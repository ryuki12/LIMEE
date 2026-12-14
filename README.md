# LIMEE

[![CI](https://github.com/ryuki12/LIMEE/actions/workflows/ci.yml/badge.svg)](https://github.com/ryuki12/LIMEE/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

LIMEE は、Windows で macOS の「ライブ変換」のように打てる日本語入力（IME）です。Rust で書いています。ローマ字を打つたびに、文全体をその場で漢字かな交じりに変換し直します。

```
kyouhaiitenkidesune  →  今日はいい天気ですね
```

<!-- 技術スタック図とデモ GIF は docs/images/ に置く予定です。 -->

打ち進めるうちに、前の部分の変換結果が変わることがあります。文脈が増えて、いちばん自然な区切りが変わるためです。

## LIMEE の約束

優先順です。ぶつかったときは上を取ります。

1. **何も気にしなくていい。** 入れたらそのまま使えます。設定画面はありません。設定が増えるほど、使う人が気にすることも増えるからです。
2. **速い。** 起動直後から入力できます。打鍵のたびに、待たずに結果が出ます。
3. **正しく変換する。** よく使う文が一発で通ります。間違えたら、選んだ候補を次から優先します。

Windows と Mac のいいとこ取りです。F6〜F10 や変換・無変換キーは Windows の標準 IME と同じです。打つそばから変換されるライブ変換は Mac 流です。Space で開く候補一覧は、Windows 流に先頭の文節から始まります。詳しくは [docs/SPEC.md](docs/SPEC.md) を見てください。

## 今の状態

**開発版です。まだリリースはありません。** 作者の Windows 11 の PC では、IME として動いています。

- 実験段階です。**仮想マシンかテスト用の PC で試してください。** IME の DLL は、キーボードを使うあらゆるアプリに読み込まれます。不具合があると、そのアプリが落ちたり、入力できなくなったりします。
- 学習は接続済みです。候補一覧で選んだ変換を覚えます。
- ニューラル変換サーバー（`lime-server`）につながります。辞書の変換を先に出し、サーバーの答えが届いたら差し替えます。サーバーが動いていないときは、辞書だけで変換します。
- ローマ字入力だけです。かな入力と 32 ビットのアプリには対応していません。
- 既知の弱点は Issue にあります。たとえば次のものです。
  - [#1](https://github.com/ryuki12/LIMEE/issues/1) 入力中の記号（`? ! / [ ] ~`）が確定して半角で入る
  - [#2](https://github.com/ryuki12/LIMEE/issues/2) ローマ字表に Microsoft IME の綴りが足りない
  - [#6](https://github.com/ryuki12/LIMEE/issues/6) 1 文字の読みの学習が助詞に効いてしまう
  - [#7](https://github.com/ryuki12/LIMEE/issues/7) 候補一覧の並びが、表示中の変換と合わないことがある
  - [#8](https://github.com/ryuki12/LIMEE/issues/8) パスワード欄でもキーを処理している（推測）

これからの作業は、[Issues](https://github.com/ryuki12/LIMEE/issues) と [Discussions](https://github.com/ryuki12/LIMEE/discussions) で管理しています。

## 入れ方

Windows 10 / 11（x64）が対象です。管理者権限の確認（UAC）が出ます。

### 配布 zip から

Release が出たら、[Releases](https://github.com/ryuki12/LIMEE/releases) から `LIMEE-<タグ>-x64.zip` を取ります。まだ一度もリリースしていません。

1. zip を展開します。
2. `scripts\dev-install.ps1` を右クリックして「PowerShell で実行」を選びます。管理者権限の確認を許可します。
3. `lime_tsf.dll`、`lime.dict`、変換サーバー（`lime-server.exe`）とそのモデルが `C:\Program Files\LIMEE` に置かれ、登録されます。変換サーバーはすぐに起動し、以後はサインインのたびに自動で起動します。

### ソースから

必要なものは「開発する」の節にあります。リポジトリの直下で、次を順に実行します。

```powershell
cargo xtask libclang      # 省略できます。DLL には使いません。ワークスペース全体のビルドとテストに要ります
cargo xtask dict          # Mozc の辞書から data/build/lime.dict を作ります（約 100 MB を取得）
cargo xtask model         # ニューラル変換のモデルを取得します（約 37 MB）。libclang が先に要ります
cargo build --release -p lime-tsf -p lime-server
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/dev-install.ps1
```

`lime-server.exe` かモデルが無いときは、警告を出して、辞書だけの変換で入れます。あとで揃えて、もう一度実行すれば足されます。

管理者権限の確認を許可すると、スクリプトは昇格した別のプロセスで入れます。変換サーバーは、昇格していない元のプロセスが起動します。管理者権限のまま起動すると、ふつうのアプリから開けないパイプができるからです。最初から管理者のターミナルで実行したときは、サーバーを起動しません。次のサインインから動きます。

### 入れたあと

1. 設定 → 時刻と言語 → 言語と地域 → 日本語 → 言語のオプション → キーボード で LIMEE を確かめます。なければ追加します。
2. `Win` + `Space` で LIMEE に切り替えて、メモ帳などで打ちます。

> **入れ替えたあとは、使っているアプリを再起動してください。** 開いたままのアプリは古い DLL を使い続けます。エクスプローラーなど OS が持つプロセスは、サインアウトが要ります。

古い DLL と辞書は `*.old-<日時>` という名前に退避されます。使用中のものは、次に入れるときに消えます。

### 裏で動くもの

入れると、変換サーバー `lime-server.exe` が、ユーザーごとに 1 つ動きます。ニューラルモデルによる変換を受け持ちます。

- **起動。** サインインのたびに自動で起動します（`HKLM\Software\Microsoft\Windows\CurrentVersion\Run` の `LIMEE`）。ウィンドウは開きません。
- **確かめ方。** タスク マネージャーの「詳細」タブに `lime-server.exe` があれば動いています。
- **止め方。** そこで「タスクの終了」を選びます。次のサインインで、また起動します。起動もやめるなら、`scripts\dev-uninstall.ps1` を実行します（「外し方と回復手順」）。
- **メモリ。** 開発機の実測で、使用中のメモリは約 67〜84 MB、何も変換していないときの CPU はほぼ 0 でした。モデルの読み込みを終えて最初の答えが出るまで、起動から約 0.3 秒でした。モデルのファイルを OS が初めて読む起動は、もっとかかることがあります。
- **ネットワーク。** 何も送りません。DLL とは PC の中の名前付きパイプだけで話します。実行中のサーバーに TCP と UDP の接続がないことも確かめました。モデルは実行時に取得せず、同梱のファイルを読みます。
- **ログ。** 入力した文字は記録しません。

## 使い方

打つと、下線付きで変換結果が出ます。変換のキーを押す必要はありません。主なキーは次のとおりです。

| キー | 動作 |
| --- | --- |
| 英字、`-`、`,`、`.` | ローマ字として入力します。`,` は「、」、`.` は「。」、`-` は「ー」です。 |
| Space | 候補一覧を開きます。開いたあとは次の候補です。 |
| Shift + Space、↑ | 候補一覧で、前の候補を選びます。 |
| 1〜9 | 候補一覧で、番号の候補を選びます。 |
| ← / → | 候補一覧で、注目する文節を移します。Shift を足すと文節を縮める・伸ばします。 |
| Enter | 確定します。 |
| Esc | 候補一覧では、一覧を閉じてライブ変換の表示に戻ります。入力中は、入力中の文字列を捨てます。 |
| Backspace | 1 文字消します。 |
| F6〜F10 | ひらがな、全角カタカナ、半角カタカナ、全角英数、半角英数に変えます。 |
| 無変換 | 入力中は、ひらがなと全角カタカナを交互に切り替えます。入力中でなければ英数入力にします。 |
| 変換 | 入力中は候補一覧を開きます。入力中でなければ日本語入力にします。 |
| 半角/全角、Alt + `` ` `` | 日本語入力と英数入力を切り替えます。Alt + `` ` `` は US 配列用です。 |
| Shift + 英字 | そこから英字入力になります。`Shift+G` のあとに `ithub` と打つと「Github」です。 |
| Ctrl + Delete | 候補一覧で選んでいる候補の学習を消します。 |

- 数字は半角で入ります。入力中でないときの Space は全角スペースです（日本語入力のとき）。
- 候補一覧で選んで確定した変換は、次から最初に出ます。学習データは `%APPDATA%\LIMEE\learning.db` に保存します。外には送りません。
- 設定画面はありません。人によって正解が分かれる機能は入れない、という方針だからです。

全部のキーと細かい動きは、[docs/SPEC.md](docs/SPEC.md) にあります。

## 外し方と回復手順

1. `Win` + `Space` で、別の入力方式（Microsoft IME など）に切り替えます。
2. `scripts\dev-uninstall.ps1` を実行します（zip なら右クリックして「PowerShell で実行」）。登録を解除し、変換サーバーを止めて、サインイン時の起動をやめます。
3. サインアウトするか、PC を再起動します。DLL を読み込んだままのアプリが終了します。
4. もう一度 `scripts\dev-uninstall.ps1 -RemoveFiles` を実行します。`C:\Program Files\LIMEE` を消します。

学習データ `%APPDATA%\LIMEE` は残ります。要らなければ自分で消してください。

### 入力できなくなったとき

- `Win` + `Space` で別の入力方式に切り替えます。
- それでも直らないときは、セーフモードで起動して、上の手順を実行します。
- `regsvr32 /u` が失敗するときは、管理者のレジストリエディターで次のキーを消して、サインアウトします。CLSID は `{A588D3B8-A2C5-4153-893A-F2515BDA6B79}`、言語プロファイル GUID は `{2F89D8FC-0D93-4000-A36C-EE6785ABBE39}` です。

  ```
  HKEY_CLASSES_ROOT\CLSID\{A588D3B8-A2C5-4153-893A-F2515BDA6B79}
  HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\CTF\TIP\{A588D3B8-A2C5-4153-893A-F2515BDA6B79}
  ```

  キーボード一覧に LIMEE が残るときは、`HKEY_CURRENT_USER\Control Panel\International\User Profile\` 以下の日本語の項目も見てください。上の CLSID とプロファイル GUID を含む値が残ることがあります。この場所は TSF の一般的な仕組みから書いたもので、LIMEE では確かめていません。

## 開発する

必要なものは次のとおりです。

- Windows 10 / 11（x64）
- [rustup](https://rustup.rs/) の stable ツールチェーン（`stable-x86_64-pc-windows-msvc`）
- Visual Studio Build Tools の「C++ によるデスクトップ開発」

初回に、必要なファイルを取ります。ダウンロード済みのものは再取得しません。

```powershell
cargo xtask libclang   # ニューラル変換のビルドに要る libclang.dll を .tools/ に取得
cargo xtask dict       # data/build/lime.dict を作る
cargo xtask model      # ニューラル変換のモデルを data/models/ に取得
```

PR の前に、次の 3 つを通します。CI も同じものを実行します。

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

実機で確かめるときは、リリースビルドを作って `scripts/dev-install.ps1` を実行します（「入れ方」を参照）。インストールの部品は `scripts/test-install-lib.ps1` で、管理者権限もレジストリも使わずに確かめられます。

**ターミナルデモ**は、IME を登録せずにコアを試せます。

```powershell
cargo run -p lime-demo                 # data/build/lime.dict を使います
cargo run -p lime-demo -- 辞書のパス    # 辞書ファイルを指定します
```

端末にはない 3 つのキーを、Tab（半角/全角）、F2（無変換）、F3（変換）で代用します。ほかは IME と同じで、Space、Enter、Backspace、F6〜F10、Shift + ← / →、Ctrl + Delete が使えます。Esc は、何も入力していないときに終了します。Ctrl + C でも終了します。デモの学習データは一時フォルダーの `lime-demo-learning.db` に置きます。

速さは `cargo run --release -p lime-core --example live_bench` で測れます。

正解率は `cargo xtask bench-data` でベンチマークの問題を取得してから、`cargo run --release -p lime-server --example accuracy` で測れます（辞書とニューラルを並べて表示します。ニューラルには `cargo xtask model` のモデルが要ります）。

ブランチと PR のルールは [CONTRIBUTING.md](CONTRIBUTING.md) にあります。

## 仕組み

主な crate です。

| crate | 内容 |
| --- | --- |
| `crates/lime-core` | OS に依存しないコア。ローマ字→かな変換、辞書、ラティス + Viterbi の変換、入力中の状態機械（`Session`）。 |
| `crates/lime-learning` | 選んだ変換の学習データ。SQLite（WAL）で `%APPDATA%\LIMEE\learning.db` に保存します。複数のアプリから同時に使えます。 |
| `crates/lime-tsf` | Windows の TSF テキストサービス（COM DLL）。キーを `lime-core` に渡して、結果を描く薄い層です。 |
| `crates/lime-demo` | コアを試すターミナルデモ。 |
| `crates/lime-protocol`、`lime-server`、`lime-client` | 名前付きパイプの通信と、ニューラル変換サーバー。DLL は、打鍵を待たせずにサーバーへ聞き、答えが届いたら表示を差し替えます。 |
| `xtask` | 辞書・モデル・libclang を取得する開発用タスク。 |

変換の流れです。打鍵のたびに、全体をやり直します。

1. ローマ字をひらがなにします。末尾の未確定（`n` や `ky` など）はそのまま残します。
2. 辞書を引いて、語を辺とするラティス（単語グラフ）を作ります。辞書にない文字は、高コストの未知語にします。
3. 語のコストと Mozc の連接コストの合計が最小になる経路を、Viterbi 法で求めます。学習した選択は、経路が決まったあとで、同じ読みの語の並びを入れ替えます（辞書にない名前だけは、割ったときと同じ費用で経路選びに加わります）。
4. 経路をつないだ文字列に、末尾のローマ字を付けて表示します。

ニューラルモデルによる補正は予定です。まだ DLL には入っていません。構成と技術の選び方は [docs/TECH.md](docs/TECH.md) にあります（一部は実装より古いことがあります）。

## 貢献する

LIMEE は、みんなで育てる OSS にしたいと考えています。バグ報告、変換結果の報告、文書の修正、コードの修正を歓迎します。

- 最初の一歩には、[`good first issue`](https://github.com/ryuki12/LIMEE/labels/good%20first%20issue) が向いています。断りなく着手して構いません。
- 始め方、ブランチと PR のルール、AI を使うときの約束は [CONTRIBUTING.md](CONTRIBUTING.md) にあります。
- 機能の要望や質問は、Issue ではなく [Discussions](https://github.com/ryuki12/LIMEE/discussions) へお願いします。
- 参加するときは [行動規範](CODE_OF_CONDUCT.md) を守ってください。
- セキュリティの問題は、公開の Issue に書かず [SECURITY.md](SECURITY.md) の手順で報告してください。

## ライセンス

- ソースコードは MIT ライセンスです（[LICENSE](LICENSE)）。
- 辞書データ（`lime.dict`）は、Mozc の OSS 辞書と連接コスト表から作ります。Mozc は BSD-3-Clause、元になった IPAdic は NAIST のライセンス、沖縄辞書はパブリックドメインです。全文は [licenses/mozc-dictionary.txt](licenses/mozc-dictionary.txt) にあります。`lime.dict` を配布するときは、このファイルを同梱してください。辞書データ自体はリポジトリに含めていません。
- ニューラル変換のモデル `jinen-v2-xsmall` は CC BY-SA 4.0 です。作者は Hitoshi Togasaki 氏で、学習データに国立国会図書館の全国書誌データを含みます。表示すべき出典を含めた全文は [licenses/jinen-v2-xsmall.txt](licenses/jinen-v2-xsmall.txt) にあります。モデルは配布 zip に含まれます。リポジトリには含まれず、`cargo xtask model` で取得します。
- 依存 crate のライセンスは `cargo tree` などで確認してください。
- 変換サーバーには、`karukan-engine`（MIT または Apache-2.0。MIT で使っています。[licenses/karukan-engine.txt](licenses/karukan-engine.txt)）と llama.cpp（MIT。[licenses/llama.cpp.txt](licenses/llama.cpp.txt)）が組み込まれています。配布 zip の `lime-server.exe` の隣にある `vcruntime140.dll` などは、Microsoft の Visual C++ ランタイムを、Visual Studio の再頒布の許可に従って同梱したものです。
