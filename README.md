# LIMEE

Windows 向けのライブ変換 IME（Input Method Editor）のプロトタイプです。macOS の「ライブ変換」のように、ローマ字を打つたびに文全体をその場で漢字かな交じりに変換し直します。

> **現状は実験段階です。** OS 非依存のコア（変換エンジン）とターミナルデモはテスト済みですが、Windows の TSF（Text Services Framework）に登録する DLL は **ビルドが通ることまでしか確認しておらず、実機で IME として動かしたことはありません。** 詳しくは「検証状況」を参照してください。

## ライブ変換とは

従来の IME は「ひらがなを打つ → Space で変換 → 候補を選ぶ → Enter で確定」という手順を踏みます。ライブ変換では変換操作を挟まず、打鍵のたびに入力途中の文全体を再変換して、未確定文字列（プリエディット）をそのまま漢字かな交じり文として表示します。

```
kyouhaiitenkidesune  →  今日はいい天気ですね
```

打ち進めるうちに前の部分の変換結果が変わることがあります（文脈が増えて最適な区切りが変わるため）。Enter で確定、Esc で破棄します。

## 構成

Cargo ワークスペースの主な crate は次の 3 つです。辞書を作る開発用タスク（`xtask`）もあります。

| crate | 内容 |
| --- | --- |
| `crates/lime-core` | OS 非依存のコア。ローマ字→かな変換、辞書、ラティス + Viterbi による変換、入力中の状態機械（`Session`）。辞書の検索に `yada`、辞書ファイルの mmap に `memmap2` を使います。 |
| `crates/lime-demo` | コアを試すためのターミナルデモ（`crossterm` 使用）。 |
| `crates/lime-tsf` | Windows TSF テキストサービス（COM DLL）。`lime-core` を呼び出す薄い層。`cdylib`（登録する DLL）と `rlib`（単体テスト用）の両方を出力します。 |
| `crates/lime-learning` | ユーザーが候補一覧で選んだ変換を覚える学習データ。SQLite（WAL）で `%APPDATA%\LIMEE\learning.db` に保存し、複数のアプリから同時に使えます。 |
| `crates/lime-protocol` / `crates/lime-server` / `crates/lime-client` | 名前付きパイプの通信と、ニューラル変換（karukan-engine）で補正するサーバー。 |

### 変換の仕組み（概要）

1. 入力したローマ字を、未確定の末尾（`n` や `ky` など）を除いてひらがなに変換します。
2. ひらがな列の各位置から辞書を引き、辞書にある語を辺とするラティス（単語グラフ）を作ります。辞書にない文字は、1 文字ずつ高コストの「未知語」として扱います。
3. 辺のコスト（語のコスト + Mozc の連接コスト表による、直前の語の右品詞 ID から次の語の左品詞 ID への接続コスト）の合計が最小になる経路を Viterbi 法で求めます。文頭と文末は品詞 ID 0 として扱います。
4. その経路を連結した文字列に、末尾の未確定ローマ字をそのまま付けたものが、表示するプリエディットです。

打鍵のたびにこの全体を計算し直すので、「前の部分の変換結果が後から変わる」ライブ変換の挙動になります。

## 必要環境

