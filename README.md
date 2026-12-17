<div align="center">

<img src="crates/luma-app/assets/brand.png" width="112" alt="Luma Music">

# Luma Music

**Un reproductor de música para PC, limpio, rápido y ligero.**
Escrito desde cero en Rust con [GPUI](https://www.gpui.rs).

[**Descargar**](../../releases/latest) · Windows · Linux

![Inicio](docs/screenshots/inicio.png)

</div>

## Qué es

Luma Music es una app de escritorio para escuchar música en streaming sin cuentas ni anuncios.
Su diseño es sencillo: una sala blanca y silenciosa donde solo brilla lo que señalas, con un
resplandor celeste. Arranca al instante y usa poca memoria.

## Funciones

- **Busca y escucha** canciones, álbumes, artistas, listas y vídeos musicales.
- **Inicio que aprende de ti**: mezclas diarias y «Porque escuchaste a…» a partir de lo que suena.
- **Letras sincronizadas** a pantalla completa.
- **Tu biblioteca**: favoritas, listas propias con portada y color, y carpetas de música del
  equipo importadas como listas.
- **Enlaces de YouTube**: pega el enlace de una canción o de una lista para escucharla o guardarla.
- **Sonido**: fundido entre canciones, volumen igualado, ecualizador, audio mono y elección de salida.
- **Reproductor mini** siempre visible y atajos de teclado.
- **Temas** Claro, Oscuro y Full Amoled (negro puro).
- **En español, inglés y portugués**, según el idioma del sistema.

## Capturas

| Búsqueda | Artista |
|---|---|
| ![Búsqueda](docs/screenshots/busqueda.png) | ![Artista](docs/screenshots/artista.png) |
| **Letra** | **Tema claro** |
| ![Letra](docs/screenshots/letra.png) | ![Tema claro](docs/screenshots/tema-claro.png) |

<div align="center">

**Full Amoled**

![Full Amoled](docs/screenshots/tema-amoled.png)

</div>

## Instalar

Descarga la última versión desde [Releases](../../releases/latest):

- **Windows 10/11**: descomprime `Luma-Music-Windows.zip` y abre `Luma Music.exe`.
  No hace falta instalar nada.
- **Linux**: descarga `Luma-Music-x86_64.AppImage`, dale permiso de ejecución y ábrelo:
  ```sh
  chmod +x Luma-Music-x86_64.AppImage
  ./Luma-Music-x86_64.AppImage
  ```
  Necesita Vulkan. Algunas distribuciones piden además `libfuse2` para abrir AppImages.

## Compilar

Necesitas [Rust](https://rustup.rs) estable. En Windows, además, las herramientas de C++ de
Visual Studio Build Tools con el SDK de Windows.

```sh
cargo run --release -p luma-app
cargo test
```

En Linux instala antes las dependencias del sistema; la lista está en
[`.github/workflows/release.yml`](.github/workflows/release.yml).

## Estructura

| Carpeta | Qué contiene |
|---|---|
| `crates/luma-core` | El núcleo sin interfaz: catálogo, audio, cola, biblioteca, recomendaciones, letras e idiomas |
| `crates/luma-app` | La interfaz con GPUI |
| `vendor/` | Dos piezas de GPUI para Windows con pequeños cambios: cursores propios y dibujo sin tarjeta gráfica |

## Atajos

| Tecla | Acción |
|---|---|
| Espacio | Reproducir o pausar |
| Ctrl + → / ← | Siguiente / anterior |
| Ctrl + L | Buscar |
| Alt + ← | Atrás |
| Ctrl + `+` / `-` / `0` | Zoom |
| Esc | Cerrar la letra, un menú o un diálogo |

## Licencia

[GPL-3.0](LICENSE). Luma Music no está afiliada a YouTube ni a Google.
