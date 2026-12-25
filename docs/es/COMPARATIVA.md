# Comparativa: FATX · FATXplorer · freeXplorer-rs original · esta versión

[English](../COMPARISON.md) · **Español**

Cuatro herramientas para trabajar con los discos de la Xbox 360 (FATX/XTAF) desde un PC, puestas lado a lado: qué hace
cada una, cómo lo hace, qué le falta, y qué no tiene ninguna. Revisada el 21 de diciembre de 2026 contra el código de
FATX, del original y de esta versión, y contra la página de FATX de la wiki de free60. Actualizada el 24 de diciembre de
2026: se añadió FATXplorer a partir de su información pública, se volvió a contrastar esta versión con su código y se
volvió a consultar free60. El 25 se revisaron los caracteres permitidos en un nombre y se anotaron las particiones de
caché, y se incorporó la 1.0.0-rc.3. Las columnas de FATX y del original son las de la revisión del 21.

- **FATX** es el proyecto de SourceForge de Christophe Duverger, versión 1.20 (4 de noviembre de 2026).
- **FATXplorer** es la aplicación de Eaton Works, de pago y de código cerrado. Se distribuye como 2.5 y como beta 3.0 (la
  que su autor recomienda). La última versión publicada al escribir esto es la 3.0.0.27459 (beta 37 hotfix 3,
  16 de noviembre de 2026).
- **freeXplorer-rs original** es el repositorio de GitHub `AlvaroEPena/freeXplorer-rs`, versión 1.0.0.
- **Esta versión** es este fork, versión 1.0.0-rc.3, con todo lo hecho hasta ahora (ver
  [CHANGES_REVIEW.md](../../CHANGES_REVIEW.md)).

## Cómo leer esto, y de dónde sale cada dato

| símbolo | significa |
|---|---|
| ✅ | lo tiene |
| 🟡 | lo tiene a medias o con limitaciones que se explican |
| ❌ | no lo tiene |
| ❔ | **no pude comprobarlo**: ni la documentación ni el código lo aclaran. No quiere decir que no exista |
| — | no aplica |

- **FATX:** leí su `README`, `TODO`, `BUGS`, `ChangeLog`, las páginas de manual de sus seis comandos (`fatx`, `fusefatx`,
  `mkfs.fatx`, `fsck.fatx`, `label.fatx`, `unrm.fatx`) **y su código fuente** (`src/` y `tests/`). **No lo compilé ni lo
  ejecuté** (pide C++26, FUSE 3 y Boost), así que lo que dice su columna es lo que sus manuales y su código muestran, no
  algo que haya visto funcionar.
