# LIMEE への貢献ガイド

## English summary

LIMEE is a live-conversion Japanese IME for Windows, written in Rust (MIT). Contributions are welcome, in Japanese or English.

- **Top priority: "you should not have to care about anything."** LIMEE has no settings screen, and we do not accept proposals that add options. A feature goes in only when there is one default that is right for everyone. See [docs/SPEC.md](docs/SPEC.md) (in Japanese).
- **Bugs go to Issues** (use the forms). **Feature requests and questions go to [Discussions](https://github.com/ryuki12/LIMEE/discussions).** Maintainers turn agreed ideas into Issues. Blank Issues are disabled.
- **Before you start:** `good first issue` and `help wanted` Issues are open for anyone, without asking. For anything else, comment on the Issue first. Do not open a PR for `state: needs design`.
- **Branches and PRs:** `main` only, branch names like `fix/12-romaji-nn`, one theme per PR, tests required, at most 3 open PRs at a time. PRs are squash-merged, and the PR title becomes the commit, so it must follow Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `perf:`, `test:`, `chore:`, `ci:`).
- **AI tools are welcome.** Understand and be able to explain your change, and read everything you submit. PRs that no human has reviewed are closed.
- **No CLA or DCO.** Code of conduct: Contributor Covenant 2.1. Security issues: use GitHub's private vulnerability reporting, not a public Issue (see [SECURITY.md](SECURITY.md)).

## 目次

