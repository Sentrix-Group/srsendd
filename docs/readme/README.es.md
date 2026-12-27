<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

# srsendd

Envía archivos directamente a otro dispositivo. Sin nube, sin cuenta y con cifrado de extremo a extremo.

*Esta es una versión breve en español. La información completa está en el [README en inglés](https://github.com/Sentrix-Group/srsendd#readme), que es el que vale si hay diferencias. ¿Ves un error? [Avísanos](https://github.com/Sentrix-Group/srsendd/issues).*

Solo necesitas dos dispositivos y un enlace o código QR. Los archivos van directamente de uno a otro. Si no hay conexión directa, los datos pasan cifrados por un relay, que no puede leerlos. Con la aplicación o el programa de terminal también funciona sin internet, si los dos están en la misma red Wi-Fi.

## Úsalo en el navegador

Para enviar, abre https://srsendd.com/app/. Para recibir, abre el enlace que te mandaron. No hay que instalar nada.

## Instalación

**Android:** descarga el archivo `.apk` de la [página de versiones](https://github.com/Sentrix-Group/srsendd/releases/latest) y ábrelo. Cuando Android pregunte, permite instalar desde el navegador.

**Linux y macOS**:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**Con Rust:** así no se actualiza solo; ejecútalo otra vez para una versión más nueva.

```sh
cargo install srsendd --locked
```

Los únicos comandos oficiales son los de aquí y los de srsendd.com. No ejecutes comandos de un comentario, un chat o un correo.

## Uso

```sh
srsendd send photos/   # muestra un ticket y espera
srsendd recv <ticket>   # muestra el contenido, pregunta y recibe
```

Si la transferencia se corta, ejecuta otra vez el mismo comando `recv` en el dispositivo que recibe, o abre de nuevo el mismo enlace en la aplicación. Continúa donde se quedó.

## Conviene saber

- La primera vez, Windows pregunta por el acceso a la red. Permítelo en redes privadas, como el Wi-Fi de tu casa.
- En el navegador los datos siempre pasan por un relay, así que es más lento que la aplicación y la terminal. No cierres ni recargues la página durante la transferencia.
- Por ahora, la aplicación y el sitio web solo están en inglés e indonesio.
- Todavía no hay aplicación para iPhone ni aplicación de escritorio con ventana.

Licencia: MIT o Apache-2.0, a tu elección.