- **FATXplorer:** **no lo instalé ni lo ejecuté, y no hay código que leer.** Su columna sale solo de lo que publica su
  autor: [información](https://fatxplorer.eaton-works.com/information/) (describe sobre todo la serie 2.x),
  [beta 3.0](https://fatxplorer.eaton-works.com/3-0-beta/), [descargas](https://fatxplorer.eaton-works.com/download/),
  [historial de versiones](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta) y sus
  anuncios. Ahí ✅ significa «el autor lo anuncia», no «comprobado».
- **Original:** leí su código fuente completo, lo compilé y ejecuté sus 225 pruebas (todas pasan) en Linux x86_64 con Rust
  1.100.1. Lo que marco ❌ en su columna lo comprobé en el código: no existe el comando, la opción ni el módulo.
- **Esta versión:** compilada con `--locked`; `cargo fmt --check` y `cargo clippy -D warnings` no dan avisos; sus 570
  pruebas pasan (datos de la revisión de esta candidata). Al actualizar la documentación solo se leyó el código, sin
  compilarlo ni ejecutarlo; sus atributos `#[test]` fuera de Windows suman 570. Todo lo que pongo ✅ está respaldado por
  pruebas o por el código. **Nada se probó con un disco real**; lo que el autor afirma haber probado en hardware (README)
  lo cito como suyo.
- **free60:** la página [FATX](https://free60.org/System-Software/Systems/FATX) de la wiki. Es una wiki de la comunidad,
  no una especificación oficial, y ella misma marca varios campos con `?`. La uso para contrastar los tres programas en
  la sección 6, no como verdad definitiva.

Todos los enlaces están reunidos en la [sección 9](#9-fuentes-y-enlaces).

## En una frase cada uno

- **FATX** es la herramienta de Linux de línea de comandos: montar con FUSE, formatear, etiquetar, comprobar y reparar, y
  recuperar borrados, con un buen trabajo de calidad de código (581 casos de prueba, sanitizadores, valgrind). No tiene
  ventana, ni copias de seguridad, ni soporte documentado para Windows o macOS.
- **FATXplorer** es la más amplia en funciones de consola: Xbox 360 y Xbox original, montaje en Windows, formateo,
  preparación de discos y SSD para consolas sin modificar, recuperación y gestión de contenido (estas dos, en la 2.5). Es
  de pago, cerrada y solo para Windows.
- **freeXplorer-rs original** es la alternativa multiplataforma con ventana: abrir discos duros e imágenes, copiar archivos,
  montar, formatear, copias de seguridad y restauración, y comprobar un volumen, en Windows y Linux, sin instalador. No
  abre memorias USB, unidades de memoria ni discos de kit, y su reparación se limita a liberar clústeres huérfanos.
- **Esta versión** parte del original y le añade puntos fuertes de FATX (reparar, recuperar
  borrados, probar cambios antes de escribirlos, abrir USB y unidades de memoria) más protecciones nuevas, y deja anotado
  lo que aún falta.

## 1. Identidad

|  | FATX 1.20 | FATXplorer (3.0 beta / 2.5) | freeXplorer-rs original 1.0.0 | Esta versión 1.0.0-rc.3 |
|---|---|---|---|---|
| Autor / origen | Christophe Duverger (SourceForge) | Eaton Works | AlvaroEPena (GitHub) | partiendo del original (AlvaroEPena) |
| Lenguaje | C++ (C++26, CMake 3.30) | .NET (la beta 3.0 usa .NET 10; la 2.5, .NET Framework); código no publicado | Rust | Rust (necesita 1.95 o más) |
| Licencia | GPL-3.0 | propietaria, código cerrado; prueba y licencia de pago único (25 USD); licencia solo para SSD Maker, 3 USD | GPL-3.0 | GPL-3.0 |
| Interfaz | solo línea de comandos (5 programas + `fatx` que los agrupa) | solo ventana (no vi documentado un modo de línea de comandos) | ventana (egui) y línea de comandos (`freexplorer-rs`) | ventana y línea de comandos |
| Instalación | compilar con CMake; `INSTALL` y paquetes de manual | aplicación descargable con actualizador y controlador de montaje; las betas caducan (la beta 37 hotfix 3, el 31 de marzo de 2027) | un ejecutable por programa, sin instalador | igual; con guía de instalación por sistema, regla `udev` y archivo `.desktop` |
| Sistemas | Linux con FUSE 3; Windows y macOS no documentados | solo Windows (7 SP1 o posterior) | Windows y Linux; macOS escrito pero sin ejecutar | Windows y Linux; macOS escrito, incluido en la CI, pero sin probar a mano en un Mac |
| Montaje | FUSE | controlador propio de Windows (discos virtuales) | WinFsp (Windows), FUSE (Linux), macFUSE (macOS) | igual que el original |
| Documentación | `README`, `INSTALL`, 6 páginas de manual | sitio web, anuncios, historial de versiones y base de conocimiento (en inglés) | solo `README.md` | `README`, guías de CLI, ventana y compilación, 2 páginas de manual, plan de pruebas físicas, registro de cambios, y todo en español e inglés |
| Integración continua | ❔ (el paquete trae scripts de cobertura y de análisis, pero no una configuración de CI) | ❔ | ❌ (no trae `.github`) | ✅ 4 workflows: CI (compila, Clippy y pruebas en seis plataformas), cobertura, fuzzing (en PR, semanal y manual) y Release para seis destinos |

## 2. Qué hace cada uno, área por área

### Qué puede abrir

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Disco duro de consola | ✅ (`--table hd`, por defecto) | ✅ de tienda y XDK | ✅ | ✅ |
| Imagen de disco o de una partición | ✅ (archivo normal, `--table file`) | ✅ (*Load Backup*; también crea y formatea archivos) | ✅ | ✅ |
| Memoria USB que preparó la consola | ✅ (`--table usb`; arreglado en 1.17) | ✅ (*Load USB Dir*) | ❌ | ✅ (carpeta `Xbox360` con los `Data0000...`) |
| Unidad de memoria (MU) | ✅ (`--table mu`) | ✅ (360 y Xbox original; las de 360 piden un controlador aparte) | ❌ | ✅ (reconocida; sin probar con una real) |
| Disco de kit de desarrollo | ✅ (`--table kit`) | ✅ (discos XDK) | ❌ | ✅ (reconocido; sin probar con uno real) |
| Forzar desplazamiento y tamaño | ✅ (`--offset`, `--size`; el tamaño solo con `--offset` o con una imagen) | ❔ | ❌ (`info` muestra los desplazamientos, pero no se pueden fijar) | ✅ (`--offset`, `--size`) |
| Nombres de partición | `sc gc se1 se2 xdv x1 x2` | nombres descriptivos en la ventana; incluye particiones XDK como `Partition3` y `MuEmulation0/1` | `content compat sysext sysext2` y alias (`syscache` y `gamecache` se muestran, pero no son FATX) | los dos juegos de nombres (`sc gc se1 se2 xdv x1 x2` y `content compat sysext sysext2 syscache gamecache dashboard`) |
| Sector de seguridad (serie y sectores que la consola puede usar) | ❌ (no lo lee) | ✅ lo lee, guarda copia, lo añade, borra o ignora | ✅ | ✅ |
| Disco con sectores de 4096 bytes | ❔ (su código usa bloques fijos de 512 bytes) | ✅ documentado (usa sectores de 4K para leer y escribir) | 🟡 (su capa de dispositivo completa sectores sueltos leyendo, cambiando y escribiendo; sin pruebas con una unidad de 4096) | ✅ probado con una unidad simulada (formato, copia, respaldo, cambios de prueba, `put` y `get` de la CLI) |
| Disco de Xbox original | ❔ | ✅ (3.0): de serie, XDK, con tabla de particiones (F y G) y memorias | ❔ | 🟡 abre volúmenes FATX *little-endian* de una imagen de partición o con `--offset`/`--size`; no reconoce la distribución del disco (E, C, X, Y, Z, F, G) |

### Archivos

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Explorador de archivos sin montar, en una ventana | ❌ (no tiene ventana) | ✅ vistas *Content* y *Recovery* (solo 2.5) | ❌ | ✅ *Browse...*: copiar hacia dentro y hacia fuera y borrar, con progreso, verificación y modo de prueba |
| Listar | por el montaje | por el montaje y las vistas de la 2.5 | ✅ `ls`, con `-l` | ✅ `ls`, con `-l` |
| Copiar del disco al PC | por el montaje | por el montaje; *Extract* en la 2.5 | ✅ `get` | ✅ `get`; salta carpetas dañadas que dan vueltas; modo tolerante con informe de sectores ilegibles |
| Copiar del PC al disco | por el montaje | por el montaje; *Add Content* (2.5) elige solo la carpeta de destino | ✅ `put` | ✅ `put`; `--dry-run`, y `--verify` que relee y compara SHA-256 |
| Crear carpeta, borrar, mover | por el montaje | por el montaje | ✅ `mkdir`, `rm -r`, `mv` | ✅ `mkdir`, `rm -r`, `mv` |
| Nombres de más de 42 caracteres | ✅ `--cutname` (trunca; puede repetir nombres) | 🟡 avisa del nombre no válido; sus notas dicen que hay que renombrar | ❌ | ✅ `--cutname` (acorta con un código del nombre completo, para que no se repitan) |
| Enlaces simbólicos del PC | ❌ (no implementa la operación `symlink` de FUSE) | ❔ | ❔ (el código no los trata aparte) | se saltan y se cuentan como fallo, nunca se siguen |

### Montaje

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Solo lectura | ✅ `-t` | ✅ (3.0) | ✅ (por defecto) | ✅ (por defecto) |
| Lectura y escritura | ✅ | ✅ | ✅ `--rw` | ✅ `--rw` |
| Letra de unidad (Windows) | — | ✅ | ✅ `--letter` | ✅ `--letter` |
| Carpeta de montaje (Linux/macOS) | ✅ | ❌ (solo Windows) | ✅ `--folder` | ✅ `--folder` (con comprobaciones de que se puede usar) |
| Todas las particiones a la vez | ❌ (una por montaje) | 🟡 varias a la vez; no vi documentado un «todas» | ✅ `all` | ✅ `all` |
| Propietario y permisos | ✅ `--uid --gid --mask` | — | ❌ | ✅ `--uid --gid --mask` |
| Opciones de FUSE (`-o`) | ✅ | — | ❌ | ✅ |
| Segundo plano | ✅ (por defecto se separa; `-f` lo evita) | ❔ | ❌ (se queda en primer plano; Enter o Ctrl+C desmontan) | ✅ `--background` con `--log` |
| Desmontar solo pasado un tiempo | ❌ | ❔ | ✅ `--hold` | ✅ `--hold` |
| Probar cambios sin escribir en el disco | ✅ `--diff` | ❔ (no lo documenta) | ❌ | ✅ `--diff`, y la ventana tiene modo de prueba |
| **Ver archivos borrados dentro del montaje** | ✅ `fusefatx -r` | ❔ (los muestra en su *Recovery View* de la 2.5) | ❌ | ❌ (ver las brechas, más abajo) |

### Formatear

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Crear un sistema de archivos | ✅ `mkfs.fatx` | ✅ *Formatting Tools* | ✅ `format` | ✅ `format` |
| Elegir partición | ✅ `-p` | ✅ | ✅ `--partitions` | ✅ `--partitions` |
| Disco entero como consola (todas las particiones) | 🟡 (por partición) | ✅ Xbox 360 y Xbox original (Cerbios y Titan incluidos) | ✅ `--all` (y `--whole`) | ✅ `--all` (y `--whole`) |
| Solo la partición de compatibilidad Xbox 1 | ✅ `-p x1` | ❔ | ✅ `--partitions compat` | ✅ |
| Tamaño de clúster | ✅ `-c` (en sectores de 512 bytes; el valor por defecto en particiones pequeñas puede ser menor de 4 KiB, ver sección 6) | ✅ configurable (en la partición E de Xbox original, fijo en 16 KB) | ✅ `--cluster-size` | ✅ `--cluster-size` (de 4 KiB a 64 KiB) |
| Etiqueta | ✅ `-l` | ✅ nombre del dispositivo (`name.txt`) | ✅ `--label` | ✅ `--label` |
| Limitar el tamaño de Content | 🟡 `--size` (solo con `--offset` o con una imagen) | 🟡 permite ajustar tamaños de partición (documentado sobre todo para Xbox original) | ✅ `--content-size` | ✅ `--content-size` |
| Ensayo sin escribir | ✅ `-t` | ❔ | ✅ `--dry-run` | ✅ `--dry-run` |
| Preguntas / automático | `-a`, `-n`, `-y` | asistente gráfico | pide escribir `disk N`; `--confirm`, `--yes` | pide escribir `disk N` o `yes`; `--confirm`, `--yes` |
| Imagen vacía para practicar | 🟡 formatea un archivo normal que ya exista (`--table file`); no vi un comando que lo cree | ✅ crea y formatea un archivo (beta 15) | ✅ `new-image` | ✅ `new-image` |

### Etiqueta del volumen

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Ver | ✅ `label.fatx` | ✅ | ✅ (la muestra `info` y la ventana) | ✅ `label` (y botón en la ventana) |
| Cambiar después de formatear | ✅ `label.fatx -l` | ✅ *Device Information* (2.5) | ❌ (solo se fija al formatear con `--label`) | ✅ `label` |

### Copias de seguridad

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Copia completa a un archivo | ❌ | ✅ *Device Backup/Restore* (2.5); las ediciones de pago copian además sector de arranque, FAT, datos o partición | ✅ `backup` | ✅ `backup` |
| Suma de comprobación y verificación | ❌ | ❔ | ✅ `.sha256`, comprobada al restaurar | ✅ igual, y relee la copia tras vaciar la caché del sistema |
| No guarda las partes vacías | ❌ | ❔ | ✅ (`--no-sparse` para guardarlas) | ✅ (`--no-sparse` para guardarlas) |
| Restaurar a otro disco | ❌ | ✅ (no documenta requisitos de tamaño) | ✅ `restore`, `--keep-header`; exige que el destino no sea menor | ✅ igual |
| Disco que falla: seguir y avisar | ❌ | 🟡 *Recovery Mode* (3.0) intenta sortear el daño para cargar el disco; no documenta copias marcadas como incompletas | ❌ | ✅ `--tolerate-read-errors` en dos pasadas, informe de sectores ilegibles, copia marcada como incompleta, tope de lo ilegible |
| Imagen reanudable de un disco que falla (mapa, reintentos, lectura inversa) | ❌ | ❔ (no documenta una imagen reanudable) | ❌ | ✅ `rescue`, con mapas en el formato de GNU ddrescue |
| Entre unidades de 512 y de 4096 | ❌ | ❔ | 🟡 (el código trata sectores sueltos; sin pruebas que lo cubran) | ✅ probado en los dos sentidos |

### Comprobar y reparar

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Comprobar sin cambiar nada | ✅ `fsck.fatx -t` | 🟡 *Problems and Warnings* (2.5) lista problemas; no documenta un `fsck` completo | ✅ `fsck` | ✅ `fsck` |
| Reparar | ✅ `fsck.fatx` (corrige lo que encuentra; el manual no lista qué) | ❔ no documenta reparar la FAT (sí restaurar tablas de particiones de Xbox original) | 🟡 `fsck --fix` solo libera los clústeres huérfanos; lo demás lo avisa pero no lo arregla | ✅ `fsck --fix`, preguntando cada reparación |
| Modo automático | ✅ `-a` (y `-y`, `-n`) | ❔ | ❌ (`--fix` es todo o nada) | ✅ `--auto` (solo lo que no pierde nada); `--yes`; `--no` |
| Cadenas rotas, tamaños, clústeres compartidos | ✅ (en general) | ❔ | ❌ (los detecta, no los repara) | ✅ cortar, fijar tamaño, copia propia, vaciar |
| Clústeres que no son de nadie | 🟡 `unrm.fatx` recupera cadenas perdidas de la FAT (`--nofat` lo desactiva); el `TODO` de FATX dice que `fsck` aún no escanea todos los bloques para encontrar entradas perdidas | ❔ | 🟡 los libera (los pierde) | ✅ se mueven a `lost_found` como `FILE000`...; liberarlos es una opción aparte y nunca automática |
| Carpeta ilegible (entradas con nombre imposible) | ❔ | ❔ | ❌ (solo avisa de que no puede leerla) | ✅ marcar las entradas como borradas |
| Carpeta ilegible que no se salva | ❔ | ❔ | ❌ | ✅ sacarla del árbol conservando sus clústeres y una nota en `lost_found/README.txt` |
| Carpeta con más de 4096 entradas | ❔ | ✅ admite más de 4096 si el tamaño de clúster lo permite (beta 20) | ❌ | ✅ terminarla tras las 4096 que lee la consola |
| Desactivar la comprobación de la FAT | ✅ `-f` | ❔ | ❌ | ❌ |
| Pruebas de reparación con daños al azar | ❔ | ❔ | ❌ | ✅ hasta 20.000 volúmenes dañados por prueba |

### Recuperar archivos borrados

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Buscar borrados | ✅ `unrm.fatx` | ✅ *Recovery View* (2.5), gratis | ❌ | ✅ `recover` |
| Cómo adivina los clústeres | ✅ desde el primero, los libres hasta llegar al tamaño; la fecha manda (`--nodate` lo quita) | ❔ | — | ✅ lo mismo, y un archivo y otro se comparan sin quitarle clústeres a ninguno |
| Dice lo seguro que está de cada uno | ❔ (el manual no habla de niveles) | 🟡 comprueba a petición si un elemento se sobrescribió | — | ✅ `intact`, `scattered`, `contested`, `lost` |
| Recuperar a una carpeta del PC | ✅ `--local` (no escribe en el disco) | ✅ | — | ✅ `--extract`, con un informe de lo que vale cada archivo |
| **Restaurar en su sitio dentro del volumen** | ✅ (por defecto en `unrm`) | ❔ | — | ✅ `--restore` (solo intactos; `--uncertain` para el resto) |
| Incluir cadenas de clústeres sueltas | ✅ (`--nolost` lo quita) | ❔ | — | ✅ (`--no-leaked-chains` lo quita) |
| No escribe en el disco al buscar y extraer | solo con `-l` o `-t` | ❔ | — | ✅ (solo escribe `--restore` o *Put back*) |
| Recuperación desde una ventana | ❌ (no tiene ventana) | ✅ (2.5; la beta 3.0 aún no la trae) | ❌ | ✅ *Recover...*: marcar, filtrar, copiar o devolver |
| Entra en bucle con carpetas que se apuntan a sí mismas | ❔ | ❔ | — | ✅ corregido (antes sí) |

### Probar los cambios antes de escribirlos

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Archivo de cambios aparte (`--diff`) | ✅ en todos sus programas (el disco no se toca) | ❔ (no lo documenta) | ❌ | ✅ en todos los comandos |
| Ver qué cambiaría | ❔ (no encontré ningún programa que lo revise) | ❔ | ❌ | ✅ `diff list` (añadido, cambiado, quitado) |
| Aplicarlo al disco | ❔ (no encontré ningún programa que lo aplique) | ❔ | ❌ | ✅ `diff apply`, tras una copia verificada de todo el disco; se puede reanudar si se corta |
| Descartarlo | ❔ | ❔ | ❌ | ✅ `diff discard` |
| Sirve para el mismo disco por otro puerto o adaptador (512/4096) | ❔ | ❔ | ❌ | ✅ |
| Deshacer lo aplicado | ❔ | ❔ | ❌ | ✅ `diff undo`: solo los bloques escritos, desde la copia previa |

### Seguridad

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Se niega a escribir en el disco del sistema o con volúmenes montados | ❔ | 🟡 omite los discos del sistema al detectar y formatear | ✅ (`--allow-pc-disk` lo salta) | ✅ igual |
| Hay que escribir el nombre del disco para borrar | ❔ (pregunta antes; `-y`, `-n` y `-a` responden por ti) | ❔ | ✅ | ✅ |
| Se niega a escribir en un volumen con errores estructurales | ❔ | ❔ | ❌ | ✅ (copiar datos fuera sigue permitido) |
| Salida para scripts (JSON) | ❔ (los manuales no la mencionan) | ❔ | ❌ | ✅ `--json` en `list`, `info`, `fsck` y `diff list` |
| Códigos de salida | suma de condiciones (0, 8, 16, y los de FUSE) | — | 0, 1, 2 y 130 | 0, 1, 2 y 130 |

### Calidad del código y de las pruebas

|  | FATX | FATXplorer | Original | Esta versión |
|---|---|---|---|---|
| Pruebas | ✅ 581 casos (googletest, 9 archivos en `tests/`) y guiones de integración | ❔ (código cerrado) | ✅ 225 (núcleo 158, CLI 27, plataforma 22, ventana 14, montaje 4) | ✅ 570 (núcleo 355, CLI 106, montaje 31, plataforma 30, ventana 48) |
| Análisis de memoria y concurrencia | ✅ cobertura, código muerto, sanitizadores, memcheck, helgrind, drd | ❔ | n.a. (Rust) | n.a. (Rust) |
| Código `unsafe` | n.a. (C++) | ❔ | 25 bloques, también en Linux y macOS; sin `forbid`/`deny(unsafe_code)` | 10 bloques, todos solo de Windows y aislados; el resto de los crates lo prohíbe el compilador (`forbid`/`deny(unsafe_code)`) |
| Fuzzing | ❔ | ❔ | ❌ | ✅ `cargo-fuzz`: escáner, volumen (con reparación), lector de cambios y de preferencias; encontró y corrigió un bucle real |
| Disco que falla / corte de luz simulados | ❔ | ❔ | ❌ | ✅ |
| Sectores de 4096 simulados | ❔ | ❔ | ❌ | ✅ |
| Cobertura de pruebas medida | ✅ (`generate_coverage.py`) | ❔ | ❌ | ✅ (`scripts/coverage.sh` y el workflow `coverage.yml`) |
| Probado en hardware real | ❔ | ✅ uso real amplio; sus notas corrigen discos y adaptadores concretos | lo afirma el autor, en parte (ver su README) | lo afirma el autor, en parte; **esta revisión no probó nada en hardware** |

## 3. Lo que otros hacen y esta versión aún no

Brechas honestas, para no dar por hecho que esta versión lo cubre todo.

### FATX

1. **Ver los archivos borrados dentro del montaje** (`fusefatx -r`): los borrados aparecen en una carpeta, de solo lectura,
   y se copian con el explorador de archivos. Aquí `recover` y la ventana los listan y los extraen, pero el montaje no los muestra.
2. **Elegir por línea de comandos cómo se recupera** (`--nodate`: no dar preferencia a las fechas; `--nofat`: no recuperar
   cadenas perdidas de la FAT; `--nolost`: no conservar cadenas perdidas). Aquí hay `--no-leaked-chains` pero no el control
   de fechas.
3. **Desactivar la comprobación de la FAT** en `fsck` (`-f`), útil si la FAT es lo que está dañado y se quiere ver el resto.
4. **Responder `no` a todo de una vez** (`-n`) en el formateo: aquí hay `--yes` y la confirmación escrita, pero no el `-n`.
5. **Código de salida compuesto** por sumas (8 operativo, 16 uso), que permite distinguir causas en un guion.
6. **Un solo hilo (`-s`) y depuración de FUSE (`-d`)** en el montaje.
7. **Revisión de calidad de memoria** (valgrind, helgrind, drd, sanitizadores). En Rust casi todo no aplica: esta versión
   tiene 10 bloques `unsafe`, todos de Windows y en módulos aislados que no han pasado por sanitizadores.

### FATXplorer (según su información pública)

1. **Xbox original completa:** discos de serie, XDK y con tabla de particiones, memorias, formateo (Cerbios y Titan
   incluidos), bloqueo y desbloqueo del disco y restauración de la tabla de particiones.
2. **Formatos XL de hasta 16 TB**, que requieren consola modificada. Aquí un disco duro de 360 se ve como mucho hasta 2 TiB.
3. **Particiones de caché de la 360 cuando están en FATX** (depende del juego que las creó). Aquí `syscache` y `gamecache`
   de un disco duro se dan por no FATX y no se mira si tienen firma `XTAF` (pendiente, sección 5).
4. **Vista de contenido** (2.5): lee los paquetes (nombre, miniatura, gamertag), coloca cada uno en su carpeta y limpia
   cachés y carpetas vacías.
5. **Salud del disco:** datos SMART y aviso de disco que falla.
6. **XDON:** acceso por red al disco que sigue dentro de la consola.
7. **HDD Maker y SSD Maker:** cambian el firmware de ciertos discos WD y SSD para que una consola sin modificar los acepte.
8. **Sector de seguridad:** guardarlo, añadirlo, borrarlo o ignorarlo. Aquí solo se lee (y `restore --keep-header` lo
   conserva).
9. **Precargar contenido al formatear** desde un zip o una carpeta.
10. **Herramientas de bajo nivel** (2.5): sectores, clústeres, copia de la FAT o del sector de arranque y análisis de
    fragmentación (de pago).

Al revés, su material público no documenta Linux ni macOS, línea de comandos, un modo de prueba con revisión, copias con
suma de comprobación, imágenes reanudables de un disco que falla ni reparación de la FAT.

## 4. Lo que esta versión añade

Comprobado en el código del original y en los manuales y el código de FATX. Entre paréntesis, quién más lo tiene. «Los
otros dos» son FATX y el original: FATXplorer queda fuera de esta lista porque su código no se puede comprobar (mira la
sección 3; por ejemplo, también abre memorias USB y recupera desde una ventana).

- **Abrir memorias USB, unidades de memoria y discos de kit** (FATX también; el original no los abre).
- **Probar cambios** con revisión (`diff list`), aplicación detrás de una copia verificada y reanudable (`diff apply`), y
  descarte (`diff discard`), con identidad del disco que no depende del puerto ni del adaptador (FATX tiene `--diff`, pero
  no encontré nada para revisar ni aplicar el archivo; el original no tiene nada de esto).
- **Reparación con rescate**: marcar entradas imposibles, terminar carpetas de más de 4096 entradas, sacar una carpeta
  ilegible conservando todo lo que había en `lost_found` y dejar una nota; con pruebas de daños al azar (FATX también
  repara, pero su manual no dice qué; el `fsck --fix` del original solo libera clústeres huérfanos).
- **Recuperar borrados con niveles de confianza** y un informe por archivo, sin escribir nunca en el disco (FATX recupera,
  sin niveles; el original no recupera).
- **Recuperar desde una ventana**, y restaurar solo lo que se marque, ensayándolo antes si se quiere con el modo de prueba
  (ninguno de los otros dos).
- **`rescue`**, una imagen reanudable al estilo `ddrescue`, y **`diff undo`** para deshacer lo aplicado (ninguno de los otros dos).
- **Copias de seguridad que toleran un disco que falla**, marcadas como incompletas, y restauración que se niega a clonar
  una copia incompleta sin que se acepte (ninguno de los otros dos).
- **`get` tolerante a sectores ilegibles**, con el sector pedido una sola vez (ninguno de los otros dos).
- **`put --verify`**, que relee y compara cada archivo con su SHA-256 y revisa el volumen desde cero (ninguno de los otros
  dos).
- **Negarse a escribir en un volumen con errores estructurales**, dejando copiar datos hacia fuera (el original no; en FATX
  no lo comprobé).
- **Todo probado con sectores de 4096** (unidad simulada) y entre adaptadores de 512 y de 4096 (ninguno de los otros dos).
- **Montaje en segundo plano, con propietario, permisos y opciones de FUSE** (FATX también; el original no).
- **Cambiar la etiqueta de un volumen ya formateado** con `label` (FATX también; el original solo la fija al formatear).
- **Un explorador de archivos en la ventana**, que copia y borra sin montar (ninguno de los otros dos).
- **Una guía de compilación, de la ventana y de la línea de comandos** en español e inglés, y un plan de pruebas físicas
  (ninguno de los otros dos).
- **Fuzzing, integración continua y medición de cobertura** (ninguno de los otros dos; FATX tiene scripts de cobertura y
  de análisis, pero no una configuración de CI en el paquete).

## 5. Funciones aún no implementadas, por proyecto

### FATX: su propio `TODO`

| punto del `TODO` | ¿lo tiene el original? | ¿lo tiene esta versión? |
|---|---|---|
| Escanear todos los bloques en `fsck` para encontrar entradas perdidas | ❌ | ❌ (mueve a `lost_found` las cadenas de clústeres que no son de nadie, pero no busca entradas de directorio sueltas por todo el disco) |
| Paralelizar el escaneo del arranque | ❌ | ❌ (los recorridos son secuenciales) |
| Operaciones por transacciones | ❌ | 🟡 `diff apply` es reanudable y hay pruebas de cortes de luz, pero la escritura normal del volumen no tiene barreras entre datos, FAT y entradas (pendiente) |
| `defrag.fatx` (desfragmentar) | ❌ | ❌ |
| `resize.fatx` (cambiar el tamaño de una partición) | ❌ | ❌ |

### FATXplorer: lo que su autor deja ver como pendiente

No publica una lista de tareas. Lo que sí dice: la beta 3.0 todavía no trae las vistas *Toolkit*, *Content* ni
*Recovery* (para eso remite a la 2.5), y «desfragmentar todo el dispositivo» aparece como un hueco reservado.

### Esta versión: lo que queda de su lista de trabajo

| punto | estado |
|---|---|
| Ayudante con privilegios (polkit/`pkexec`) para la ventana | pendiente (el grupo y la regla `udev` cubren la necesidad) |
| Orden de escritura del volumen con barreras y bloques de 4096 | pendiente |
| En la ventana: `fsck --fix`, crear carpetas, mover, renombrar y copiar tolerando sectores ilegibles | pendiente |
| Posible integración con [xdvdfs](https://github.com/antangelo/xdvdfs) para discos de juego de Xbox clásico y Xbox 360 | por estudiar (añadido el 24 de diciembre; mira abajo) |
| Abrir en solo lectura las cachés (`syscache`, `gamecache`) de un disco duro de 360 cuando contengan FATX | pendiente (añadido el 25 de diciembre; mira abajo) |

#### Posible integración con xdvdfs

xdvdfs es un proyecto en Rust, con licencia MIT (compatible con la GPL-3.0 de este fork), que ofrece una biblioteca
(`xdvdfs-core`) y una herramienta de línea de comandos para imágenes XDVDFS/XISO: listar, extraer, sacar sumas y
empaquetar. Desde la versión 0.8.2 conoce además los desplazamientos XGD2 y XGD3 de las imágenes de Xbox 360.

XDVDFS es el sistema de archivos de los **discos ópticos de juego**, no el de los discos duros (FATX/XTAF). La integración
sería un complemento: no cambia cómo se leen los discos duros. Ideas, de menor a mayor alcance:

1. Abrir una imagen ISO/XISO como origen de solo lectura, para listar y extraer (`ls`, `get`).
2. Copiar el contenido de una imagen directamente a un disco FATX, sin extraerlo antes al PC, con `--verify`.
3. Mostrar la imagen en la ventana, como ahora se hace con las copias de seguridad.
4. Crear una XISO a partir de una carpeta de un disco.

Antes de empezar: su autor avisa de que la API no es estable (versiones 0.x), así que hay que fijar la versión; los
ejemplos usan una API asíncrona y habría que ver cómo encaja con este código, que no la usa; y los nombres y tamaños de
cada imagen deben pasar las mismas comprobaciones que un `put` (42 caracteres, caracteres válidos, menos de 4 GiB).

#### Particiones de caché de un disco duro de 360

Hoy `syscache` (desde `0x80000`, 2 GiB) y `gamecache` (de `0x80080000` a `0x10C080000`) se marcan como SFCX, que es como
las nombra free60, y ni siquiera se lee su firma. Pero pueden contener volúmenes FATX: FATXplorer las explora cuando están
formateadas así (depende del juego que las creó), y el proyecto [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) anota que un disco modificado
puede tener FATX ahí.

Qué habría que hacer:

1. Leer la firma `XTAF` y comprobar que la geometría tiene sentido.
2. Si la tiene, abrir el volumen solo para lectura (`ls`, `get`); si no, mostrar que no es FATX.
3. No formatear ni escribir en ellas hasta probarlo con un disco real. `format --all` ya no las toca.

Cómo mirarlo hoy, sin escribir nada: `freexplorer-rs info <disco> --find-volumes` lee todo el disco y lista cada firma.
Un `XTAF` entre `0x80000` y `0x10C080000` cae en las cachés, aunque una firma sola no garantiza que haya un volumen.

Por confirmar con un disco real: si el volumen empieza al principio de cada región o más adentro, y cuánto mide. El tamaño
importa, porque decide dónde empiezan los datos.

### El original: lo que tiene y lo que no

Ya comprobado en su código (antes de esta revisión solo se conocía su README):

- **Tiene:** `list`, `info`, `fsck` (con `--fix`, que libera clústeres huérfanos), `ls`, `get`, `put`, `mkdir`, `rm`, `mv`,
  `format` (con `--label`, `--cluster-size`, `--content-size`), `new-image`, `backup`, `restore` y `mount` (con `--rw`,
  `--letter`, `--folder`, `--hold`, `all`).
- **No tiene:** memorias USB, unidades de memoria ni discos de kit; `--offset` y `--size`; un comando `label`; `--uid`,
  `--gid`, `--mask`, `-o` ni `--background` en el montaje; `--cutname`; el archivo de cambios (`--diff`); `recover`;
  copias ni `get` tolerantes a errores de lectura; reparaciones más allá de liberar clústeres; fuzzing ni integración
  continua.

## 6. Diferencias de formato en disco: free60, FATX, FATXplorer y esta versión

Lo que escribe cada programa en el disco no es igual en todo. Esta tabla contrasta lo que dice la wiki de free60, lo que
hace el código de FATX 1.20, lo poco que se sabe de FATXplorer por sus notas de versión y lo que hace esta versión. **Es
lectura de código, de una wiki y de notas: ninguna columna se comprobó contra un disco real.**

| punto | free60 | FATX 1.20 | FATXplorer | esta versión |
|---|---|---|---|---|
| Mes y día de una fecha | "mismo formato que FAT" (mes 1–12, día 1–31) | guarda mes−1 y día−1 | ❔ | como FAT |
| Segundos de una hora | "bits 4–0 los segundos", en formato FAT (en FAT, unidades de 2 s; la wiki no lo detalla) | 0–31 tal cual, sin multiplicar | ❔ | unidades de 2 s, como FAT |
| Qué campo es cuál | `0x34` creación, `0x38` última escritura, `0x3C` último acceso | `0x34` creación, **`0x38` acceso, `0x3C` escritura** | ❔ (la beta 3 corrigió fechas desfasadas unas horas) | como free60 |
| Tamaño de clúster mínimo | la consola rechaza el volumen si el clúster mide menos de 4 KiB (de 4 KiB a 64 KiB) | su `mkfs` elige clústeres de 512 B a 2 KiB en particiones pequeñas | al cargar acepta cualquier potencia de 2 de sectores por clúster (beta 20) | al formatear, de 4 KiB a 64 KiB; al abrir, potencias de 2 de 512 B a 64 KiB |
| Caché de sistema de una unidad de memoria | SFCX | la trata como FATX | ❔ (detecta unidades sin esa partición) | la trata como FATX (sin probar con una unidad real) |
| FAT de 16 o de 32 bits | 16 bits si `L/spc + 1 < 0xFFF0` | 16 bits si `L/spc < 0xFFF0` (sin el `+1`) | ❔ | como free60 |
| Tamaño de la FAT y dónde empiezan los datos | `round_up(max_clusters × entrada, 0x1000)` | da el mismo resultado | ❔ | como free60 |
| Caracteres permitidos en un nombre | letras, dígitos y `$ . _` y espacio observados en discos reales | letras, dígitos, espacio, `!#$%&'()-.@[]^_{}~` y el acento grave | ❔ | el mismo conjunto que FATX; coincide en ASCII con el kernel de la 360 (mira abajo) |
| Límites: 42 caracteres de nombre, 240 de ruta, 4096 entradas por carpeta, menos de 4 GiB por archivo | ✅ | solo el de 42 caracteres, que yo viera | admite carpetas de más de 4096 si el clúster lo permite; lo demás ❔ | ✅ los cuatro |
| Sector de seguridad (`0x2000`): serie, firmware, modelo y sectores | serie `0x0`, firmware `0x14`, modelo `0x1C`, sectores `0x58` | no lo lee | lee y gestiona el sector; no publica qué campos usa | lee serie y sectores; no el firmware ni el modelo |
| Cabecera de `Data0000` en una USB (ID `0x228`, certificado `0x23C`, tamaño `0x240`, velocidades `0x248`/`0x24A`) | ✅ describe todos | ❔ no lo comprobé | 🟡 *Configuration Data Tools* (2.5): ID, índice de rendimiento y si la formateó una consola o la fábrica | lee solo el tamaño |
| Cachés de un disco duro (`syscache`, `gamecache`) | SFCX | ❔ | las explora cuando están en FATX | se dan por no FATX y no se abren (pendiente, sección 5) |
| Desplazamientos en una USB y cabecera de un disco de kit | los documenta | de ahí se tomaron los de esta versión | ❔ | coinciden con free60 |

Qué sacar de esto:

1. **No copiar de FATX el tratamiento de fechas ni el orden de los campos `0x38`/`0x3C`.** En ambos puntos FATX contradice
   a free60, y esta versión sigue a free60. El FATX de SourceForge puede estar equivocado, o la wiki puede estarlo, o la
   consola puede hacer algo distinto a las dos. Lo que lo zanja es comparar las fechas de una memoria USB que formateó y
   llenó una consola real (`ls -l` aquí frente a lo que enseña el panel de la consola).
2. **Tamaño de clúster:** esta versión ya evita el problema; es una razón más para no copiar la elección de clúster de
   `mkfs.fatx` en particiones pequeñas.
3. **Unidades de memoria:** si la caché de sistema es SFCX y no FATX, `format --all` sobre una unidad de memoria estaría
   escribiendo una cabecera `XTAF` donde la consola espera otra cosa. Hay que probarlo con una unidad real o dejar esa
   partición fuera del formateo.
4. **Carpetas de más de 4096 entradas:** free60 y esta versión ponen el tope en 4096; FATXplorer dice admitir más cuando
   el clúster lo permite. Aquí una carpeta así no se puede leer, y `fsck --fix --yes` aceptaría cortarla tras la entrada
   4096. En un disco escrito con FATXplorer, pasa primero `fsck` sin `--fix` y no respondas con `--yes`.

### Caracteres permitidos en un nombre: el valor para un disco duro de 360

De 1 a 42 caracteres de esta lista, sin que el nombre sea `.` ni `..`:

```
Permitidos:  A-Z  a-z  0-9  espacio  ! # $ % & ' ( ) - . @ [ ] ^ _ ` { } ~
Prohibidos:  " * + , / : ; < = > ? \ |   y los caracteres de control (0x00-0x1F)
```

**Es lo que este programa ya exige al escribir** (`fatx/name.rs`), así que no hay que cambiarlo. En qué se apoya, de más a
menos peso para una 360:

1. [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) lo sacó por ingeniería inversa de un kernel de 360 (de kit de desarrollo, versión 16547),
   que guarda un mapa de bits de caracteres prohibidos: vale todo lo imprimible salvo los trece de arriba. Es trabajo de
   terceros, no documentación de Microsoft.
2. [aerosoul94](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), autor de FATXTools (recuperación de discos de Xbox y 360), da los mismos prohibidos y además
   acepta los bytes 127 a 255.
3. Una [prueba sobre el kernel de la Xbox original](https://github.com/jmherren726/xiso-cartographer/pull/24) rechaza los mismos trece y 40 bytes altos concretos. No es
   una 360.
4. free60 solo recoge los caracteres que se han visto en discos, que son menos.

**Lo que no está claro son los bytes `0x7F` a `0xFF`** en una 360. Lo prudente es no escribirlos, como ahora, y no tomarlos
por daño al leer. Hoy se listan y `fsck` solo avisa, pero `recover` descarta las entradas borradas cuyo nombre tenga
cualquier carácter fuera de la lista, así que un archivo así no aparecería. Se puede confirmar con un disco real: si `fsck`
avisa de un nombre que escribió la propia consola, ese carácter es válido.

## 7. Lo que no tienen las herramientas abiertas, y convendría

Son **propuestas**, no compromisos ni cosas que ya estén decididas. Las que FATXplorer ya cubre lo indican. Ordenadas por lo que creo que aportan más por el
esfuerzo; ninguna se ha empezado.

| propuesta | para qué serviría | esfuerzo y riesgo |
|---|---|---|
| **Redimensionar y clonar a un disco mayor** (el `resize.fatx` del `TODO` de FATX, pensado como "pasar mi disco a uno más grande") | el uso más pedido de los discos de consola: cambiar a uno más grande sin perder nada | alto; es lo más delicado, hay que mover la FAT y los clústeres. Se apoyaría en el modo de prueba y en la copia verificada |
| **Mostrar los borrados en el montaje**, como `fusefatx -r` | ver y recuperar desde cualquier explorador | medio |
| **Orden de escritura seguro** (barreras entre datos, FAT y entradas) y **registro de operaciones** | que un corte de luz deje clústeres huérfanos y no carpetas dañadas; poder saber qué se hizo | alto; toca el núcleo de escritura |
| **Escáner de entradas perdidas** (el punto del `TODO` de FATX) | recuperar nombres y estructura cuando una carpeta se perdió, sin depender de que el árbol esté sano | medio-alto |
| **Comparar dos discos o imágenes** y **sincronizar solo lo cambiado** | verificar que una copia es igual, o actualizar una unidad desde otra sin copiar todo | medio |
| **Manifiestos de hashes de un árbol** (crear y verificar una lista de SHA-256 de una carpeta del disco) | detectar corrupción silenciosa de juegos y partidas en el tiempo | bajo-medio |
| **Mostrar más datos del disco en `info`**: modelo y firmware (sector de seguridad) y, en una USB, el ID del dispositivo, quién la configuró (consola o Microsoft) y las velocidades | identificar un disco o una imagen sin abrir la consola; todo de solo lectura (FATXplorer lo cubre en parte) | bajo; los desplazamientos están en free60 |
| **Reconocer el contenido** (nombre del juego por su Title ID, paquetes STFS: título, tipo, tamaño, miniatura) | que la gente vea "Halo 3" y no `4D5307E6`; seleccionar qué copiar o borrar (FATXplorer 2.5 lo tiene) | medio; hay que leer el formato de los paquetes, sin código de terceros |
| **Salud del disco** (lectura de SMART y aviso antes de operar sobre un disco que falla) | decidir hacer la copia tolerante antes de que sea tarde (FATXplorer lo tiene) | bajo-medio; depende del sistema y del adaptador |
| **Paquetes e instaladores del sistema** (AUR, `.deb`, instalador de Windows y binarios firmados; este fork ya tiene integración continua, archivos de Release para seis destinos y sumas SHA-256) | que no haya que compilar para usarlo | bajo, pero constante |
| **Traducción de la interfaz** (la ventana solo está en inglés) | llegar a más gente | bajo-medio |
| **Escaneo paralelo** (el punto del `TODO` de FATX) | discos grandes con muchas carpetas | medio |
| **Desfragmentar** (el `defrag.fatx` del `TODO`) | mejorar los tiempos de lectura en discos muy usados | alto; poco beneficio en discos modernos |

## 8. Qué usar para cada cosa

| si quieres... | usa |
|---|---|
| copiar juegos a un disco y asegurarte de que llegaron | esta versión (`put --verify`) o el original |
| trabajar con una memoria USB, una unidad de memoria o un disco de kit | esta versión o FATX (el original no los abre) |
| probar un cambio antes de escribirlo en el disco real | esta versión (`--diff`, `diff list`, `diff apply`) |
| sacar tus datos de un disco que falla | esta versión (`rescue`, `backup --tolerate-read-errors`, `get --tolerate-read-errors`) |
| reparar un volumen dañado | esta versión (`fsck --fix`) o FATX (`fsck.fatx`); en un disco real, copia primero |
| recuperar un archivo que borraste | esta versión (`recover --extract` o `--restore`, o la ventana, con niveles de confianza) FATX (`unrm.fatx`; para verlos en el explorador, `fusefatx -r`) o la *Recovery View* de FATXplorer 2.5 |
| montar en Linux solo con la línea de comandos y sin más | FATX (`fusefatx`) o esta versión (`mount`) |
| una ventana en Windows | esta versión, el original o FATXplorer |
| trabajar con un disco de Xbox original completo | FATXplorer (beta 3.0) |
| preparar un disco o SSD para una consola sin modificar | FATXplorer (*HDD Maker*, *SSD Maker*); esta versión no toca firmware |
| ver juegos y partidas por su nombre | FATXplorer 2.5 |
| formatear o crear una imagen para practicar | cualquiera de los cuatro |

Todo lo que modifique un disco real: copia de seguridad antes, y mejor ensayarlo con `--diff` o con una imagen. Esta versión
no se probó en estas revisiones con ningún disco real.

## 9. Fuentes y enlaces

Aquí solo figuran las fuentes que sostienen algo de este documento. Los enlaces de Internet se consultaron el 24 y el 25 de
diciembre de 2026. Las fuentes con las que se escribió el código están en la sección «Fuentes» del
[README](../../README.es.md#fuentes).

### Proyectos comparados

- [freeXplorer-rs original](https://github.com/AlvaroEPena/freeXplorer-rs): punto de partida de este fork. Su columna es la de
  la revisión del 21 de diciembre.
- [FATX](https://sourceforge.net/p/fatx/code/): código y páginas de manual de la versión 1.20. Su columna es la de la revisión
  del 21 de diciembre.

### Formato en disco, nombres y cachés

- [Free60, FATX](https://free60.org/System-Software/Systems/FATX): estructura del sistema de archivos, límites y
  desplazamientos.
- [Velocity-Next](https://github.com/Mordaur/Velocity-Next), con sus páginas de [FATX](https://github.com/Mordaur/Velocity-Next/wiki/FATX) y de
  [fuentes de referencia](https://github.com/Mordaur/Velocity-Next/wiki/Ground-Truth-Sources): caracteres válidos según el kernel de la 360 y FATX en las cachés.
  Solo se consultaron extractos de su wiki.
- [aerosoul94, artículo sobre lectura y recuperación de FATX](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), autor de
  [FATXTools](https://github.com/aerosoul94/FATXTools): caracteres válidos y bytes altos.
- [xiso-cartographer, prueba sobre el kernel de la Xbox original](https://github.com/jmherren726/xiso-cartographer/pull/24):
  caracteres que rechaza esa consola.

### FATXplorer

Es de código cerrado, así que todo sale de las páginas de su autor, Eaton Works:

- [Información](https://fatxplorer.eaton-works.com/information/), [beta 3.0](https://fatxplorer.eaton-works.com/3-0-beta/), [descargas](https://fatxplorer.eaton-works.com/download/) y
  [compra y licencias](https://fatxplorer.eaton-works.com/purchase/).
- [Historial de versiones](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta).
- Anuncios de la [beta 20](https://fatxplorer.eaton-works.com/2022/04/06/fatxplorer-3-0-beta-20-16-tb-xbox-360-usb-support-increased-usb-performance-titan-support/) y de la [beta 35](https://fatxplorer.eaton-works.com/2025/09/04/fatxplorer-3-0-beta-35-xbox-360-ssd-maker/).

### Posible integración

- [xdvdfs](https://github.com/antangelo/xdvdfs) y sus [versiones publicadas](https://github.com/antangelo/xdvdfs/releases):
  imágenes XDVDFS/XISO de Xbox y Xbox 360.
