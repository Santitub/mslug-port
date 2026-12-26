<img src="crates/mslug-sdl/assets/icon.png" width="128" align="right" alt="">

# Metal Slug — port 1:1 a Rust

Metal Slug (Neo Geo MVS, 1996) reescrito en Rust, rutina a rutina, para que se
comporte **exactamente** como el original: los mismos frames, el mismo audio y las
mismas partidas con los mismos controles. Para Linux, Windows, macOS y Android.

**[English](README.md)** · [Descargar](../../releases/latest) · [Jugar](#jugar) ·
[¿Por qué no un emulador?](#por-qué-no-un-emulador) · [Más información](#más-información)

![El original y el port en paralelo](docs/images/comparison.gif)

Los mismos controles tres veces, en una escena en la que la recreativa se ralentiza. A
velocidad precisa, el port se ralentiza en los mismos frames que el original: todas las
imágenes son idénticas. A velocidad fluida no se ralentiza, y por eso se adelanta.

| Menú | Filtro CRT | Depurador |
|---|---|---|
| ![Menú](docs/images/menu.png) | ![Filtro CRT](docs/images/crt-filter.jpg) | ![Depurador](docs/images/debugger.png) |

> El juego no está incluido. Es un proyecto no oficial, sin relación con SNK.

## Jugar

Necesitas dos archivos tuyos: el romset de MAME del juego (`mslug.zip`) y la BIOS de
Neo Geo (`neogeo.zip`). Por favor, no preguntes dónde bajarlos.

1. **Descarga** el archivo de tu sistema desde [Releases](../../releases/latest) y
   descomprímelo. En Android, instala `metal-slug-android-universal.apk`.
2. **Ábrelo**: `mslug-sdl.exe` en Windows, `./mslug-sdl` en Linux y macOS, o la app en
   Android.
3. **Carga los dos archivos** con `CARGAR BIOS` y `CARGAR ROM` (en PC también puedes
   arrastrarlos a la ventana) y elige `JUGAR`. Se recuerdan para la próxima vez.

Cuando sale una versión nueva, el programa avisa al abrirlo y aparece `ACTUALIZAR` en
el menú. Se puede desactivar en los ajustes. Para comprobar una descarga a mano, cada
release lleva el SHA-256 de sus archivos en `SHA256SUMS.txt`.

Teclas: flechas, Z disparo, X salto, C granada, 5 moneda, Enter start, Esc menú. Los
mandos funcionan al conectarlos; con F1 se cambian los controles.

En PC, `mslug-sdl --original` ejecuta el programa original de tu ROM, interpretado, en
vez del port, para poder compararlos.

- **Windows** puede avisar de un programa desconocido: «Más información» > «Ejecutar
  de todas formas».
- **macOS** lo bloquea porque no está firmado: ejecuta
  `xattr -d com.apple.quarantine mslug-sdl` en su carpeta.
- **Linux**: hace falta una distribución de 2022 o posterior (glibc 2.35).

## ¿Por qué no un emulador?

Si solo quieres jugar a Metal Slug, un emulador lo hace bien. Esto es otra cosa: el
programa del juego como código fuente que se puede leer y cambiar.

- **Se puede leer**: cada rutina es una función de Rust con nombre, no código máquina
  del 68000.
- **Se puede cambiar**: es una base para mods. Los trucos, el arma y la dificultad son
  cambios en el propio juego.
- **Está comprobado**: cada rutina portada se compara con la original: memoria, vídeo,
  sonido y ciclos de CPU.
- **Se puede mirar por dentro**: un depurador (se compila con `./build.sh debugger`)
  muestra los objetos del juego mientras juegas, y deja parar, volver atrás y forzar
  cosas.
- **Es portable**: el mismo juego en PC y Android, con partidas en red entre ellos
  (beta).

El chip de sonido (YM2610) sigue emulado.

El port se ha hecho con ayuda de IA (Claude), dirigido y probado por Santitub. No hace
falta fiarse: cualquiera que tenga la ROM puede
[repetir la comparación con el original](README.md#reproducing-the-verification-from-scratch).

## Más información

El resto de la documentación está en inglés: [cómo funciona](README.md#how-it-works),
[opciones y ajustes](README.md#usage), [estado](PORT_STATUS.md) y
[cómo contribuir](docs/CONTRIBUTING.md).

Licencia [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE), a elegir; el material de
terceros está en [THIRD_PARTY.md](THIRD_PARTY.md).
