<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

# srsendd

ファイルを別の端末へ直接送信。クラウドもアカウントも不要。エンドツーエンドで暗号化します。

*これは日本語の簡易版です。すべての情報は[英語版 README](https://github.com/Sentrix-Group/srsendd#readme) にあり、内容が異なる場合は英語版が優先されます。誤訳を見つけたら[お知らせください](https://github.com/Sentrix-Group/srsendd/issues)。*

必要なのは 2 台の端末と、リンクまたは QR コードだけです。ファイルは端末から端末へ直接送られます。直接つながらない場合は、暗号化されたままリレーサーバーを経由します。リレーは中身を読めません。アプリかコマンドラインを使えば、同じ Wi-Fi 内ならインターネットがなくても送れます。

## ブラウザで使う

送信するときは https://srsendd.com/app/ を開きます。受信するときは、相手から届いたリンクを開きます。インストールは不要です。

## インストール

**Android:** [リリースページ](https://github.com/Sentrix-Group/srsendd/releases/latest)から `.apk` ファイルをダウンロードして開きます。確認画面が出たら、ブラウザからのインストールを許可してください。

**Linux と macOS**:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows**（PowerShell）:

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**Rust をお使いの場合:** この方法では自動更新されません。新しいバージョンにするには、もう一度実行してください。

```sh
cargo install srsendd --locked
```

公式のコマンドは、ここと srsendd.com にあるものだけです。コメント、チャット、メールに書かれたコマンドは実行しないでください。

## 使い方

```sh
srsendd send photos/   # チケットを表示して相手を待つ
srsendd recv <ticket>   # 内容を確認してから受信する
```

転送が途中で止まったら、受信側で同じ `recv` コマンドをもう一度実行するか、アプリで同じリンクを開き直してください。止まったところから再開します。

## 知っておきたいこと

- 初回起動時に、Windows がネットワークへのアクセスを許可するか確認します。自宅の Wi-Fi などのプライベート ネットワークで許可してください。
- ブラウザでは必ずリレーを経由するため、アプリやコマンドラインより遅くなります。転送中はページを閉じたり再読み込みしたりしないでください。
- アプリとウェブサイトの表示言語は、今のところ英語とインドネシア語だけです。
- iPhone アプリと、ウィンドウで使うデスクトップアプリはまだありません。

ライセンス: MIT または Apache-2.0 のどちらかを選べます。