- [はじめに](#はじめに)
- [困ったとき・質問](#困ったとき質問)
- [バグ報告](#バグ報告)
- [要望](#要望)
- [開発環境](#開発環境)
- [何から始めるか](#何から始めるか)
- [ブランチと PR](#ブランチと-pr)
- [コミットと PR タイトル](#コミットと-pr-タイトル)
- [AI の使い方](#ai-の使い方)
- [リリース](#リリース)
- [行動規範と脆弱性報告](#行動規範と脆弱性報告)

## はじめに

LIMEE への貢献を考えてくれてありがとうございます。Issue も PR も、日本語・英語のどちらでも構いません。

LIMEE でいちばん大事にしているのは「**何も気にしなくていい**」ことです。インストールしたらそのまま使えて、設定画面はありません。理由は、前身の Meltype が設定項目を増やしすぎて使いづらくなったからです。詳しくは [docs/SPEC.md](docs/SPEC.md) の「「何も気にしなくていい」を守るためのルール」を読んでください。

そのため、次のような提案は原則として受けません。

- 設定項目やオプションを増やす提案（人によって正解が分かれる機能を含む）
- ユーザーの選択より辞書やモデルの都合を優先する変更
- 特定の製品名、ネタ的な語、顔文字や絵文字を候補の上位に足す変更

「設定を足さなくても全員にとって正しい既定の動作がある」と言える提案は大歓迎です。

## 困ったとき・質問

使い方や動かないときの相談は、[Discussions の Q&A](https://github.com/ryuki12/LIMEE/discussions/categories/q-a) に書いてください。Issue は、再現できる不具合のためのものです。

## バグ報告

[Issues](https://github.com/ryuki12/LIMEE/issues/new/choose) から「バグ報告」のフォームを選びます。次を書いてください。

- 打ったキーをそのまま（例: `kantann` のあと Space）。
- 期待した結果と、実際の結果。
- Windows のバージョン（`winver`）、LIMEE のバージョン、キーボード配列、起きたアプリ。
- LIMEE を入れ替えたあと、そのアプリを再起動してから試したか。古い DLL が読み込まれたままのことがあります。

変換結果がおかしいだけの場合は、「変換結果がおかしい」のフォームを使います。パスワードなど、他人に見せたくない入力は書かないでください。

## 要望

機能の要望やアイデアは Issue ではなく、[Discussions の Ideas](https://github.com/ryuki12/LIMEE/discussions/categories/ideas) に書いてください。「困っていること」から書いてもらえると、設定を足さずに解決する方法を一緒に探せます。議論で合意できたものを、メンテナーが Issue にします。

## 開発環境

必要なものは [README.md](README.md) の「必要環境」を見てください。初回は次の 3 つを順に実行します。ダウンロードしたファイルは再取得しません。

```powershell
cargo xtask libclang   # ニューラル変換のビルドに要る libclang.dll を .tools/ に取得
cargo xtask dict       # Mozc の辞書から data/build/lime.dict を作る
cargo xtask model      # ニューラル変換のモデルを data/models/ に取得
```

PR を出す前に、次の 3 つを通します。CI でも同じものを実行します。

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

テストの一部（`lime-core` の `session_real`、`mozc_dict`、`lime-server` の `neural_model`）は辞書とモデルを使います。上の `cargo xtask` を実行していないと失敗します。

実機で確かめるときは、リリースビルドを作ってから `scripts/dev-install.ps1` を実行します。`C:\Program Files\LIMEE` に入れて登録します。外すときは `scripts/dev-uninstall.ps1` です。**入れ替えたあとは、確かめるアプリを再起動してください。** 開いたままのアプリは古い DLL を使い続けます。

```powershell
cargo build -p lime-tsf --release
pwsh scripts/dev-install.ps1
```

TSF の DLL は実機での動作が未検証の部分が多く、不具合があるとアプリが落ちることがあります。仮想マシンやテスト用ユーザーで試すことをおすすめします（[README.md](README.md) の「IME として登録する」を参照）。

## 何から始めるか

- [`good first issue`](https://github.com/ryuki12/LIMEE/labels/good%20first%20issue) と [`help wanted`](https://github.com/ryuki12/LIMEE/labels/help%20wanted) の Issue は、断りなく着手して構いません。
- それ以外の Issue は、着手する前にコメントで一声かけてください。同じ作業が重なるのを防ぐためです。
- `state: needs design` が付いた Issue には PR を出さないでください。方針が決まっておらず、出してもらっても受けられないことがあります。議論には参加してください。
- Issue のない変更（誤字の修正など小さなもの）は、そのまま PR で構いません。大きな変更は先に Discussions で相談してください。

## ブランチと PR

- ブランチは `main` だけです。`main` から作業ブランチを切ります。fork からの PR も同じです。
- 作業ブランチの名前は `<type>/<issue番号>-<短い説明>` にします（例: `fix/12-romaji-nn`）。`type` は次の節のものです。
- 1 つの PR では 1 つのテーマだけを扱います。ついでの整形や無関係な修正は別の PR にしてください。
- 作業中は Draft PR にしておき、レビューしてほしくなったら Ready for review にします。
- 挙動を変えるときはテストを足します。先に失敗するテストを書き、そのあと実装する流れを推奨します。
- 利用者に見える変化があるときは、[docs/SPEC.md](docs/SPEC.md) か [README.md](README.md) も更新します。
- 同時に開く PR は 3 本までです。レビューが追いつかなくなるのを防ぐためです。
- `main` は保護されていて、PR と CI（`ci-ok`）の成功が必須です。fmt、clippy、テスト、PR タイトルの形は CI が確かめます。
- マージは squash だけです。次の節のとおり、PR のタイトルと本文がそのまま履歴になります。
- 初めて PR を出す人の CI は、メンテナーが承認するまで動かないことがあります。

## コミットと PR タイトル

マージは squash だけで、**PR のタイトルが `main` のコミットの 1 行目、PR の本文がコミットの本文になります。** 作業中のコミットの書き方は自由です（squash されます）。そのかわり、PR のタイトルと本文は履歴としてずっと残るので、次のように書いてください。日本語でも英語でも構いません。

### タイトル

[Conventional Commits](https://www.conventionalcommits.org/ja/) の形にします。CI が確かめます。

```
<type>(<scope>): <description>
```

- `type` は `feat`、`fix`、`docs`、`refactor`、`perf`、`test`、`chore`、`ci` のどれかです。
- `scope` は省略できます。
- 説明の部分は日本語でも構いません。例: `fix(romaji): turn nn into ん at once`

### 本文

PR テンプレートの 5 つの節で書きます。本文はそのままコミットの本文になり、あとで履歴を読む人の手がかりになります。

| 節 | 書くこと |
| --- | --- |
| 関連 Issue / Related issues | `Closes #123` のように書きます。 |
| 概要 / Summary | 何が変わるか、なぜ変えるか。打ち方や表示など、使う人から見て変わることは必ず書きます。 |
| 変更箇所 / Changes | どのファイルの、どこを、どう直したか。 |
| レビュー観点 / Review focus | 特に見てほしいところ、迷ったところ、別の案を取らなかった理由。 |
| テスト結果 / Test results | 実行したコマンドと結果、実機での手順。見た目が変わるならスクリーンショットか GIF。 |

## AI の使い方

AI（Claude Code、Copilot、ChatGPT など）の利用は歓迎します。このプロジェクト自体も Claude Code を使って作っています。守ってほしいことは 2 つです。

1. **自分で理解して、説明と検証ができる。** PR を出すことは、その変更を自分で説明できるという表明だと考えます。レビューで変更の理由を聞かれたら、自分の言葉で答えられる状態にしてください。実際に動かして確かめた結果を書いてください。
2. **人が確認する。** 人が確認していない、エージェントだけで作った PR は閉じます。AI に下書きさせた PR の説明文も、本人が読んで責任を持ちます。

## リリース

リリースはメンテナーが行います。バージョンは [SemVer](https://semver.org/lang/ja/) で、タグは `v0.1.0` の形です。1.0 までは、minor で互換性が壊れることがあります。

`v` で始まるタグを push すると、CI が配布用の zip を作って下書きの Release に添付します。公開はメンテナーが手で行います。リリースノートは GitHub の自動生成で、PR のラベル（`type: feature`、`type: bug`、`type: docs`）で分類します。CHANGELOG.md は置きません。

## 行動規範と脆弱性報告

- 参加するときは [行動規範](CODE_OF_CONDUCT.md)（Contributor Covenant 2.1）を守ってください。
- セキュリティの問題は、公開の Issue に書かず [SECURITY.md](SECURITY.md) の手順で報告してください。
- CLA や DCO への署名は要りません。LIMEE は MIT ライセンスで、貢献も同じライセンスで受け取ります。
