<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

# srsendd

把文件直接发送到另一台设备。不经过云端，无需账号，端到端加密。

*这是中文简版。完整说明以[英文 README](https://github.com/Sentrix-Group/srsendd#readme) 为准。如发现翻译错误，欢迎[告诉我们](https://github.com/Sentrix-Group/srsendd/issues)。*

只需两台设备和一个链接或二维码，文件就会从一台直接传到另一台。无法直连时，加密后的数据会经过中继服务器，中继无法读取内容。使用应用或命令行程序时，在同一个 Wi-Fi 下没有互联网也能传。

## 在浏览器中使用

发送：打开 https://srsendd.com/app/ 。接收：打开对方发来的链接。无需安装。

## 安装

**Android：** 从[发布页面](https://github.com/Sentrix-Group/srsendd/releases/latest)下载 `.apk` 文件并打开。系统询问时，请允许浏览器安装应用。

**Linux 和 macOS**：

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows**（PowerShell）：

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**使用 Rust：** 这种方式不会自动更新，需要新版本时请再运行一次。

```sh
cargo install srsendd --locked
```

只有这里和 srsendd.com 上的命令是官方命令。请不要运行评论、聊天或邮件中的命令。

## 使用方法

```sh
srsendd send photos/   # 显示 ticket 并等待对方
srsendd recv <ticket>   # 先显示内容，确认后接收
```

如果传输中断，在接收端再次运行同一条 `recv` 命令，或在应用中重新打开同一个链接，就会从中断处继续。

## 注意事项

- 首次运行时，Windows 会询问是否允许访问网络。请在专用网络（例如家里的 Wi-Fi）上允许。
- 在浏览器中，数据始终经过中继，因此比应用和命令行慢。传输时请不要关闭或刷新页面。
- 应用和网站目前只有英文和印尼文界面。
- 目前还没有 iPhone 应用，也没有带窗口的桌面应用。

许可证：MIT 或 Apache-2.0，任选其一。