- Windows 10 / 11（x64）
- [rustup](https://rustup.rs/) でインストールした Rust の stable ツールチェーン（`stable-x86_64-pc-windows-msvc`）
- Visual Studio Build Tools の「C++ によるデスクトップ開発」ワークロード（MSVC リンカーと Windows SDK）

## ビルドとテスト

```powershell
cargo build --workspace              # すべてビルド
cargo build -p lime-tsf --release    # IME の DLL（target\release\lime_tsf.dll）
cargo test --workspace               # テスト
cargo clippy --workspace --all-targets -- -D warnings
```

## 辞書を作る

辞書は Mozc の OSS 辞書と連接コスト表から作ります。リポジトリには含めていないので、最初に 1 度作ってください（約 100 MB をダウンロードし、`data/mozc/` に保存します。数十秒かかります）。

```powershell
cargo xtask dict
```

google/mozc の特定のコミットに固定して取得し、`data/build/lime.dict`（約 63 MB、mmap して使う形式）を出力します。ダウンロード済みのファイルは再取得しません。

## デモを試す（IME の登録は不要）

```powershell
cargo run -p lime-demo                 # data/build/lime.dict を使います
cargo run -p lime-demo -- 辞書のパス    # 辞書ファイルを指定します
```

ローマ字を打つと、かな表示と変換結果が打鍵ごとに更新されます。Enter で確定、Backspace で 1 文字削除、Esc または Ctrl+C で終了です。

| 入力（ローマ字） | 変換結果 |
| --- | --- |
| `kyouhaiitenkidesune` | 今日はいい天気ですね |
| `watashihagakuseidesu` | 私は学生です |
| `nihongowonyuuryokusuru` | 日本語を入力する |
| `raibuhenkanhabenridesu` | ライブ変換は便利です |
| `ashitahaamegafurukamoshirenai` | 明日は雨が降るかもしれない（Mozc のコストだけで変換すると「明日は雨がフルかもしれない」になります） |

上の 5 文は、実際の辞書を使った受け入れテスト（`crates/lime-core/tests/mozc_dict.rs`）で検証しています。最後の 1 文は上記の理由で `#[ignore]` にしています。

## IME として登録する（自己責任・実験用）

> **先に「安全な外し方」と「回復手順」を読んでから試してください。** 実機での動作は未検証で、登録した IME がアプリケーションに読み込まれた状態で不具合があると、そのアプリが落ちたり入力できなくなったりする可能性があります。仮想マシンやテスト用ユーザーでの試用をおすすめします。

1. リリースビルドを作ります: `cargo build -p lime-tsf --release`
2. **DLL を `target` の外の固定場所にコピーします**（例: `C:\Program Files\LIMEE\lime_tsf.dll` や `C:\lime\lime_tsf.dll`）。登録中の DLL はアプリケーションに読み込まれてロックされるため、`target\release` に置いたままだと次回のビルド（`cargo build`）が上書きに失敗します。登録するのは必ずコピー先のパスです。

   あわせて、辞書 `data\build\lime.dict`（`cargo xtask dict` で作ります）を **`lime_tsf.dll` と同じフォルダ** にコピーします（例: `C:\lime\lime.dict`）。DLL は自分の隣にある `lime.dict` を最初の入力時に読み込みます。ファイルがない、または壊れている場合は辞書なしで動作し、ひらがなのまま表示されます（入力自体は止まりません）。辞書は読み込み中のアプリケーションにロックされるため、差し替えや削除はそれらを終了してから行ってください。
3. **管理者として実行した** PowerShell またはコマンドプロンプトで、絶対パスを指定して登録します。

   ```powershell
   regsvr32 C:\lime\lime_tsf.dll
   ```

   「DllRegisterServer は成功しました」と表示されれば完了です。失敗した場合は表示された HRESULT を確認してください。
4. 設定 → 時刻と言語 → 言語と地域 → 日本語 → 言語のオプション → キーボード で LIMEE を追加します（すでに表示されていれば追加不要の場合があります）。
5. `Win` + `Space` で入力方式を LIMEE に切り替え、メモ帳などで入力を試します。

### 入力できるキー

- `A`–`Z`（Shift / Ctrl / Alt なし）、`-`、`,`、`.` — ローマ字として入力
- Backspace — 1 文字削除（入力中のみ）
- Enter — 確定（入力中のみ）
- Esc — 破棄（入力中のみ）
- 入力中にそれ以外のキー（Space、矢印、Ctrl+何か、Shift+文字など）を押すと、その時点の変換結果を確定してからキーをアプリケーションに渡します。

### 安全な外し方

1. まず入力方式を別の IME（Microsoft IME など）に切り替えます（`Win` + `Space`）。
2. 設定 → 時刻と言語 → 言語と地域 → 日本語 → 言語のオプション → キーボード で LIMEE を削除します。
3. **管理者として実行した** PowerShell / コマンドプロンプトで登録を解除します。

   ```powershell
   regsvr32 /u C:\lime\lime_tsf.dll
   ```

4. サインアウトするか PC を再起動して、DLL を読み込んだままのプロセスを終了させます。
5. その後で `C:\lime\lime_tsf.dll` と `C:\lime\lime.dict` を削除します（読み込まれたままだと削除できません）。

### 入力できなくなったとき（回復手順）

- `Win` + `Space` で別の入力方式（Microsoft IME など）に切り替えます。
- それでも解決しない場合は、セーフモードで起動して上記の解除手順を実行します。
- `regsvr32 /u` が失敗する場合は、レジストリエディタ（管理者）で次のキーを手動で削除し、サインアウトまたは再起動します。このプロジェクトで使っている CLSID は `{A588D3B8-A2C5-4153-893A-F2515BDA6B79}`、言語プロファイル GUID は `{2F89D8FC-0D93-4000-A36C-EE6785ABBE39}` です。

  ```
  HKEY_CLASSES_ROOT\CLSID\{A588D3B8-A2C5-4153-893A-F2515BDA6B79}
  HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\CTF\TIP\{A588D3B8-A2C5-4153-893A-F2515BDA6B79}
  ```

  キーボード一覧に LIMEE が残る場合は、ユーザー単位の言語設定（`HKEY_CURRENT_USER\Control Panel\International\User Profile\` 以下の日本語の項目に、上記 CLSID とプロファイル GUID を含む値が残ることがあります）も確認してください。この場所は一般的な TSF の仕組みに基づく説明で、LIMEE では実機確認していません。

### 注意点

- **64 ビット専用です。** x64 の DLL は 32 ビットのアプリケーションには読み込まれないため、32 ビットアプリでは LIMEE は使えません（他の入力方式に切り替わるわけではなく、単に LIMEE が効きません）。
- DLL は IME を使うあらゆるプロセスに読み込まれます。ストアアプリ（UWP）や管理者権限で動くアプリにも読み込まれうるため、読み込み先は実験用 PC に限る方が安全です。そのため、DLL は `Program Files` のようなすべてのアプリが読める場所に置いてください（ユーザーフォルダー配下だと、ストアアプリなどから読めずに IME が使えないことがあります）。
- ストアアプリやタスクバーの入力インジケーターに表示するためのカテゴリ（`GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT` / `SYSTRAYSUPPORT`）は登録していますが、実際に表示・動作するかは未確認です。
- 表示属性（未確定文字列の下線）を提供するカテゴリ（`GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER`）も登録します。アプリケーションは LIMEE の CLSID からこの情報を取得します。

## 検証状況

| 項目 | 状態 |
| --- | --- |
| `lime-core` の単体テスト（ローマ字、辞書の形式と検証、変換、エンジン） | 検証済み（`cargo test`） |
| Mozc の辞書を使った変換の受け入れテスト | 5 文中 4 文が期待どおり（`cargo xtask dict` のあとで `cargo test`） |
| ターミナルデモ | ビルドとコアのテストで確認。 |
| `lime-tsf` のキー判定など純粋なロジックの単体テスト | 検証済み（`cargo test`） |
| `lime-tsf` のビルド、clippy、DLL のエクスポート（`DllGetClassObject`、`DllCanUnloadNow`、`DllRegisterServer`、`DllUnregisterServer`） | 検証済み（`dumpbin /exports` で確認） |
| `lime-tsf` の表示属性の範囲計算（UTF-16 位置）、候補ウィンドウの配置計算（画面外での反転、モニターの作業領域）、キー変換 | 検証済み（`cargo test`） |
| 表示属性（下線）、候補ウィンドウ（Direct2D / DirectWrite）、`ITfCandidateListUIElement`、入力モードのインジケーター（言語バー） | ビルドは通るが、**実機では未検証** |
| `regsvr32` による登録・解除 | **未検証**（開発中は実行していません） |
| Windows 上の実際のアプリケーションでの入力、コンポジション表示、確定 | **未検証** |
| ストアアプリ、昇格プロセス、フォーカス移動時の挙動 | **未検証** |

TSF 部分は公開されているインターフェイスの仕様に沿って書いていますが、実機で動かしていないため、バグや仕様の読み違いが残っている可能性があります。

## 制限事項

- **実機での TSF 動作は未検証**です（上記）。
- 候補ウィンドウ（Space で開く縦の一覧）は、番号 1〜9 の行に分けて 9 件ずつ表示します。マウスでの選択には対応していません（クリックは背後のウィンドウに通ります）。キーの意味は `lime-core` の `Session` が決め、`lime-tsf` はキーを変換して渡し、結果を描くだけです。実機では未検証です。
- 全画面のゲームなど、アプリケーション側が候補を描く場合に備えて `ITfCandidateListUIElement` に対応していますが、実機では未検証です。
- 未確定文字列の下線は、ライブ変換と変換済みの文節が細い実線、注目中の文節が太い青の実線、まだかなにならないローマ字が点線です。下線を自分で描くアプリケーションでは、見た目が変わることがあります。
- 入力モードの表示（あ / A）は言語バーとタスクバーのボタンに出しますが、クリックしても切り替わりません。切り替えは 半角/全角、無変換、変換、Alt + ` のキーで行います。アイコンは文字から実行時に作ります。
- 文節の区切りを手で直す操作がありません。
- 辞書は Mozc の OSS 辞書（IPAdic 由来）のため、新しい語や固有名詞に弱いです。辞書にない語は、かなのまま（未知語）になります。ユーザー辞書も学習もありません。
- Mozc の変換では辞書以外の処理（リライタなど）が品質を補っていますが、LIMEE は辞書のコストと連接コストだけで経路を選ぶので、Mozc と同じ結果にはなりません。
- `lime-tsf` は DLL と同じフォルダの `lime.dict` を読み込んで辞書変換します。`lime.dict` が見つからない場合は、ひらがなのまま表示されます。実機での変換は未検証です。
- DLL の関数内でパニックが起きた場合は、そのキーをアプリケーションに渡して入力状態をリセットする作りにしていますが、実機では検証していません。
- ローマ字入力のみです。かな入力（JIS かな配列）は扱いません。
- `lime-tsf` がコアに渡すキーは、`a`–`z`、`-`、`,`、`.`、数字、Space（Shift + Space）、Enter、Esc、Backspace、矢印（Shift + ← / →）、変換、無変換、F6〜F10、Ctrl + Delete、半角/全角、Alt + ` です。Shift を押した英字や、Ctrl / Alt の組み合わせはコアに渡さず、入力中ならその時点の表示を確定してからアプリケーションへ渡します。
- 半角/全角キーは、JIS キーボードのドライバーによって仮想キーコードが 0x19（`VK_KANJI`）、0xF3（`VK_OEM_AUTO`）、0xF4（`VK_OEM_ENLW`）のどれかで届くため、3 つとも切り替えキーとして扱います。実機のキーボードでは未確認です。Alt + ` は US 配列向けで、JIS 配列では `@` のキーに当たります。
- 32 ビットアプリケーション未対応です（x64 の DLL のみ）。
- DLL にアイコンのリソースがないため、既定のアイコンで表示されます。
- 入力中にフォーカスが別の文書へ移った場合の扱いは単純で、アプリケーション側がコンポジションを終了した通知（`OnCompositionTerminated`）を受けたときにセッションを破棄し、候補ウィンドウを閉じるだけです。
- 学習データの保存先はまだつないでいません（`NoLearning`）。`crates/lime-tsf/src/state.rs` の `learning()` が接続点です。
- キー入力のたびに文全体を再変換します。`cargo run --release -p lime-core --example live_bench` で計測できます（この開発機では 52 文字の文でも 1 打鍵あたり 1 ms 未満でした）。

## 次の一手

- 候補ウィンドウと表示属性の実機での確認、マウスでの候補選択
- 学習データ（SQLite）の接続
- ユーザー辞書
- 変換サーバーと DLL の連携（ニューラルによる変換の磨き上げ）
- インストーラ（DLL の配置、登録、解除、アイコンの追加）
- 実機での動作確認、ストアアプリ・昇格プロセス・フォーカス移動の検証

## 貢献する

LIMEE は、みんなで育てる OSS にしたいと考えています。バグ報告、変換結果の報告、文書の修正、コードの修正を歓迎します。

- 始め方、ブランチと PR のルール、AI を使うときの約束は [CONTRIBUTING.md](CONTRIBUTING.md) にあります。
- 機能の要望や質問は、Issue ではなく [Discussions](https://github.com/ryuki12/LIMEE/discussions) へお願いします。
- 参加するときは [行動規範](CODE_OF_CONDUCT.md) を守ってください。セキュリティの問題は [SECURITY.md](SECURITY.md) の手順で報告してください。

## 辞書とライセンス

- ソースコードは MIT ライセンスです（`LICENSE` を参照）。
- 辞書データ（`cargo xtask dict` が取得して `lime.dict` に変換するもの）は Mozc の OSS 辞書と連接コスト表です。Mozc は BSD-3-Clause、辞書の元になった IPAdic は NAIST のライセンス、沖縄辞書はパブリックドメインです。これらの全文は [licenses/mozc-dictionary.txt](licenses/mozc-dictionary.txt) にあります。辞書データを含むファイル（`lime.dict`）を配布するときは、このファイルを同梱してください。辞書データ自体はリポジトリには含めていません。
- 依存 crate: `windows` / `windows-core`（Microsoft、MIT または Apache-2.0）、`crossterm`（MIT）、`yada`、`memmap2`（いずれも MIT または Apache-2.0。開発用タスクでは `ureq`、同じく MIT または Apache-2.0）。それぞれの推移的依存のライセンスは `cargo tree` などで確認してください。
