# Comparativa: Velocity-Next · free60 · FATXplorer · FATX · freeXplorer-rs original · esta versión

[English](../COMPARISON.md) · **Español**

Este documento compara esta versión (1.0.0-rc.4) con lo que se sabe del formato y de las herramientas para discos de Xbox
360, y dice **si cumple esos estándares**. Cuando las fuentes no coinciden, manda la que va antes en esta lista:

1. **Velocity-Next** ([proyecto](https://github.com/Mordaur/Velocity-Next) y [wiki](https://github.com/Mordaur/Velocity-Next/wiki)): aplicación en Qt, con reglas sacadas del kernel de la consola y
   contrastadas con un disco real.
2. **free60** ([página FATX](https://free60.org/System-Software/Systems/FATX)): wiki de la comunidad sobre el formato en disco.
3. **FATXplorer**: aplicación de Eaton Works, de pago y de código cerrado (última versión vista: 3.0.0.27459, beta 37
   hotfix 3).
4. **FATX**: proyecto de SourceForge de Christophe Duverger, versión 1.20.
5. **freeXplorer-rs original**: repositorio `AlvaroEPena/freeXplorer-rs`, versión 1.0.0, del que parte este fork.

Actualizado el 28 de diciembre de 2026.

## Cómo leer esto, y de dónde sale cada dato

| símbolo | significa |
|---|---|
| ✅ | lo tiene o lo cumple |
| 🟡 | a medias o con limitaciones que se explican |
| ❌ | no lo tiene o no lo cumple |
| ❔ | **no pude comprobarlo**: ni la documentación ni el código lo aclaran. No quiere decir que no exista |
| — | no aplica |

- **Velocity-Next:** su README, sus versiones publicadas y su wiki. **La wiki se leyó por extractos de buscador**, porque
  GitHub limitó las peticiones directas, así que puede haber filas o párrafos sin ver. No compilé ni ejecuté el programa,
  ni revisé su código. Sus reglas del kernel son ingeniería inversa de un kernel de kit de desarrollo (16547), no
  documentación de Microsoft.
- **free60:** es una wiki de la comunidad, no una especificación oficial.
- **FATXplorer:** no hay código que leer y no lo ejecuté. ✅ significa «el autor lo anuncia».
- **FATX:** código y manuales, revisados el 21 de diciembre sin compilarlo. Su columna no se ha vuelto a revisar.
- **Original:** código compilado y probado el 21 de diciembre (225 pruebas).
- **Esta versión:** pasan 599 pruebas (Rust 1.100.1, Linux x86_64), y `cargo fmt --check` y `cargo clippy -D warnings` no
  dan avisos (28 de diciembre). † marca lo que solo se ha probado con imágenes simuladas. **Nada de este documento se
  comprobó contra un disco real propio.**

Todos los enlaces están reunidos en la [sección 11](#11-fuentes-y-enlaces).

## 1. ¿Cumple esta versión los estándares?

En casi todo sí. Queda **un punto cumplido solo en parte**, las cachés del disco duro, y varios **sin probar en hardware
real** (marcados con †).

### Disco y particiones

| regla | fuente | esta versión | estado |
|---|---|---|---|
| Particiones FATX de un disco duro: SysExt `0x10C080000`, SysExt2 `0x118EB0000`, Xbox 1 `0x120EB0000`, Content `0x130EB0000` | Velocity-Next, free60 | las mismas | ✅ |
| Clústeres de 16 KiB en esas particiones | Velocity-Next | así las formatea | ✅ |
| Cachés: SFCX de fábrica; mirar siempre la firma, y la FAT, antes de fiarse | Velocity-Next, FATXplorer | comprueba la firma y que la carpeta raíz tenga sentido y las abre en solo lectura; no mira antes la FAT † | 🟡 |
| Desplazamientos en una USB y cabecera de un disco de kit | free60 | los mismos | ✅ |
| Sector de seguridad en `0x2000`: serie, firmware, modelo, sectores, logo y firma | Velocity-Next, free60 | lee todo, el logo con su hash (`info`); la firma no se comprueba † | ✅ |
| Caché de sistema de una unidad de memoria: SFCX | free60 | SFCX, salvo que lleve la firma `XTAF` | ✅ |

### Volumen y FAT

| regla | fuente | esta versión | estado |
|---|---|---|---|
| Cabecera `XTAF` en *big-endian*; FAT en `partición + 0x1000` | Velocity-Next, free60 | igual | ✅ |
| Clústeres de 4 KiB como mínimo | free60 | formatea de 4 a 64 KiB; al abrir admite de 512 B a 512 KiB, solo lectura por encima de 64 | ✅ |
| Entradas de 4 bytes desde `0xFFF0` clústeres y de 2 por debajo | Velocity-Next, free60 | igual | ✅ |
| **Partición de datos de una USB: entradas de 4 bytes siempre** | Velocity-Next | 4 bytes, salvo que la tabla muestre entradas de 2 † | ✅ |
| Fin de cadena solo `0xFFFF` o `0xFFFFFFFF` | Velocity-Next | `fsck` marca los demás como daño y los corrige; al leer aún los acepta para poder sacar el archivo † | ✅ |
| Clúster libre, fuera de rango o repetido dentro de una cadena: daño | Velocity-Next | lo trata como daño | ✅ |
| Un archivo vacío no tiene cadena | Velocity-Next | igual | ✅ |

### Carpetas, nombres y fechas

| regla | fuente | esta versión | estado |
|---|---|---|---|
| Entradas de 64 bytes, nombre de 42 como máximo | Velocity-Next, free60 | igual | ✅ |
| La carpeta termina en `0x00` o `0xFF`; `0xE5` marca un borrado | Velocity-Next | igual | ✅ |
| La raíz puede ocupar varios clústeres; no hay `.` ni `..` | Velocity-Next | igual | ✅ |
| Hasta 4096 entradas por carpeta | Velocity-Next, free60 | igual (FATXplorer dice admitir más) | ✅ |
| Caracteres: todo lo imprimible salvo trece | Velocity-Next | el mismo conjunto al escribir | ✅ |
| Fechas desde 1980, de 2 en 2 segundos; creación, escritura y acceso | Velocity-Next, free60 | igual | ✅ |

### Lo que no cumple o está por confirmar

1. **Cachés del disco duro †.** Se abren en solo lectura cuando empiezan por `XTAF` y la carpeta raíz tiene sentido, pero
   no se comprueba antes la FAT (un `fsck` sobre ellas sí la mira). Falta confirmar con un disco real dónde empiezan y cuánto
   miden esos volúmenes.
2. **Memorias USB pequeñas †.** La regla de los 4 bytes viene de la wiki de Velocity-Next. El programa mira además el
   comienzo de la tabla: si empieza como una de 2 bytes (`FFF8`), la lee así, para no romper una memoria que no cumpla la
   regla. Antes de escribir en una memoria con menos de 1 GiB de datos, comprueba que `ls` muestra lo que puso la consola.
3. **Fin de cadena †.** Si en un disco que solo ha tocado la consola `fsck` marcara muchas cadenas por este motivo, la regla
   estaría equivocada: no uses `--fix` y anótalo. Los volúmenes de Xbox original se siguen aceptando desde `0xFFF8`.
4. **Logo y firma †.** La posición de la longitud del logo sale de free60, que no dice en qué orden van sus bytes, y no se ha
   visto que su hash coincida en un disco real. La firma se muestra, pero no se comprueba: haría falta la clave de Microsoft.

## 2. Cosas de Velocity-Next que se podrían agregar

Ordenadas por lo que aportan al trabajo con discos reales de 360:

1. **Comprobar la FAT antes de abrir una caché del disco duro** (ya se abren en solo lectura, tras mirar la firma y la
   carpeta raíz).
2. **Nombres legibles**: tipo de contenido de cada carpeta y nombre del juego sacado de sus propios paquetes, sin Internet.
3. **Leer paquetes STFS y SVOD** (partidas, DLC, Juegos a la carta): título, miniatura y comprobación de sus hashes para
   detectar archivos dañados.
4. **Perfiles y destino correcto**: avisar de partidas sin su perfil (`FFFE07D1/00010000/<XUID>`) y colocar cada paquete en
   su carpeta al copiarlo.

Ya están hechos de la lista anterior: modelo y firmware del sector de seguridad en `info`, el ayudante que pide privilegios,
las cachés del disco duro en solo lectura, las entradas de 4 bytes en USB y el aviso de finales de cadena no válidos (los
tres últimos sin probar en hardware real).

Firmar o rehacer firmas de paquetes queda fuera de esta lista: necesita claves de consola y no hace falta para gestionar
discos. Velocity-Next es GPL-3.0, compatible con la licencia de este fork; si se toma código suyo, hay que dar el crédito y
cambiar la frase del README que dice que no hay código de otras herramientas.

## En una frase cada uno

- **Velocity-Next** explora y edita discos y memorias USB de la 360 en una ventana y entiende los archivos de la consola
  (paquetes STFS, perfiles, Juegos a la carta, ISO, XEX). No vi que documente montar, formatear, copias de seguridad ni
  reparación.
- **free60** no es un programa: es la descripción del formato en disco.
- **FATXplorer** es la más amplia en funciones de consola: Xbox 360 y original, montaje en Windows, formateo, preparación
  de discos y SSD, recuperación y gestión de contenido (estas dos, en la 2.5). Es de pago, cerrada y solo para Windows.
- **FATX** es la herramienta de Linux por línea de comandos: montar, formatear, etiquetar, reparar y recuperar borrados.
- **freeXplorer-rs original** es la alternativa multiplataforma con ventana para discos duros e imágenes.
- **Esta versión** parte del original y le añade puntos fuertes de FATX (reparar, recuperar borrados, probar cambios, abrir
  USB y unidades de memoria) y protecciones nuevas, como `rescue` y `diff undo`. En Linux la ventana repara, gestiona
  carpetas, muestra borrados al montar y pide la contraseña con polkit; hay paquete de Arch y AppImage.

## 3. Identidad

|  | Velocity-Next 0.3.2 | FATXplorer (3.0 beta / 2.5) | FATX 1.20 | freeXplorer-rs original 1.0.0 | Esta versión 1.0.0-rc.4 |
|---|---|---|---|---|---|
| Autor / origen | Mordaur; continuación de Velocity | Eaton Works | Christophe Duverger (SourceForge) | AlvaroEPena (GitHub) | partiendo del original (AlvaroEPena) |
| Lenguaje | C++20 (Qt 6) | .NET (la beta 3.0 usa .NET 10; la 2.5, .NET Framework); código no publicado | C++ (C++26, CMake 3.30) | Rust | Rust (necesita 1.95 o más) |
| Licencia | GPL-3.0 | propietaria, código cerrado; prueba y licencia de pago único (25 USD); licencia solo para SSD Maker, 3 USD | GPL-3.0 | GPL-3.0 | GPL-3.0 |
| Interfaz | ventana (Qt); su biblioteca `XboxInternals` se puede usar aparte | solo ventana (no vi documentado un modo de línea de comandos) | solo línea de comandos (5 programas + `fatx` que los agrupa) | ventana (egui) y línea de comandos (`freexplorer-rs`) | ventana y línea de comandos |
| Instalación | paquetes descargables: zip (Windows), tar.gz (Linux, pide Qt 6.12) y dmg sin firmar (macOS) | aplicación descargable con actualizador y controlador de montaje; las betas caducan (la beta 37 hotfix 3, el 31 de marzo de 2027) | compilar con CMake; `INSTALL` y paquetes de manual | un ejecutable por programa, sin instalador | paquete de Arch, AppImage o archivo de Release; ayudante polkit, regla `udev`, archivo `.desktop` y guía por sistema |
| Sistemas | Windows y Linux; macOS sin verificar con hardware | solo Windows (7 SP1 o posterior) | Linux con FUSE 3; Windows y macOS no documentados | Windows y Linux; macOS escrito pero sin ejecutar | Windows y Linux; macOS escrito, incluido en la CI, pero sin probar a mano en un Mac |
| Montaje | ❔ | controlador propio de Windows (discos virtuales) | FUSE | WinFsp (Windows), FUSE (Linux), macFUSE (macOS) | igual que el original |
| Documentación | `README`, `BUILD.md`, `CHANGELOG.md` y una wiki que justifica cada regla del formato | sitio web, anuncios, historial de versiones y base de conocimiento (en inglés) | `README`, `INSTALL`, 6 páginas de manual | solo `README.md` | `README`, guías de CLI, ventana y compilación, 2 páginas de manual, plan de pruebas físicas, registro de cambios, y todo en español e inglés |
| Integración continua | ✅ con ASan/UBSan y fuzzers de LZX y XEX | ❔ | ❔ (el paquete trae scripts de cobertura y de análisis, pero no una configuración de CI) | ❌ (no trae `.github`) | ✅ 4 workflows: CI (compila, Clippy y pruebas en seis plataformas), cobertura, fuzzing (en PR, semanal y manual) y Release para seis destinos |

## 4. Qué hace cada uno, área por área

### Qué puede abrir

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Disco duro de consola | ✅ | ✅ de tienda y XDK | ✅ (`--table hd`, por defecto) | ✅ | ✅ |
| Imagen de disco o de una partición | ❔ | ✅ (*Load Backup*; también crea y formatea archivos) | ✅ (archivo normal, `--table file`) | ✅ | ✅ |
| Memoria USB que preparó la consola | ✅ | ✅ (*Load USB Dir*) | ✅ (`--table usb`; arreglado en 1.17) | ❌ | ✅ (carpeta `Xbox360` con los `Data0000...`) |
| Unidad de memoria (MU) | ❔ | ✅ (360 y Xbox original; las de 360 piden un controlador aparte) | ✅ (`--table mu`) | ❌ | ✅ (reconocida; sin probar con una real) |
| Disco de kit de desarrollo | ❔ | ✅ (discos XDK) | ✅ (`--table kit`) | ❌ | ✅ (reconocido; sin probar con uno real) |
| Forzar desplazamiento y tamaño | ❔ | ❔ | ✅ (`--offset`, `--size`; el tamaño solo con `--offset` o con una imagen) | ❌ (`info` muestra los desplazamientos, pero no se pueden fijar) | ✅ (`--offset`, `--size`) |
| Nombres de partición | ❔ | nombres descriptivos en la ventana; incluye particiones XDK como `Partition3` y `MuEmulation0/1` | `sc gc se1 se2 xdv x1 x2` | `content compat sysext sysext2` y alias (`syscache` y `gamecache` se muestran, pero no son FATX) | los dos juegos de nombres (`sc gc se1 se2 xdv x1 x2` y `content compat sysext sysext2 syscache gamecache dashboard`) |
| Sector de seguridad (serie y sectores que la consola puede usar) | ✅ lee el sector | ✅ lo lee, guarda copia, lo añade, borra o ignora | ❌ (no lo lee) | ✅ | ✅ |
| Disco con sectores de 4096 bytes | ✅ respeta el tamaño de sector lógico (4Kn) | ✅ documentado (usa sectores de 4K para leer y escribir) | ❔ (su código usa bloques fijos de 512 bytes) | 🟡 (su capa de dispositivo completa sectores sueltos leyendo, cambiando y escribiendo; sin pruebas con una unidad de 4096) | ✅ probado con una unidad simulada (formato, copia, respaldo, cambios de prueba, `put` y `get` de la CLI) |
| Disco de Xbox original | ❔ | ✅ (3.0): de serie, XDK, con tabla de particiones (F y G) y memorias | ❔ | ❔ | 🟡 abre volúmenes FATX *little-endian* de una imagen de partición o con `--offset`/`--size`; no reconoce la distribución del disco (E, C, X, Y, Z, F, G) |

### Archivos

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Explorador de archivos sin montar, en una ventana | ✅ explorador FATX | ✅ vistas *Content* y *Recovery* (solo 2.5) | ❌ (no tiene ventana) | ❌ | ✅ *Browse...*: copiar hacia dentro y hacia fuera, borrar, crear carpetas, renombrar y mover, con progreso, verificación y modo de prueba |
| Listar | ✅ en la ventana | por el montaje y las vistas de la 2.5 | por el montaje | ✅ `ls`, con `-l` | ✅ `ls`, con `-l` |
| Copiar del disco al PC | ✅ extrae | por el montaje; *Extract* en la 2.5 | por el montaje | ✅ `get` | ✅ `get`; salta carpetas dañadas que dan vueltas; modo tolerante con informe de sectores ilegibles |
| Copiar del PC al disco | ✅ copia archivos al disco | por el montaje; *Add Content* (2.5) elige solo la carpeta de destino | por el montaje | ✅ `put` | ✅ `put`; `--dry-run`, y `--verify` que relee y compara SHA-256 |
| Crear carpeta, borrar, mover | 🟡 permite editar; no vi el detalle de cada operación | por el montaje | por el montaje | ✅ `mkdir`, `rm -r`, `mv` | ✅ `mkdir`, `rm -r`, `mv` |
| Nombres de más de 42 caracteres | ❔ | 🟡 avisa del nombre no válido; sus notas dicen que hay que renombrar | ✅ `--cutname` (trunca; puede repetir nombres) | ❌ | ✅ `--cutname` (acorta con un código del nombre completo, para que no se repitan) |
| Enlaces simbólicos del PC | ❔ | ❔ | ❌ (no implementa la operación `symlink` de FUSE) | ❔ (el código no los trata aparte) | se saltan y se cuentan como fallo, nunca se siguen |

### Montaje

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Solo lectura | ❔ | ✅ (3.0) | ✅ `-t` | ✅ (por defecto) | ✅ (por defecto) |
| Lectura y escritura | ❔ | ✅ | ✅ | ✅ `--rw` | ✅ `--rw` |
| Letra de unidad (Windows) | ❔ | ✅ | — | ✅ `--letter` | ✅ `--letter` |
| Carpeta de montaje (Linux/macOS) | ❔ | ❌ (solo Windows) | ✅ | ✅ `--folder` | ✅ `--folder` (con comprobaciones de que se puede usar) |
| Todas las particiones a la vez | ❔ | 🟡 varias a la vez; no vi documentado un «todas» | ❌ (una por montaje) | ✅ `all` | ✅ `all` |
| Propietario y permisos | ❔ | — | ✅ `--uid --gid --mask` | ❌ | ✅ `--uid --gid --mask` |
| Opciones de FUSE (`-o`) | ❔ | — | ✅ | ❌ | ✅ |
| Segundo plano | ❔ | ❔ | ✅ (por defecto se separa; `-f` lo evita) | ❌ (se queda en primer plano; Enter o Ctrl+C desmontan) | ✅ `--background` con `--log` |
| Desmontar solo pasado un tiempo | ❔ | ❔ | ❌ | ✅ `--hold` | ✅ `--hold` |
| Probar cambios sin escribir en el disco | ❔ | ❔ (no lo documenta) | ✅ `--diff` | ❌ | ✅ `--diff`, y la ventana tiene modo de prueba |
| **Ver archivos borrados dentro del montaje** | ❔ | ❔ (los muestra en su *Recovery View* de la 2.5) | ✅ `fusefatx -r` | ❌ | ✅ `mount --deleted` y *Mount options* (solo lectura) |

### Formatear

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Crear un sistema de archivos | ❔ | ✅ *Formatting Tools* | ✅ `mkfs.fatx` | ✅ `format` | ✅ `format` |
| Elegir partición | ❔ | ✅ | ✅ `-p` | ✅ `--partitions` | ✅ `--partitions` |
| Disco entero como consola (todas las particiones) | ❔ | ✅ Xbox 360 y Xbox original (Cerbios y Titan incluidos) | 🟡 (por partición) | ✅ `--all` (y `--whole`) | ✅ `--all` (y `--whole`) |
| Solo la partición de compatibilidad Xbox 1 | ❔ | ❔ | ✅ `-p x1` | ✅ `--partitions compat` | ✅ |
| Tamaño de clúster | ❔ | ✅ configurable (en la partición E de Xbox original, fijo en 16 KB) | ✅ `-c` (en sectores de 512 bytes; el valor por defecto en particiones pequeñas puede ser menor de 4 KiB, ver sección 8) | ✅ `--cluster-size` | ✅ `--cluster-size` (de 4 KiB a 64 KiB) |
| Etiqueta | ❔ | ✅ nombre del dispositivo (`name.txt`) | ✅ `-l` | ✅ `--label` | ✅ `--label` |
| Limitar el tamaño de Content | ❔ | 🟡 permite ajustar tamaños de partición (documentado sobre todo para Xbox original) | 🟡 `--size` (solo con `--offset` o con una imagen) | ✅ `--content-size` | ❌ quitado: un Content más corto se lee en el sitio equivocado |
| Ensayo sin escribir | ❔ | ❔ | ✅ `-t` | ✅ `--dry-run` | ✅ `--dry-run` |
| Preguntas / automático | ❔ | asistente gráfico | `-a`, `-n`, `-y` | pide escribir `disk N`; `--confirm`, `--yes` | pide escribir `disk N` o `yes`; `--confirm`, `--yes`, `--no` (`-n`) |
| Imagen vacía para practicar | ❔ | ✅ crea y formatea un archivo (beta 15) | 🟡 formatea un archivo normal que ya exista (`--table file`); no vi un comando que lo cree | ✅ `new-image` | ✅ `new-image` |

### Etiqueta del volumen

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Ver | ❔ | ✅ | ✅ `label.fatx` | ✅ (la muestra `info` y la ventana) | ✅ `label` (y botón en la ventana) |
| Cambiar después de formatear | ❔ | ✅ *Device Information* (2.5) | ✅ `label.fatx -l` | ❌ (solo se fija al formatear con `--label`) | ✅ `label` |

### Copias de seguridad

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Copia completa a un archivo | ❔ | ✅ *Device Backup/Restore* (2.5); las ediciones de pago copian además sector de arranque, FAT, datos o partición | ❌ | ✅ `backup` | ✅ `backup` |
| Suma de comprobación y verificación | ❔ | ❔ | ❌ | ✅ `.sha256`, comprobada al restaurar | ✅ igual, y relee la copia tras vaciar la caché del sistema |
| No guarda las partes vacías | ❔ | ❔ | ❌ | ✅ (`--no-sparse` para guardarlas) | ✅ (`--no-sparse` para guardarlas) |
| Restaurar a otro disco | ❔ | ✅ (no documenta requisitos de tamaño) | ❌ | ✅ `restore`, `--keep-header`; exige que el destino no sea menor | ✅ igual |
| Disco que falla: seguir y avisar | ❔ | 🟡 *Recovery Mode* (3.0) intenta sortear el daño para cargar el disco; no documenta copias marcadas como incompletas | ❌ | ❌ | ✅ `--tolerate-read-errors` en dos pasadas, informe de sectores ilegibles, copia marcada como incompleta, tope de lo ilegible |
| Imagen reanudable de un disco que falla (mapa, reintentos, lectura inversa) | ❔ | ❔ (no documenta una imagen reanudable) | ❌ | ❌ | ✅ `rescue`, con mapas en el formato de GNU ddrescue |
| Entre unidades de 512 y de 4096 | ❔ | ❔ | ❌ | 🟡 (el código trata sectores sueltos; sin pruebas que lo cubran) | ✅ probado en los dos sentidos |

### Comprobar y reparar

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Comprobar sin cambiar nada | ❔ | 🟡 *Problems and Warnings* (2.5) lista problemas; no documenta un `fsck` completo | ✅ `fsck.fatx -t` | ✅ `fsck` | ✅ `fsck` |
| Reparar | ❔ | ❔ no documenta reparar la FAT (sí restaurar tablas de particiones de Xbox original) | ✅ `fsck.fatx` (corrige lo que encuentra; el manual no lista qué) | 🟡 `fsck --fix` solo libera los clústeres huérfanos; lo demás lo avisa pero no lo arregla | ✅ `fsck --fix`, preguntando cada reparación |
| Modo automático | ❔ | ❔ | ✅ `-a` (y `-y`, `-n`) | ❌ (`--fix` es todo o nada) | ✅ `--auto` (solo lo que no pierde nada); `--yes`; `--no` |
| Cadenas rotas, tamaños, clústeres compartidos | 🟡 las detecta y rechaza; no las repara | ❔ | ✅ (en general) | ❌ (los detecta, no los repara) | ✅ cortar, fijar tamaño, copia propia, vaciar |
| Clústeres que no son de nadie | ❔ | ❔ | 🟡 `unrm.fatx` recupera cadenas perdidas de la FAT (`--nofat` lo desactiva); el `TODO` de FATX dice que `fsck` aún no escanea todos los bloques para encontrar entradas perdidas | 🟡 los libera (los pierde) | ✅ se mueven a `lost_found` como `FILE000`...; liberarlos es una opción aparte y nunca automática |
| Carpeta ilegible (entradas con nombre imposible) | ❔ | ❔ | ❔ | ❌ (solo avisa de que no puede leerla) | ✅ marcar las entradas como borradas |
| Carpeta ilegible que no se salva | ❔ | ❔ | ❔ | ❌ | ✅ sacarla del árbol conservando sus clústeres y una nota en `lost_found/README.txt` |
| Carpeta con más de 4096 entradas | su wiki pone el tope en 4096 | ✅ admite más de 4096 si el tamaño de clúster lo permite (beta 20) | ❔ | ❌ | ✅ terminarla tras las 4096 que lee la consola |
| Desactivar la comprobación de la FAT | ❔ | ❔ | ✅ `-f` | ❌ | ✅ `--no-fat` (`-f`), solo para mirar |
| Pruebas de reparación con daños al azar | ❔ | ❔ | ❔ | ❌ | ✅ hasta 20.000 volúmenes dañados por prueba |

### Recuperar archivos borrados

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Buscar borrados | ❔ | ✅ *Recovery View* (2.5), gratis | ✅ `unrm.fatx` | ❌ | ✅ `recover` |
| Cómo adivina los clústeres | ❔ | ❔ | ✅ desde el primero, los libres hasta llegar al tamaño; la fecha manda (`--nodate` lo quita) | — | ✅ lo mismo; la fecha manda solo con `--by-date`, y sin ella se comparan sin quitarle clústeres a ninguno |
| Dice lo seguro que está de cada uno | ❔ | 🟡 comprueba a petición si un elemento se sobrescribió | ❔ (el manual no habla de niveles) | — | ✅ `intact`, `scattered`, `contested`, `lost` |
| Recuperar a una carpeta del PC | ❔ | ✅ | ✅ `--local` (no escribe en el disco) | — | ✅ `--extract`, con un informe de lo que vale cada archivo |
| **Restaurar en su sitio dentro del volumen** | ❔ | ❔ | ✅ (por defecto en `unrm`) | — | ✅ `--restore` (solo intactos; `--uncertain` para el resto) |
| Incluir cadenas de clústeres sueltas | ❔ | ❔ | ✅ (`--nolost` lo quita) | — | ✅ (`--no-leaked-chains` las aparta; `--leaked-as-free` es como `--nolost`) |
| No escribe en el disco al buscar y extraer | ❔ | ❔ | solo con `-l` o `-t` | — | ✅ (solo escribe `--restore` o *Put back*) |
| Recuperación desde una ventana | ❔ | ✅ (2.5; la beta 3.0 aún no la trae) | ❌ (no tiene ventana) | ❌ | ✅ *Recover...*: marcar, filtrar, copiar o devolver |
| Entra en bucle con carpetas que se apuntan a sí mismas | ❔ | ❔ | ❔ | — | ✅ corregido (antes sí) |

### Probar los cambios antes de escribirlos

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Archivo de cambios aparte (`--diff`) | ❔ | ❔ (no lo documenta) | ✅ en todos sus programas (el disco no se toca) | ❌ | ✅ en todos los comandos |
| Ver qué cambiaría | ❔ | ❔ | ❔ (no encontré ningún programa que lo revise) | ❌ | ✅ `diff list` (añadido, cambiado, quitado) |
| Aplicarlo al disco | ❔ | ❔ | ❔ (no encontré ningún programa que lo aplique) | ❌ | ✅ `diff apply`, tras una copia verificada de todo el disco; se puede reanudar si se corta |
| Descartarlo | ❔ | ❔ | ❔ | ❌ | ✅ `diff discard` |
| Sirve para el mismo disco por otro puerto o adaptador (512/4096) | ❔ | ❔ | ❔ | ❌ | ✅ |
| Deshacer lo aplicado | ❔ | ❔ | ❔ | ❌ | ✅ `diff undo`: solo los bloques escritos, desde la copia previa |

### Seguridad

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Se niega a escribir en el disco del sistema o con volúmenes montados | ❔ | 🟡 omite los discos del sistema al detectar y formatear | ❔ | ✅ (`--allow-pc-disk` lo salta) | ✅ igual |
| Hay que escribir el nombre del disco para borrar | ❔ | ❔ | ❔ (pregunta antes; `-y`, `-n` y `-a` responden por ti) | ✅ | ✅ |
| Se niega a escribir en un volumen con errores estructurales | ❔ | ❔ | ❔ | ❌ | ✅ (copiar datos fuera sigue permitido) |
| Salida para scripts (JSON) | ❔ | ❔ | ❔ (los manuales no la mencionan) | ❌ | ✅ `--json` en `list`, `info`, `fsck` y `diff list` |
| Códigos de salida | — | — | suma de condiciones (0, 8, 16, y los de FUSE) | 0, 1, 2 y 130 | 0, 1, 2 y 130 |

### Calidad del código y de las pruebas

|  | Velocity-Next | FATXplorer | FATX | Original | Esta versión |
|---|---|---|---|---|---|
| Pruebas | 🟡 prueba de humo y generador de cadenas dañadas | ❔ (código cerrado) | ✅ 581 casos (googletest, 9 archivos en `tests/`) y guiones de integración | ✅ 225 (núcleo 158, CLI 27, plataforma 22, ventana 14, montaje 4) | ✅ 599 (núcleo 367, CLI 112, montaje 34, plataforma 34, ventana 52) |
| Análisis de memoria y concurrencia | ✅ ASan/UBSan en la CI | ❔ | ✅ cobertura, código muerto, sanitizadores, memcheck, helgrind, drd | n.a. (Rust) | n.a. (Rust) |
| Código `unsafe` | n.a. (C++) | ❔ | n.a. (C++) | 25 bloques, también en Linux y macOS; sin `forbid`/`deny(unsafe_code)` | 10 bloques, todos solo de Windows y aislados; el resto de los crates lo prohíbe el compilador (`forbid`/`deny(unsafe_code)`) |
| Fuzzing | ✅ LZX y XEX | ❔ | ❔ | ❌ | ✅ `cargo-fuzz`: escáner, volumen (con reparación), lector de cambios y de preferencias; encontró y corrigió un bucle real |
| Disco que falla / corte de luz simulados | ❔ | ❔ | ❔ | ❌ | ✅ |
| Sectores de 4096 simulados | ❔ | ❔ | ❔ | ❌ | ✅ |
| Cobertura de pruebas medida | ❔ | ❔ | ✅ (`generate_coverage.py`) | ❌ | ✅ (`scripts/coverage.sh` y el workflow `coverage.yml`) |
| Probado en hardware real | ✅ un disco de consola de 250 GB | ✅ uso real amplio; sus notas corrigen discos y adaptadores concretos | ❔ | lo afirma el autor, en parte (ver su README) | lo afirma el autor, en parte; **esta revisión no probó nada en hardware** |

## 5. Lo que otros hacen y esta versión aún no

Brechas honestas, para no dar por hecho que esta versión lo cubre todo.

### Velocity-Next

Entiende los archivos de la consola (STFS, GPD, SVOD, XEX, ISO), muestra los juegos por su nombre y une partidas
huérfanas con su perfil. Lo aprovechable está en la sección 2.

### FATXplorer (según su información pública)

1. **Xbox original completa:** discos de serie, XDK y con tabla de particiones, memorias, formateo (Cerbios y Titan
   incluidos), bloqueo y desbloqueo del disco y restauración de la tabla de particiones.
2. **Formatos XL de hasta 16 TB**, que requieren consola modificada. Aquí un disco duro de 360 se ve como mucho hasta 2 TiB.
3. **Vista de contenido** (2.5): lee los paquetes (nombre, miniatura, gamertag), coloca cada uno en su carpeta y limpia
   cachés y carpetas vacías.
4. **Salud del disco:** datos SMART y aviso de disco que falla.
5. **XDON:** acceso por red al disco que sigue dentro de la consola.
6. **HDD Maker y SSD Maker:** cambian el firmware de ciertos discos WD y SSD para que una consola sin modificar los acepte.
7. **Sector de seguridad:** guardarlo, añadirlo, borrarlo o ignorarlo. Aquí solo se lee (y `restore --keep-header` lo
   conserva).
8. **Precargar contenido al formatear** desde un zip o una carpeta.
9. **Herramientas de bajo nivel** (2.5): sectores, clústeres, copia de la FAT o del sector de arranque y análisis de
    fragmentación (de pago).

Al revés, su material público no documenta Linux ni macOS, línea de comandos, un modo de prueba con revisión, copias con
suma de comprobación, imágenes reanudables de un disco que falla ni reparación de la FAT.

### FATX

1. **Código de salida compuesto** por sumas (8 operativo, 16 uso), que permite distinguir causas en un guion.
2. **Un solo hilo (`-s`) y depuración de FUSE (`-d`)** en el montaje.
3. **Revisión de calidad de memoria** (valgrind, helgrind, drd, sanitizadores). En Rust casi todo no aplica: esta versión
   tiene 10 bloques `unsafe`, todos de Windows y en módulos aislados que no han pasado por sanitizadores.

## 6. Lo que esta versión añade

Comprobado en el código del original y en los manuales y el código de FATX. Entre paréntesis, quién más lo tiene. «Los
otros dos» son FATX y el original. Velocity-Next y FATXplorer quedan fuera de esta lista porque no se revisó su código
(mira la sección 5).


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
- **Un explorador de archivos en la ventana**, que copia, borra, crea carpetas, renombra y mueve sin montar, y **reparación
  desde la ventana** (ninguno de los otros dos).
- **Ayudante polkit**: la ventana no se ejecuta como root (ninguno de los otros dos).
- **Una guía de compilación, de la ventana y de la línea de comandos** en español e inglés, y un plan de pruebas físicas
  (ninguno de los otros dos).
- **Fuzzing, integración continua y medición de cobertura** (ninguno de los otros dos; FATX tiene scripts de cobertura y
  de análisis, pero no una configuración de CI en el paquete).

## 7. Funciones aún no implementadas, por proyecto

### Velocity-Next: lo que su wiki da por pendiente

La [matriz de cobertura](https://github.com/Mordaur/Velocity-Next/wiki/Coverage) deja abiertos la compresión delta de XEX, la verificación de hashes de SVOD en cada
lectura, los volcados ISO de 2352 bytes, la firma LIVE de tienda y la lectura de las cachés SFCX. Además, su lector de
cadenas todavía no trata como daño un clúster libre intermedio; esta versión sí.

### FATXplorer: lo que su autor deja ver como pendiente

No publica una lista de tareas. Lo que sí dice: la beta 3.0 todavía no trae las vistas *Toolkit*, *Content* ni
*Recovery* (para eso remite a la 2.5), y «desfragmentar todo el dispositivo» aparece como un hueco reservado.

### FATX: su propio `TODO`

| punto del `TODO` | ¿lo tiene el original? | ¿lo tiene esta versión? |
|---|---|---|
| Escanear todos los bloques en `fsck` para encontrar entradas perdidas | ❌ | ❌ (mueve a `lost_found` las cadenas de clústeres que no son de nadie, pero no busca entradas de directorio sueltas por todo el disco) |
| Paralelizar el escaneo del arranque | ❌ | ❌ (los recorridos son secuenciales) |
| Operaciones por transacciones | ❌ | 🟡 `diff apply` es reanudable y hay pruebas de cortes de luz, pero la escritura normal del volumen no tiene barreras entre datos, FAT y entradas (pendiente) |
| `defrag.fatx` (desfragmentar) | ❌ | ❌ |
| `resize.fatx` (cambiar el tamaño de una partición) | ❌ | ❌ |

### Esta versión: lo que queda de su lista de trabajo

| punto | estado |
|---|---|
| Ayudante con privilegios (polkit/`pkexec`) para la ventana | hecho (26 de diciembre), probado sin un agente polkit real |
| Orden de escritura del volumen con barreras y bloques de 4096 | pendiente |
| En la ventana: `fsck --fix`, carpetas nuevas, mover, renombrar y copiar tolerando sectores ilegibles | hecho (26 de diciembre) |
| Posible integración con [xdvdfs](https://github.com/antangelo/xdvdfs) para discos de juego de Xbox clásico y Xbox 360 | por estudiar (añadido el 24 de diciembre; mira abajo) |
| Abrir en solo lectura las cachés (`syscache`, `gamecache`) de un disco duro de 360 cuando contengan FATX | hecho (27 de diciembre), probado solo con imágenes |
| Entradas de 4 bytes en la partición de datos de una USB, fin de cadena estricto, logo y firma | en el código desde el 27 de diciembre; pasan las pruebas con imágenes (28 de diciembre), sin probar en hardware |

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

La wiki de Velocity-Next añade dos reglas útiles para leer esas imágenes: un `0xFFFFFFFF` en una carpeta rellena el resto
del sector (no termina la carpeta), y la consola busca los nombres sin distinguir mayúsculas.

Antes de empezar: su autor avisa de que la API no es estable (versiones 0.x), así que hay que fijar la versión; los
ejemplos usan una API asíncrona y habría que ver cómo encaja con este código, que no la usa; y los nombres y tamaños de
cada imagen deben pasar las mismas comprobaciones que un `put` (42 caracteres, caracteres válidos, menos de 4 GiB).

#### Particiones de caché de un disco duro de 360

Desde el 27 de diciembre, `syscache` (`0x80000`) y `gamecache` (`0x80080000`) se abren **solo para lectura** cuando empiezan por
`XTAF`; sin la firma siguen como cachés (SFCX según free60). No se eligen solas, `mount all` las deja fuera y ni `format` ni
ninguna orden de escritura las tocan.

El volumen se toma de **2 GiB**, que es lo que da el kernel a `Cache0` y `Cache1` según
[BadStorage](https://github.com/Angelpro09xd/BadStorage/wiki/Kernel-Internals) (la región de `gamecache` llega a 2,2 GB, pero el
resto no es de `Cache1`). `fatx` usa `0xA0E30000` para `gamecache`, así que con esa caché se prueba también esa medida y se toma
la que tenga algo en su directorio raíz. La medida importa porque decide dónde empiezan los datos.

La FAT no se comprueba antes de abrir: [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) vio un disco
modificado con la firma y una FAT ilegible, así que pasa `fsck` a una caché antes de fiarte de lo que muestra. Por confirmar con
un disco real: que los volúmenes empiezan al principio de cada partición y cuánto miden. BadStorage anota además que una
`Cache1` con la firma no le llegó a montar, sin que sepamos por qué.

### El original: lo que tiene y lo que no

Ya comprobado en su código (antes de esta revisión solo se conocía su README):

- **Tiene:** `list`, `info`, `fsck` (con `--fix`, que libera clústeres huérfanos), `ls`, `get`, `put`, `mkdir`, `rm`, `mv`,
  `format` (con `--label`, `--cluster-size`, `--content-size`), `new-image`, `backup`, `restore` y `mount` (con `--rw`,
  `--letter`, `--folder`, `--hold`, `all`).
- **No tiene:** memorias USB, unidades de memoria ni discos de kit; `--offset` y `--size`; un comando `label`; `--uid`,
  `--gid`, `--mask`, `-o` ni `--background` en el montaje; `--cutname`; el archivo de cambios (`--diff`); `recover`;
  copias ni `get` tolerantes a errores de lectura; reparaciones más allá de liberar clústeres; fuzzing ni integración
  continua.

## 8. Diferencias de formato en disco

Lo que dice o hace cada fuente, por orden de prioridad. **Ninguna columna se comprobó con un disco real propio.**

| punto | Velocity-Next | free60 | FATXplorer | FATX 1.20 | esta versión |
|---|---|---|---|---|---|
| Mes y día de una fecha | igual que el códec del kernel (año desde 1980) | "mismo formato que FAT" (mes 1–12, día 1–31) | ❔ | guarda mes−1 y día−1 | como FAT |
| Segundos de una hora | unidades de 2 s | "bits 4–0 los segundos", en formato FAT (en FAT, unidades de 2 s; la wiki no lo detalla) | ❔ | 0–31 tal cual, sin multiplicar | unidades de 2 s, como FAT |
| Qué campo es cuál | `0x34` creación, última escritura y último acceso, en ese orden | `0x34` creación, `0x38` última escritura, `0x3C` último acceso | ❔ (la beta 3 corrigió fechas desfasadas unas horas) | `0x34` creación, **`0x38` acceso, `0x3C` escritura** | como free60 |
| Tamaño de clúster mínimo | ❔ | la consola rechaza el volumen si el clúster mide menos de 4 KiB (de 4 KiB a 64 KiB) | al cargar acepta cualquier potencia de 2 de sectores por clúster (beta 20) | su `mkfs` elige clústeres de 512 B a 2 KiB en particiones pequeñas | al formatear, de 4 KiB a 64 KiB; al abrir, potencias de 2 de 512 B a 64 KiB |
| Caché de sistema de una unidad de memoria | ❔ | SFCX | ❔ (detecta unidades sin esa partición) | la trata como FATX | SFCX salvo que lleve la firma `XTAF` (sin probar con una unidad real) |
| FAT de 16 o de 32 bits | 4 bytes si `clusterCount + 1 >= 0xFFF0` y **siempre en la partición de datos de una USB** | 16 bits si `L/spc + 1 < 0xFFF0` | ❔ | 16 bits si `L/spc < 0xFFF0` (sin el `+1`) | como free60; en la `content` de una USB, 32 bits salvo que la tabla muestre 16 † |
| Tamaño de la FAT y dónde empiezan los datos | la FAT empieza en `partición + 0x1000` | `round_up(max_clusters × entrada, 0x1000)` | ❔ | da el mismo resultado | como free60 |
| Caracteres permitidos en un nombre | todo lo imprimible salvo trece (mira abajo) | letras, dígitos y `$ . _` y espacio observados en discos reales | ❔ | letras, dígitos, espacio, `!#$%&'()-.@[]^_{}~` y el acento grave | el mismo conjunto que FATX; coincide en ASCII con el kernel de la 360 (mira abajo) |
| Límites: 42 caracteres de nombre, 240 de ruta, 4096 entradas por carpeta, menos de 4 GiB por archivo | 42 de nombre y 4096 entradas | ✅ | admite carpetas de más de 4096 si el clúster lo permite; lo demás ❔ | solo el de 42 caracteres, que yo viera | ✅ los cuatro |
| Sector de seguridad (`0x2000`): serie, firmware, modelo y sectores | serie, firmware, modelo, hash del logo de Microsoft y firma RSA | serie `0x0`, firmware `0x14`, modelo `0x1C`, hash `0x44`, sectores `0x58`, firma `0x5C`, logo `0x200` | lee y gestiona el sector; no publica qué campos usa | no lo lee | lee además hash, firma y logo (`info`) † |
| Cabecera de `Data0000` en una USB (ID `0x228`, certificado `0x23C`, tamaño `0x240`, velocidades `0x248`/`0x24A`) | ❔ | ✅ describe todos | 🟡 *Configuration Data Tools* (2.5): ID, índice de rendimiento y si la formateó una consola o la fábrica | ❔ no lo comprobé | tamaño, ID, certificado y velocidades (`info`) |
| Cachés de un disco duro (`syscache`, `gamecache`) | SFCX de fábrica; un disco modificado puede tener `XTAF` con una FAT sin sentido | SFCX | las explora cuando están en FATX | ❔ | las abre en solo lectura cuando tienen `XTAF` (sin probar con un disco real) |
| Desplazamientos en una USB y cabecera de un disco de kit | ❔ | los documenta | ❔ | de ahí se tomaron los de esta versión | coinciden con free60 |

Qué sacar de esto:

1. **Fechas:** Velocity-Next (con el kernel) y free60 coinciden en las unidades de 2 segundos y en el orden creación,
   escritura y acceso. FATX hace otra cosa en los dos puntos; no hay que copiarlo.
2. **Ancho de la FAT en USB:** es la única regla de esta tabla que cambia dónde empiezan los datos; falta verla en una
   memoria real (sección 1).
3. **Tamaño de clúster:** esta versión ya evita los clústeres que la consola rechaza; no copiar la elección de `mkfs.fatx`
   en particiones pequeñas.
4. **Unidades de memoria:** su caché de sistema ya se trata como SFCX, salvo que lleve la firma `XTAF`. `format --all` usa
   solo la distribución de un disco duro y rechaza una unidad de memoria, así que no escribe en esa zona. Falta probarlo con
   una unidad real.
5. **Carpetas de más de 4096 entradas:** FATXplorer dice admitirlas cuando el clúster lo permite. Aquí una carpeta así no
   se puede leer, y `fsck --fix --yes` aceptaría cortarla tras la entrada 4096. En un disco escrito con FATXplorer, pasa
   primero `fsck` sin `--fix`.

### Caracteres permitidos en un nombre: el valor para un disco duro de 360

De 1 a 42 caracteres de esta lista, sin que el nombre sea `.` ni `..`:

```
Permitidos:  A-Z  a-z  0-9  espacio  ! # $ % & ' ( ) - . @ [ ] ^ _ ` { } ~
Prohibidos:  " * + , / : ; < = > ? \ |   y los caracteres de control (0x00-0x1F)
```

**Es lo que este programa ya exige al escribir** (`fatx/name.rs`), así que no hay que cambiarlo. En qué se apoya, de más a
menos peso para una 360:

1. [Velocity-Next](https://github.com/Mordaur/Velocity-Next/wiki/FATX) lo sacó del kernel de la 360, que guarda un mapa de bits de caracteres prohibidos.
2. free60 solo recoge los caracteres vistos en discos, que son menos.
3. Como apoyo, [aerosoul94](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html), autor de
   FATXTools, da los mismos prohibidos y además acepta los bytes 127 a 255.
4. Una [prueba sobre el kernel de la Xbox original](https://github.com/jmherren726/xiso-cartographer/pull/24) rechaza los
   mismos trece y 40 bytes altos. No es una 360.

**Lo que no está claro son los bytes `0x7F` a `0xFF`** en una 360. Lo prudente es no escribirlos, como ahora, y no tomarlos
por daño al leer. Hoy se listan y `fsck` solo avisa, pero `recover` descarta las entradas borradas cuyo nombre tenga
cualquier carácter fuera de la lista, así que un archivo así no aparecería. Se puede confirmar con un disco real: si `fsck`
avisa de un nombre que escribió la propia consola, ese carácter es válido.

## 9. Otras propuestas

Son **propuestas**, no compromisos ni cosas decididas, y completan la lista de la sección 2. Indican cuándo otra
herramienta ya lo cubre. Ninguna se ha empezado.

| propuesta | para qué serviría | esfuerzo y riesgo |
|---|---|---|
| **Redimensionar y clonar a un disco mayor** (el `resize.fatx` del `TODO` de FATX, pensado como "pasar mi disco a uno más grande") | el uso más pedido de los discos de consola: cambiar a uno más grande sin perder nada | alto; es lo más delicado, hay que mover la FAT y los clústeres. Se apoyaría en el modo de prueba y en la copia verificada |
| **Orden de escritura seguro** (barreras entre datos, FAT y entradas) y **registro de operaciones** | que un corte de luz deje clústeres huérfanos y no carpetas dañadas; poder saber qué se hizo | alto; toca el núcleo de escritura |
| **Escáner de entradas perdidas** (el punto del `TODO` de FATX) | recuperar nombres y estructura cuando una carpeta se perdió, sin depender de que el árbol esté sano | medio-alto |
| **Comparar dos discos o imágenes** y **sincronizar solo lo cambiado** | verificar que una copia es igual, o actualizar una unidad desde otra sin copiar todo | medio |
| **Manifiestos de hashes de un árbol** (crear y verificar una lista de SHA-256 de una carpeta del disco) | detectar corrupción silenciosa de juegos y partidas en el tiempo | bajo-medio |
| **Reconocer el contenido** (nombre del juego por su Title ID, paquetes STFS: título, tipo, tamaño, miniatura) | que la gente vea "Halo 3" y no `4D5307E6`; seleccionar qué copiar o borrar (Velocity-Next y FATXplorer 2.5 lo tienen) | medio; hay que leer el formato de los paquetes, sin código de terceros |
| **Salud del disco** (lectura de SMART y aviso antes de operar sobre un disco que falla) | decidir hacer la copia tolerante antes de que sea tarde (FATXplorer lo tiene) | bajo-medio; depende del sistema y del adaptador |
| **Paquetes e instaladores del sistema** (publicar en AUR, `.deb`, instalador de Windows y binarios firmados; ya hay `PKGBUILD` de Arch, AppImage, archivos de Release y sumas SHA-256) | que no haya que compilar para usarlo | bajo, pero constante |
| **Traducción de la interfaz** (la ventana solo está en inglés) | llegar a más gente | bajo-medio |
| **Escaneo paralelo** (el punto del `TODO` de FATX) | discos grandes con muchas carpetas | medio |
| **Desfragmentar** (el `defrag.fatx` del `TODO`) | mejorar los tiempos de lectura en discos muy usados | alto; poco beneficio en discos modernos |

## 10. Qué usar para cada cosa

| si quieres... | usa |
|---|---|
| copiar juegos a un disco y asegurarte de que llegaron | esta versión (`put --verify`) o el original |
| trabajar con una memoria USB, una unidad de memoria o un disco de kit | esta versión o FATX (el original no los abre) |
| probar un cambio antes de escribirlo en el disco real | esta versión (`--diff`, `diff list`, `diff apply`) |
| sacar tus datos de un disco que falla | esta versión (`rescue`, `backup --tolerate-read-errors`, `get --tolerate-read-errors`) |
| reparar un volumen dañado | esta versión (`fsck --fix` o *Repair...*) o FATX (`fsck.fatx`); en un disco real, copia primero |
| recuperar un archivo que borraste | esta versión (`recover --extract` o `--restore`, o la ventana, con niveles de confianza), FATX (`unrm.fatx`; para verlos en el explorador, `fusefatx -r` o `mount --deleted` de esta versión) o la *Recovery View* de FATXplorer 2.5 |
| montar en Linux solo con la línea de comandos y sin más | FATX (`fusefatx`) o esta versión (`mount`) |
| una ventana en Windows | esta versión, el original, Velocity-Next o FATXplorer |
| trabajar con un disco de Xbox original completo | FATXplorer (beta 3.0) |
| preparar un disco o SSD para una consola sin modificar | FATXplorer (*HDD Maker*, *SSD Maker*); esta versión no toca firmware |
| ver juegos y partidas por su nombre | Velocity-Next o FATXplorer 2.5 |
| abrir o editar partidas, DLC y perfiles | Velocity-Next |
| formatear o crear una imagen para practicar | esta versión, el original, FATX o FATXplorer |

Todo lo que modifique un disco real: copia de seguridad antes, y mejor ensayarlo con `--diff` o con una imagen. Esta versión
no se probó en estas revisiones con ningún disco real.

## 11. Fuentes y enlaces

En el mismo orden de prioridad. Los enlaces de Internet se consultaron entre el 24 y el 27 de diciembre de 2026. Las fuentes
con las que se escribió el código están en la sección «Fuentes» del [README](../../README.es.md#fuentes).

### 1. Velocity-Next

- [Proyecto](https://github.com/Mordaur/Velocity-Next), [versiones publicadas](https://github.com/Mordaur/Velocity-Next/releases) y [wiki](https://github.com/Mordaur/Velocity-Next/wiki).
- Páginas de la wiki: [matriz de cobertura](https://github.com/Mordaur/Velocity-Next/wiki/Coverage), [fuentes de referencia](https://github.com/Mordaur/Velocity-Next/wiki/Ground-Truth-Sources), [FATX / XTAF](https://github.com/Mordaur/Velocity-Next/wiki/FATX), [STFS](https://github.com/Mordaur/Velocity-Next/wiki/STFS), [SVOD / GOD](https://github.com/Mordaur/Velocity-Next/wiki/SVOD), [XEX](https://github.com/Mordaur/Velocity-Next/wiki/XEX), [ISO / GDFX](https://github.com/Mordaur/Velocity-Next/wiki/ISO), [criptografía](https://github.com/Mordaur/Velocity-Next/wiki/Crypto), [contenido y perfiles](https://github.com/Mordaur/Velocity-Next/wiki/Content-and-Profiles), [acceso a dispositivos](https://github.com/Mordaur/Velocity-Next/wiki/Device-Access), [endurecimiento y auditoría](https://github.com/Mordaur/Velocity-Next/wiki/Hardening-and-Audit).

### 2. free60

- [FATX](https://free60.org/System-Software/Systems/FATX): estructura del sistema de archivos, límites y desplazamientos.

### 3. FATXplorer (Eaton Works)

- [Información](https://fatxplorer.eaton-works.com/information/), [beta 3.0](https://fatxplorer.eaton-works.com/3-0-beta/), [descargas](https://fatxplorer.eaton-works.com/download/) y
  [compra y licencias](https://fatxplorer.eaton-works.com/purchase/).
- [Historial de versiones](https://api.eaton-works.com/appreleasehistory/fatxplorer?mode=web&channel=beta) y anuncios de la [beta 20](https://fatxplorer.eaton-works.com/2022/04/06/fatxplorer-3-0-beta-20-16-tb-xbox-360-usb-support-increased-usb-performance-titan-support/) y la [beta 35](https://fatxplorer.eaton-works.com/2025/09/04/fatxplorer-3-0-beta-35-xbox-360-ssd-maker/).

### 4. FATX

- [Proyecto en SourceForge](https://sourceforge.net/p/fatx/code/), versión 1.20.

### 5. freeXplorer-rs original

- [Repositorio](https://github.com/AlvaroEPena/freeXplorer-rs).

### De apoyo y para integraciones

- [BadStorage, interioridades del kernel](https://github.com/Angelpro09xd/BadStorage/wiki/Kernel-Internals): tamaño de los volúmenes de caché.
- [aerosoul94, lectura y recuperación de FATX](https://aerosoul94.github.io/blog/2020/02/25/fatx-reading-and-recovery.html) y
  [FATXTools](https://github.com/aerosoul94/FATXTools): caracteres válidos.
- [xiso-cartographer](https://github.com/jmherren726/xiso-cartographer/pull/24): nombres en la Xbox original.
- [xdvdfs](https://github.com/antangelo/xdvdfs) y sus [versiones](https://github.com/antangelo/xdvdfs/releases): imágenes
  XDVDFS/XISO.
