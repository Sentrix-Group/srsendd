<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

# srsendd

Envie arquivos direto para outro dispositivo. Sem nuvem, sem conta e com criptografia de ponta a ponta.

*Esta é uma versão curta em português. As informações completas estão no [README em inglês](https://github.com/Sentrix-Group/srsendd#readme), que é o que vale se houver diferença. Achou um erro? [Avise a gente](https://github.com/Sentrix-Group/srsendd/issues).*

Você só precisa de dois dispositivos e um link ou QR code. Os arquivos vão direto de um para o outro. Se não houver conexão direta, os dados passam criptografados por um relay, que não consegue lê-los. Com o aplicativo ou o programa de terminal, também funciona sem internet se os dois estiverem na mesma rede Wi-Fi.

## Use no navegador

Para enviar, abra https://srsendd.com/app/. Para receber, abra o link que você recebeu. Não precisa instalar nada.

## Instalação

**Android:** baixe o arquivo `.apk` na [página de versões](https://github.com/Sentrix-Group/srsendd/releases/latest) e abra. Quando o Android perguntar, permita instalar pelo navegador.

**Linux e macOS**:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**Com Rust:** assim ele não se atualiza sozinho; execute de novo para uma versão mais nova.

```sh
cargo install srsendd --locked
```

Os únicos comandos oficiais são os daqui e os de srsendd.com. Não execute comandos de um comentário, chat ou e-mail.

## Como usar

```sh
srsendd send photos/   # mostra um ticket e espera
srsendd recv <ticket>   # mostra o conteúdo, pergunta e recebe
```

Se a transferência cair, execute de novo o mesmo comando `recv` no dispositivo que recebe, ou abra o mesmo link no aplicativo. Ela continua de onde parou.

## Bom saber

- Na primeira vez, o Windows pergunta sobre o acesso à rede. Permita em redes privadas, como o Wi-Fi de casa.
- No navegador, os dados sempre passam por um relay, então é mais lento que o aplicativo e o terminal. Não feche nem recarregue a página durante a transferência.
- Por enquanto, o aplicativo e o site estão só em inglês e indonésio.
- Ainda não há aplicativo para iPhone nem aplicativo de desktop com janela.

Licença: MIT ou Apache-2.0, você escolhe.
