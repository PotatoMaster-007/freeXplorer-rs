# Compilar, instalar y probar

[English](../BUILDING.md) · **Español**

## Qué necesitas

Necesitas [Rust](https://rustup.rs) **1.95 o más reciente** (el egui 0.37 de la ventana lo pide) y un enlazador de C. En Linux
no hace falta nada más para compilar. Windows y macOS necesitan una cosa más cada uno por el montaje.

| | para compilar | para ejecutar |
|---|---|---|
| **Windows 10/11 x86_64; Windows 11 ARM64** | Visual Studio Build Tools (la carga de trabajo de C++) y [LLVM](https://github.com/llvm/llvm-project/releases) (`winget install LLVM.LLVM`), que los enlaces a WinFsp usan mientras compilan. Si la compilación no lo encuentra, pon `LIBCLANG_PATH` apuntando a su carpeta `bin` | el [Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist) 2015-2022 de la arquitectura correspondiente (x64 o ARM64; la mayoría de los PC ya lo tienen), un controlador gráfico con OpenGL 2, y [WinFsp](https://winfsp.dev) solo para montar (`winget install WinFsp.WinFsp`, o el botón *Install driver*) |
| **Linux** | `build-essential` (o el compilador y enlazador de C de tu distribución). No hacen falta las cabeceras de FUSE | FUSE 3 para montar (`sudo apt install fuse3`; el botón *Install driver* lo hace con apt, dnf, pacman o zypper). Para la ventana: OpenGL y las bibliotecas habituales de escritorio (`libxkbcommon`, `libgl1`, `libegl1`, y las de Wayland o X11, que cualquier escritorio ya tiene). Los botones *Browse...* usan el diálogo de archivos de tu escritorio (`xdg-desktop-portal`): sin él no hacen nada, y puedes escribir la ruta |
| **macOS** | las herramientas de línea de comandos de Xcode, [macFUSE](https://macfuse.github.io) y `pkg-config` (`brew install pkgconf`), porque la biblioteca de montaje busca macFUSE mientras compila | macFUSE, que necesita tu aprobación en Ajustes del Sistema y un reinicio |

WinFsp se carga al montar y no hace falta para arrancar el programa ni para nada más.

## Compilar

```
git clone https://github.com/TU-USUARIO/freeXplorer-rs   # tu fork
cd freeXplorer-rs
cargo build --release
```

Eso crea dos programas en `target/release/`:

- `freexplorer-rs` (`freexplorer-rs.exe`), el [programa de línea de comandos](CLI.md)
- `freexplorer-rs-gui`, la [ventana](GUI.md)

Para compilar solo uno: `cargo build --release -p freexplorer-rs` o `cargo build --release -p freexplorer-rs-gui`.
No hay instalador: los programas son archivos sueltos.

## Instalar

**Windows:** copia los dos `.exe` donde quieras.

**Linux,** para tu propio usuario, con la ventana en el menú de aplicaciones, su icono y el manual:

```
install -Dm755 target/release/freexplorer-rs-gui ~/.local/bin/freexplorer-rs-gui
install -Dm755 target/release/freexplorer-rs ~/.local/bin/freexplorer-rs
install -Dm644 packaging/freexplorer-rs-gui.desktop ~/.local/share/applications/freexplorer-rs-gui.desktop
install -Dm644 crates/fx-gui/assets/icon.png ~/.local/share/icons/hicolor/256x256/apps/freexplorer-rs.png
install -Dm644 man/freexplorer-rs.1 ~/.local/share/man/man1/freexplorer-rs.1
install -Dm644 man/freexplorer-rs-gui.1 ~/.local/share/man/man1/freexplorer-rs-gui.1
install -Dm644 man/es/man1/freexplorer-rs.1 ~/.local/share/man/es/man1/freexplorer-rs.1
install -Dm644 man/es/man1/freexplorer-rs-gui.1 ~/.local/share/man/es/man1/freexplorer-rs-gui.1
```

`~/.local/bin` tiene que estar en tu `PATH`. Usa `/usr/local/bin`, `/usr/share/applications`, `/usr/share/icons/...` y
`/usr/local/share/man/man1` (y `/usr/local/share/man/es/man1`) con `sudo` para instalarlo para todos los usuarios. Con
`LANG=es_ES.UTF-8`, `man freexplorer-rs` muestra la página en español.

### Arch Linux (PKGBUILD)

`packaging/arch/PKGBUILD` crea el paquete `freexplorer-rs-git` (el último commit del repositorio). Instala los dos programas en
`/usr/bin`, el ayudante en `/usr/lib/freexplorer-rs`, la acción de polkit, el menú, el icono, el manual y la documentación.

Desde un clon, sin editar nada (se compila lo que está en commit, no los cambios sueltos):

```
sudo pacman -S --needed base-devel git rust
cd packaging/arch
FREEXPLORER_REPO="file://$(git rev-parse --show-toplevel)" makepkg -si
```

Si usas `rustup` no instales `rust`: los dos paquetes chocan y `rustup` ya sirve. `makepkg --nocheck` se salta las pruebas. Se
desinstala con `sudo pacman -R freexplorer-rs-git`.

**Publicarlo en AUR.** AUR es un repositorio git aparte por paquete, con solo el `PKGBUILD` y el `.SRCINFO`:

1. En `PKGBUILD`, cambia `TU-USUARIO` por el dueño de tu repositorio y pon tu nombre en la línea `Maintainer`.
2. Con tu clave SSH registrada en tu cuenta de AUR:

```
git clone ssh://aur@aur.archlinux.org/freexplorer-rs-git.git aur-freexplorer
cp packaging/arch/PKGBUILD aur-freexplorer/
cd aur-freexplorer
makepkg -si                              # comprueba que compila desde tu repositorio
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "Primera versión"
git push
```

El `.SRCINFO` hay que volver a generarlo cada vez que cambie el `PKGBUILD`.

### AppImage

Cada etiqueta `v*` publica una AppImage para x86_64 y otra para ARM64. Para crearla en tu equipo hacen falta Rust, `curl` y
`sha256sum`:

```
packaging/appimage/build-appimage.sh
```

Compila los programas y deja `dist/freeXplorer-rs-<versión>-<arquitectura>.AppImage` con su `.sha256`. La primera vez descarga
`appimagetool` y el *runtime* de AppImage, en versiones fijadas y comprobando su SHA-256. Con `BIN_DIR=carpeta` usa programas ya
compilados.

La AppImage solo funciona en sistemas con una glibc igual o más nueva que la del equipo donde se compiló (las de *Releases* usan
2.35). No lleva dentro OpenGL, Wayland, X11 ni FUSE: usa los del sistema (`fusermount3` para arrancar y para montar).

| cómo se ejecuta | qué es |
|---|---|
| `./freeXplorer-rs-...AppImage` | la ventana |
| `./freeXplorer-rs-...AppImage cli <comando>` | la línea de comandos |
| un enlace a la AppImage llamado `freexplorer-rs` | la línea de comandos |

### Usarlo sin root (Linux)

Para la ventana lo más sencillo es **polkit**: al abrir un disco que tu usuario no puede leer, arranca con `pkexec` un programa
pequeño, `freexplorer-rs-helper`, que comprueba que el disco es el que la ventana dice (tamaño, serie, modelo), que no es el del
sistema y, para escribir, que no tiene nada montado; lo abre, le pasa el archivo abierto a la ventana y termina. La ventana nunca
se ejecuta como root.

- Necesita polkit y un **agente de autenticación** en la sesión, que es el que muestra la ventana de la contraseña. GNOME y KDE
  traen uno; en Hyprland u otros gestores de ventanas hay que instalarlo y arrancarlo (por ejemplo `hyprpolkitagent`).
- El paquete de Arch, la AppImage y el `tar.gz` de *Releases* ya incluyen el ayudante. Compilando a mano queda en
  `target/release/freexplorer-rs-helper`: tiene que estar junto a la ventana o en `../lib/freexplorer-rs/`.
- `packaging/io.github.freexplorer-rs.policy` (en `/usr/share/polkit-1/actions/`) hace que la contraseña se recuerde unos
  minutos. Solo vale para el ayudante instalado en `/usr/lib/freexplorer-rs/`; sin ella polkit pregunta igual, con un texto
  genérico y sin recordarla.
- La línea de comandos no lo usa.


Abrir un disco real necesita permiso sobre su archivo de dispositivo (`/dev/sdb`), y root lo tiene. No hace falta ejecutar
toda la ventana como root por eso. La otra forma, que sirve también para la línea de comandos, es udev: da acceso a un grupo al único disco que usas, añádete a él y arranca la ventana o la
línea de comandos como tu usuario. En Linux ninguna pide más. `packaging/70-freexplorer-rs.rules` es una plantilla, con todas
las reglas comentadas a propósito. La versión corta:

```
sudo groupadd --system xbox360
sudo usermod -aG xbox360 "$USER"          # y luego cierra sesión y vuelve a entrar
udevadm info --query=property --name=/dev/sdb | grep -E 'ID_SERIAL_SHORT|ID_VENDOR_ID|ID_MODEL_ID'
# pon el número de serie (o el fabricante y modelo del adaptador) en una regla del archivo, y luego
sudo install -m 644 packaging/70-freexplorer-rs.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=block
```

Ojo con lo que abres: quien esté en ese grupo puede leer y escribir cada byte del disco que cumpla la regla, así que haz que
coincida con tu disco Xbox (su número de serie) y no con todos los discos. El programa sigue negándose a tocar un disco con
sistemas de archivos montados, que toma por un disco del PC. `list --scan` solo mira dentro de los discos si es root, pero
`info disk:sdb` y todo lo demás funcionan con el grupo. El montaje pasa por FUSE, que un usuario normal puede usar
(`fusermount3`), con una carpeta de montaje que sea tuya.

## Comprobar tu compilación

Estas tres son lo que tiene que pasar para dar un cambio por hecho, y, según el [registro de cambios](../../CHANGES_REVIEW.es.md), las tres pasan (Rust 1.100 en Linux):

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Las pruebas son más de quinientas. Algunas conviene conocerlas:

- `fx-core` tiene una unidad simulada que solo acepta accesos de sectores de 4096 bytes (`StrictSectors`) y cuenta los que no
  están alineados, y pasa por ella el formateo, los archivos, `fsck`, `put` y `get`, las copias de seguridad y los cambios de
  prueba. La línea de comandos tiene el mismo tipo de unidad, entregada a los comandos reales (`put`, `get`, `mkdir`, `mv`,
  `rm`, `label`, `fsck`, `format`, `backup`, `restore`) por un gancho que solo existe en las pruebas, así que el programa
  que se prueba es el mismo que se distribuye.
- Una prueba daña volúmenes al azar (cadenas rotas, tamaños incorrectos, nombres imposibles, carpetas pisadas...) y
  comprueba que `fsck --fix` termina, no deja errores, no pregunta nada la segunda vez y conserva todos los archivos que el
  daño no tocó. Mira 120 volúmenes por defecto; `FX_REPAIR_SEEDS=20000 cargo test -p fx_core random_damage` mira 20000.
- Las pruebas que montan un volumen por FUSE solo cuentan donde se puede usar FUSE, y se saltan solas en otro caso.

**Cobertura.** Instala [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) (`cargo install cargo-llvm-cov`, más
`rustup component add llvm-tools-preview`) y ejecuta `scripts/coverage.sh`, o `scripts/coverage.sh --html` para un informe que
abrir en el navegador.

**Límites de `unsafe`.** Las compilaciones de Linux y macOS no contienen `unsafe` explícito del proyecto, algo que se exige con `#![deny(unsafe_code)]` y `#![forbid(unsafe_code)]` en la CLI. Windows todavía necesita una pequeña frontera FFI para solicitudes IOCTL de dispositivos, solicitudes de energía, IOCTL de archivos dispersos, llamadas de versión/descriptores de seguridad de WinFsp y la copia de un descriptor a un buffer propiedad de WinFsp. Las operaciones de nivel superior —enumerar unidades, consultar volúmenes, acceder al Registro, comprobar elevación, cargar DLL y solicitar UAC desde la GUI— ahora utilizan envoltorios seguros de `winsafe` y `winreg`. El `unsafe` restante está confinado a `fx-core/src/sparse.rs`, `fx-platform/src/windows.rs` y el módulo `fx-mount/src/winfsp/`; cada área lo habilita explícitamente, por lo que un `unsafe` nuevo en otro lugar no compila.

**Fuzzing.** `fuzz/` tiene objetivos de `cargo-fuzz` para el escáner, el lector de volúmenes y la reparación, el lector de
archivos de cambios y el lector de preferencias. Mira [fuzz/README.es.md](../../fuzz/README.es.md).

**Otros sistemas.** El CI compila, pasa Clippy y ejecuta las pruebas de todo el workspace en Linux, Windows y macOS
(x86_64 y ARM64), y en macOS instala antes macFUSE. Las pruebas que montan por FUSE se saltan solas donde no hay
`/dev/fuse`. Mira en la pestaña Actions si tu rama pasa: eso no sustituye usar el programa a mano en cada sistema.

**Con hardware real.** Las pruebas usan archivos de imagen y unidades simuladas.
[PHYSICAL_DISK_TEST_PLAN.md](../../PHYSICAL_DISK_TEST_PLAN.md) lista lo que todavía hay que probar con un disco real, en un
orden prudente.

## GitHub Actions

El repositorio tiene cuatro workflows en `.github/workflows/`. En un fork, activa Actions desde la pestaña **Actions** antes de esperar que se ejecuten. Consulta [GITHUB.md](GITHUB.md) para ver cómo trabajar con el fork y publicar versiones.

| Workflow | Cuándo se ejecuta | Comprobaciones o resultado |
|---|---|---|
| `ci.yml` | Push, pull request o ejecución manual | En Linux, Windows y macOS (x86_64 y ARM64): `cargo check`, Clippy, pruebas del workspace y prueba rápida de la línea de comandos. El formato (workspace y fuzzing) solo en Linux x86_64. |
| `fuzz.yml` | Pull request que toque el núcleo o el fuzzing, programación semanal o ejecución manual | Cuatro objetivos `cargo-fuzz` con AddressSanitizer: 60 s cada uno en pull request, 600 s cada semana y de 60 a 3600 s a mano. El corpus se guarda 7 días y las entradas que provocan fallos, 30. |
| `release.yml` | Al subir una etiqueta `v*` | Compila seis paquetes CLI/GUI para Linux x86_64/ARM64, Windows x86_64/ARM64, macOS Intel y Apple Silicon, y las AppImage de Linux x86_64 y ARM64 (en un contenedor Ubuntu 22.04). Cada archivo tiene su suma SHA-256 y se adjunta a una GitHub Release. |

La siguiente candidata del fork es `1.0.0-rc.3`; la etiqueta correspondiente es `v1.0.0-rc.3`. La `v` forma parte de la etiqueta de Git, no de la versión del workspace Cargo. El workflow comprueba que ambas versiones coincidan y marca como pre-release las etiquetas que contienen un guion. No reutilices la etiqueta `v1.0.0-rc.1`, que ya está publicada.

Las dos compilaciones de Linux usan Ubuntu 24.04 (glibc 2.39), por lo que podrían no funcionar en distribuciones con una glibc anterior. Los ejecutables de Windows no tienen firma Authenticode; los binarios de macOS no están firmados ni notarizados. Windows puede necesitar el Visual C++ Redistributable; WinFsp solo hace falta para montar. Linux necesita FUSE 3 y macOS necesita componentes macFUSE compatibles para montar. Una compilación correcta no valida el montaje en tiempo de ejecución, las escrituras en discos físicos ni el reconocimiento por la consola. Sigue el [plan de pruebas con discos físicos](../../PHYSICAL_DISK_TEST_PLAN.md).

## Si algo sale mal

| qué ves | qué hacer |
|---|---|
| la compilación no encuentra libclang (Windows) | instala LLVM y pon `LIBCLANG_PATH` apuntando a su carpeta `bin`. No hace falta para ejecutar el programa |
| falta `VCRUNTIME140.dll` | instala el Visual C++ Redistributable (mira la tabla de arriba) |
| un montaje falla con un mensaje del controlador | instala WinFsp / FUSE 3 / macFUSE (el botón *Install driver* lo hace donde puede) |
| `fusermount3: command not found`, o `/dev/fuse` no está permitido | instala `fuse3`; la ventana avisa cuando el usuario no tiene permiso para usar FUSE |
| «the system won't let this program open disk ...» | ejecútalo como administrador o con `sudo`, o da acceso a tu usuario con la regla de udev de arriba |
| *Browse...* no hace nada (Linux) | no hay `xdg-desktop-portal`; escribe la ruta |
| «refusing to open ... read/write: fsck found N structural error(s)» | el volumen está dañado: saca tus archivos (`get`) y luego usa `fsck --fix`, mejor con `--diff` antes |

## Cómo está organizado el código

| crate | qué es |
|---|---|
| `crates/fx-core` | los dispositivos de bloques, el volumen FATX (`fatx/`: lectura, escritura, `check`, `repair`, `undelete`), el formateador, la estructura y el escáner de discos Xbox 360 y de memorias USB (`usb.rs`), las copias de seguridad, la copia y extracción de archivos (`transfer.rs`, `extract.rs`), el rescate de discos que fallan (`rescue.rs`) y los cambios de prueba (`overlay.rs`, `changes.rs`). No sabe en qué sistema operativo está |
| `crates/fx-platform` | encuentra y abre los discos reales (Windows, Linux, macOS), instala el controlador de montaje y ata un disco a un archivo de cambios |
| `crates/fx-mount` | conecta un volumen con WinFsp, o con FUSE en Linux y macOS |
| `crates/fx-cli` | el comando `freexplorer-rs` |
| `crates/fx-gui` | la ventana, hecha con [egui](https://github.com/emilk/egui) |
| `fuzz/` | los objetivos de fuzzing y sus semillas (no forma parte del workspace) |
| `packaging/` | la plantilla de la regla udev y el archivo `.desktop` |
| `man/` | las páginas de manual (en inglés, y en español en `man/es/`) |

## Hecho con

Rust, con algunos crates específicos: `jiff` para las fechas FATX, `sha2` para los hashes, `lru`, `thiserror`, `getrandom` y `ctrlc` para el núcleo y la línea de comandos. La ventana está hecha con [egui](https://github.com/emilk/egui) mediante `eframe`, con `egui_extras` y `rfd` para la tabla y los diálogos de archivos. En Windows, el montaje usa WinFsp; el acceso seguro a las API de Windows y al Registro usa `winsafe` y `winreg`, mientras que `windows-sys` queda en los límites estrechos de FFI. En Linux y macOS el montaje pasa por FUSE con [`fuser`](https://crates.io/crates/fuser); `rustix` proporciona envoltorios seguros de llamadas al sistema y `plist` gestiona los detalles de los discos. En Linux el núcleo también usa `rustix` para pedirle al sistema que olvide lo que recuerda de un disco, de modo que una comprobación después de escribir lea lo que de verdad llegó. Los objetivos de fuzzing usan `libfuzzer-sys`, que no forma parte de lo que se compila para usar.
