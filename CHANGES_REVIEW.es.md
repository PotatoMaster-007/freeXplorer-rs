# Cambios de esta revisión

[English](CHANGES_REVIEW.md) · **Español**

Esta revisión prepara la siguiente candidata del fork, **1.0.0-rc.4**. Las etiquetas ya publicadas deben permanecer intactas; por eso esta integración utiliza un número de candidata nuevo.

Esta copia incorpora correcciones y mejoras al código fuente. No significa que se haya certificado el programa para todas las unidades físicas: nada se probó con un disco Xbox 360 real. Sí se ejecutaron, con Rust 1.100 en Linux, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace`, y las tres pasan. Está declarado Rust 1.95 como versión mínima porque lo exige egui 0.37.

## Auditoría externa: puntos P0, P1 y P2 (2 de enero de 2027)

El detalle de cada punto, con lo que se hizo de otra forma y por qué, está en la lista de tareas de la auditoría. La versión sigue siendo `1.0.0-rc.4`. Nada se probó en un disco real; Windows y macOS no se ejecutaron.

- **Orden de escritura.** El volumen pide a la unidad vaciar su caché entre las escrituras que dependen unas de otras. La entrada de un fichero que crece se escribe en el siguiente `flush`, al cerrarlo o cada 32 MiB. `fsync` en el montaje ahora sincroniza de verdad.
- **Copias incompletas.** `backup` y `rescue` marcan la imagen como incompleta antes de escribirla y el checksum final la sustituye de forma atómica. Antes, una copia interrumpida quedaba con su tamaño completo y sin nada que lo advirtiera.
- **Copiar al PC.** Fichero temporal y renombrado; no se siguen enlaces; los nombres de la unidad no pueden salirse de la carpeta.
- **CLI.** Un interruptor ya no admite valor (`--yes=false` contaba como `--yes`), no se repiten opciones con valor y `rm` tiene `--dry-run`.
- **Discos físicos.** Las tres plataformas comprueban el disco antes y después de abrirlo, y el ayudante de Linux usa la misma comprobación.
- **`.fxdiff`.** Lo que se reescribe pasa por un diario (`.fxdiff.journal`) antes de cambiar el registro.
- **Reparar y recuperar.** Los problemas por encima de 5000 ya se alcanzan; un `restore` interrumpido se puede terminar con `--uncertain`.
- **Montaje.** Error de permiso (y no de solo lectura) para ficheros con el atributo; WinFsp ya no dice haber guardado permisos; los nombres imposibles no impiden listar la carpeta.

Cambios de comportamiento que conviene saber: copiar muchos ficheros pequeños es más lento; `rm` y `truncate` escriben la FAT en el siguiente `flush`; las órdenes que antes aceptaban `--bandera=valor` ahora fallan.

## Cambios de 1.0.0-rc.4 (29 de diciembre de 2026)

- **Bad Storage:** un disco formateado para Bad Storage (marca `BSTORAGE` en `content` + 0x858, clúster raíz 0) ahora se lee
  con el tamaño completo. Se abre solo en lectura y `format` rechaza `content`.
- **Kits de desarrollo:** `format` rechaza la distribución retail en un disco devkit.
- **Geometría alternativa:** el volumen que solo tiene sentido con el tamaño completo del disco se abre solo en lectura.
- **`fsck`:** avisa de dos entradas con el mismo nombre en una carpeta y `--fix` propone renombrar la segunda.
- **Clústeres grandes:** se leen volúmenes de hasta 512 KiB por clúster. Se sigue formateando con 64 KiB como máximo.
- `info --json` añade `bad_storage` y `read_only_reason`.
- **Documentación:** nueva página `docs/es/BAD_STORAGE.md` y las guías al día.
- **`restore`:** se niega, antes de escribir, si en el destino los archivos de algún volumen empezarían en otro sitio
  (disco mayor sin sector de seguridad o de Bad Storage). No hay opción para forzarlo.
- **Raíz fuera de sitio:** un volumen cuyo directorio raíz no se lee como tal y cuya tabla tiene archivos en uso se abre
  solo en lectura. Es una heurística, y también alcanza a una raíz dañada sin ninguna entrada legible.
- **Quitado:** `format --content-size` y «Limit Content to (GB)» en la ventana. El disco no guarda la longitud de
  `content`, así que un volumen más corto se abría con otra geometría. En la biblioteca desaparece
  `HddFormatOptions::content_length`. Un disco ya formateado así conviene copiarlo y volver a formatearlo.
- **Comprobado** en Linux con Rust 1.97: `fmt`, `clippy` y las pruebas. **Sin probar:** Windows, macOS y ningún disco
  real. Las pruebas usan imágenes simuladas.

## Unión del 28 de diciembre de 2026

La versión rc3-extras y los cambios del 27 de diciembre (FAT en USB, fin de cadena y sector de seguridad) se habían hecho por
separado sobre la misma base. Se unieron sin quitar funciones de ninguna.

- Los cambios de FAT en USB, fin de cadena y sector de seguridad se compilaron por primera vez. Hizo falta pasar `cargo fmt`
  y corregir tres avisos de Clippy en el SHA-1 de `security.rs` (`as_chunks`), sin cambiar lo que calcula.
- Con Rust 1.100.1 en Linux x86_64 pasan `cargo fmt --all -- --check` (también en `fuzz/`),
  `cargo clippy --locked --workspace --all-targets -- -D warnings` y `cargo test --locked --workspace`: 599 pruebas, con las
  6 nuevas y los montajes FUSE.
- Se unieron la documentación y los manuales, y se añadió la comprobación de las cachés al plan de pruebas físicas.
- **Sin probar:** Windows, macOS y ningún disco o memoria de Xbox 360 real.

## Cambios del 27 de diciembre de 2026

- **`fsck --no-fat` (`-f`):** comprueba las carpetas sin juzgar la FAT; no se combina con `--fix`.
- **`format --no` (`-n`):** muestra el plan y no escribe nada.
- **Recuperación:** `--by-date` y `--leaked-as-free` en `recover` y `mount --deleted`.
- **Cachés de un disco duro** con `XTAF`: se abren en solo lectura, con un volumen de 2 GiB (o el tamaño de `mkfs.fatx` en
  `gamecache`).

Probado solo con imágenes. Falta confirmar con un disco real dónde empiezan y cuánto miden los volúmenes de las cachés.

### FAT en USB, fin de cadena y sector de seguridad

- **FAT en memorias USB:** la partición `content` se abre con entradas de 4 bytes aunque el tamaño pida 2, salvo que la
  tabla empiece como una de 2 bytes (`Geometry::compute_wide`, `FatxVolume::open_usb_data`). Una imagen de un solo volumen
  cuya tabla empiece por `FFFFFFF8` también se lee así.
- **Fin de cadena:** en volúmenes de 360, `fsck` marca como error una cadena que acabe en algo distinto de todo unos y
  `--fix` escribe la marca correcta. Leer sigue funcionando.
- **Sector de seguridad:** `info` muestra el logo (tamaño y si coincide con su hash), el hash y la firma RSA, que no se
  comprueba. SHA-1 propio para no añadir dependencias.
- **Textos:** quitadas dos líneas sobrantes de `help` sobre `diff list` y puesto al día el manual en español.
- **Pruebas:** 6 nuevas (pasan desde la unión del 28 de diciembre).

## Cambios del 26 de diciembre de 2026

- **Paquete de Arch** (`packaging/arch/PKGBUILD`, `freexplorer-rs-git`) y **AppImage** (`packaging/appimage/`, y un trabajo
  nuevo en `release.yml`).
- **`info`:** modelo y firmware del sector de seguridad y, en una USB, quién la configuró, ID de dispositivo y velocidades.
- **Unidades de memoria:** la *System Cache* pasa a ser una caché de consola (SFCX) salvo que lleve la firma `XTAF`.
- **Ayudante polkit** (`freexplorer-rs-helper`): root solo abre el disco y pasa el descriptor a la ventana.
- **Ventana:** *Repair...* (`fsck --fix`), carpeta nueva, renombrar, mover y *Skip unreadable parts*.
- **Borrados en el montaje:** `mount --deleted` y *Show deleted files*, de solo lectura.

Probado con imágenes, con montajes FUSE reales, con un dispositivo *loop* para el ayudante, construyendo el paquete con
`makepkg` en Ubuntu y ejecutando la AppImage. **Sin probar:** un disco o USB de Xbox 360 real, una unidad de memoria real, un
agente polkit real, el paquete instalado en Arch y los trabajos nuevos de GitHub Actions.

## Cambios de 1.0.0-rc.3

- **`diff undo`** (`changes.rs`, `overlay.rs`): copia de vuelta solo los bloques que `diff apply` escribió. Cada uno se comprueba contra el SHA-256 original guardado en el archivo de cambios, el disco no puede haber cambiado, y antes de escribir se simula el resultado y se le pasa `fsck`. Se puede continuar si se interrumpe.
- **`diff list` rápido:** no lee un archivo si ocupa las mismas posiciones en los dos lados y ninguna está en un bloque del archivo de cambios. Una prueba de 300 rondas al azar compara su resultado con el de leerlo todo, e incluye reescrituras con la misma fecha, entradas intercambiadas y cadenas cruzadas. `--full` recupera el comportamiento anterior. La ventana usa el modo rápido.
- **`rescue`** (`rescue.rs`): imagen de un disco que falla al estilo GNU `ddrescue`, con mapa en su formato, reanudación, `--retries` y `--reverse`. La imagen queda marcada como incompleta hasta terminar sin sectores malos.
- Además, de las revisiones anteriores de esta candidata: restaurar borrados en su sitio, recuperación desde la ventana, `--json`, API tipada en `fx-core`, explorador en la ventana y la corrección de las entradas que reaparecían.

## Actualización de la documentación (24 de diciembre de 2026)

Solo cambian archivos Markdown; el código no se tocó ni se compiló. Se contrastaron los documentos con el código:

- Los workflows: `ci.yml` compila, pasa Clippy y las pruebas en las seis plataformas, y `fuzz.yml` corre también en pull
  requests.
- La guía de la línea de comandos: faltaban `format --compat-flavor`, `version` y los alias; `--cluster-size` y `--label`
  solo afectan a Content; `new-image --size 5G` se queda corto; `backup` y `restore` cancelados salen con código 1.
- La comparativa decía que al abrir se acepta cualquier tamaño de clúster: son potencias de 2 de 512 B a 64 KiB.
- La guía de compilación clonaba el repositorio original en lugar del fork.
- La comparativa incorpora FATXplorer (desde su información pública) y la posible integración con xdvdfs.
- 25 de diciembre: se anotan como pendiente las particiones de caché y se documentan los caracteres válidos en una 360.
- Combinado con la 1.0.0-rc.3: el plan de pruebas físicas incorpora `rescue` y `diff undo`, y la guía de la ventana la
  comparación rápida.

## Actualización de la documentación (26 de diciembre de 2026)

Solo cambian archivos Markdown; el código no se tocó ni se compiló.

- [Velocity-Next](https://github.com/Mordaur/Velocity-Next) pasa a ser la referencia principal, por delante de free60, FATXplorer, FATX y el original.
- La comparativa empieza ahora por si esta versión cumple esos estándares, y lista lo que se podría tomar de Velocity-Next.
- Detectado al comparar: en la partición de datos de una USB la consola usaría entradas de 4 bytes y el programa las elige
  por tamaño. También acepta finales de cadena que la consola vería dañados.
- La wiki de Velocity-Next se leyó por extractos de buscador, así que puede haber detalles sin ver.

## Actualización de la documentación (27 de diciembre de 2026)

Solo cambian archivos Markdown; el código no se tocó ni se compiló.

- La comparativa se pone al día con los cambios del 26 de diciembre: sector de seguridad, unidades de memoria, ayudante
  polkit, ventana, `mount --deleted`, paquete de Arch y AppImage.
- El ancho de la FAT en la partición de datos de una USB sigue igual (punto 17).
- El plan de pruebas físicas incorpora las funciones nuevas.

## Estado de la lista de trabajo

| punto | estado |
|---|---|
| Recuperar borrados: núcleo de solo lectura (`undelete.rs`), con cuatro niveles de confianza | hecho |
| Recuperar borrados: listar y extraer (`recover`, `--extract`) | hecho; la CLI lo llama `recover` y no tiene `--list` (listar es lo que hace por defecto) |
| Recuperar borrados: restaurar en el sitio (`restore.rs`, `recover --restore`) y diálogo *Recover...* en la ventana | hecho; probado con imágenes, no con un disco real |
| 1. Tamaño de sector en `list`, `info` y la ventana | hecho |
| 2. Uso sin root: documentación, regla udev, `.desktop` e icono | hecho |
| 3. Pruebas con sectores de 4096 (`.fxdiff`, respaldo, restauración, `put`, `get`) | hecho, también a través de los comandos reales de la CLI (con un gancho que solo existe en las pruebas) |
| 4. Tamaño de sector fuera de la identidad del `.fxdiff` | hecho, los archivos antiguos se siguen abriendo |
| 5. Salida `--json` | hecho en `list`, `info`, `fsck` y `diff list` |
| 6. `diff undo` | hecho |
| 7. Fuzzing con `cargo-fuzz` | hecho (cuatro objetivos), con un fallo real corregido |
| Reducir la superficie `unsafe` de Windows | hecho: Win32 de alto nivel, Registro, carga de DLL y UAC usan envoltorios seguros; quedan 10 expresiones FFI `unsafe` explícitas en tres áreas específicas de Windows |
| 8. API tipada en `fx-core` para revisar, aplicar y descartar | hecho: `fx-core/src/changes.rs` y `transfer.rs`; la ventana ya no lee texto de la línea de comandos |
| 9. Ayudante con privilegios (polkit/`pkexec`) para la ventana | hecho: `freexplorer-rs-helper`; probado con un `pkexec` simulado, no con un agente polkit real |
| 10. `fsck --fix` de verdad | hecho: cadenas, tamaños, compartidos, huérfanos a `lost_found`, y carpetas ilegibles (marcar entradas, terminar en 4096, sacar la carpeta con nota); con pruebas de daños aleatorios |
| 11. `diff list` rápido | hecho: solo lee lo que puede diferir; `--full` lo lee todo |
| 12. Recuperación al estilo `ddrescue` | hecho como `rescue`; probado con un disco simulado y la compatibilidad de mapas con GNU ddrescue 1.27, no con un disco que falle de verdad |
| 13. Orden de escritura del volumen con barreras y bloques de 4096 | pendiente |
| 14. Explorador integrado | hecho: *Browse...*, con carpeta nueva, renombrar, mover y copia tolerante; `fsck --fix` en *Check* |
| 15. Posible integración con [xdvdfs](https://github.com/antangelo/xdvdfs) para discos de juego de Xbox clásico y Xbox 360 | por estudiar; alcance e ideas en la [comparativa](docs/es/COMPARATIVA.md#posible-integración-con-xdvdfs) |
| 16. Abrir en solo lectura las cachés (`syscache`, `gamecache`) de un disco duro de 360 cuando contengan FATX | hecho el 27 de diciembre; probado solo con imágenes; detalle en la [comparativa](docs/es/COMPARATIVA.md#particiones-de-caché-de-un-disco-duro-de-360) |
| 17. Entradas de 4 bytes en la partición de datos de una USB | en el código desde el 27 de diciembre; compila y pasa las pruebas; falta probar con una memoria real |
| 18. Ideas tomadas de Velocity-Next (nombres legibles, paquetes STFS y SVOD, perfiles); el fin de cadena y el sector de seguridad ya están en el código | por estudiar; [comparativa](docs/es/COMPARATIVA.md#2-cosas-de-velocity-next-que-se-podrían-agregar) |

## Correcciones

- **`fsck --fix`:** ya no libera clústeres huérfanos si el recorrido encuentra errores estructurales. Primero descubre todos los clústeres huérfanos sin escribir; después repara solo si el recuento completo de errores es cero. Los totales de errores y advertencias ya no dependen del límite de mensajes que se muestran.
- **Directorios dañados:** se rechazan directorios con más de 4096 entradas o entradas con una longitud de nombre imposible. Si la lectura falla, se descartan los nodos parciales que se hubieran creado durante el intento.
- **Atributo de solo lectura:** las escrituras, truncados, borrados y renombrados de archivos marcados como `READ_ONLY` se bloquean en el núcleo FATX y en las capas de montaje.
- **Desbordamiento de escritura:** se comprueba el cálculo de `offset + length` antes de modificar el archivo.
- **Geometría de la partición Content:** la geometría alternativa solo se acepta si su directorio raíz pasa una comprobación básica; si ninguna alternativa parece coherente, no se monta.
- **Discos físicos:** antes de abrir un disco se vuelve a enumerar y se compara identidad/ubicación/capacidad/geometría y los identificadores disponibles. La política de protección contra el disco del sistema y volúmenes montados se vuelve a evaluar con los datos actuales. Linux conserva la apertura exclusiva de escritura; Windows solicita un acceso de escritura exclusivo.
- **Copias de seguridad:** el `.sha256` se crea sin sobrescribir otro archivo y la limpieza de un respaldo fallido solo elimina los archivos que esa operación creó.
- **Montajes de escritura:** CLI, GUI y montajes de lectura/escritura rechazan volúmenes con errores estructurales detectados por la comprobación previa.


## Primera etapa: integridad de datos y modo de prueba

- **Formato `FXDIFF02`:** el archivo de cambios guarda hashes SHA-256 del bloque original y del bloque de reemplazo para cada bloque de 4 KiB modificado, y una huella de identidad del disco. Los cambios antiguos `FXDIFF01` se rechazan; deben recrearse. Véase «Identidad de los archivos de cambios» más abajo para lo que ata el archivo al disco.
- **Revisión de cambios:** `freexplorer-rs diff list <target> --diff FILE [partition]` compara los árboles FATX y calcula hashes de archivos para detectar altas, eliminaciones y modificaciones. Se puede cancelar.
- **Aplicación explícita:** `diff apply <target> FILE BACKUP` exige confirmación, verifica la base, comprueba el `fsck` de la vista modificada, crea una copia completa con SHA-256, vuelve a comprobar los bloques originales tras el respaldo, aplica y ejecuta `fsck` en el dispositivo resultante, después de pedir al sistema que olvide su caché para que la comprobación lea lo escrito. Conserva el `.fxdiff` y el respaldo. La operación no es atómica, pero se puede reanudar (véase más abajo) y requiere mantener el respaldo en otro disco físico.
- **Descarte:** `diff discard FILE` pide escribir `yes`; `--yes` omite esa confirmación para automatización.
- **Copia hacia FATX:** `put --verify` vacía los datos pendientes del volumen, pide al sistema que olvide su caché, relee cada archivo copiado y compara su SHA-256 con el origen; al final reabre el volumen desde cero y ejecuta `fsck`, por lo que también detecta una FAT o una carpeta dañadas. `put --dry-run` no escribe y muestra conflictos, nombres FATX inválidos, nombres acortados y colisiones que no distinguen mayúsculas.
- **Lectura tolerante:** `backup --tolerate-read-errors` trabaja en dos pasadas (primero lo que se lee entero, después las zonas dañadas sector a sector), sustituye con ceros solo las zonas irrecuperables y escribe un manifiesto `.bad-sectors.txt`. Se detiene y borra lo escrito si hay 64 MiB seguidos ilegibles (`--max-unreadable` lo cambia). `get --tolerate-read-errors` hace lo mismo para los rangos de archivos, agrupa los sectores ilegibles seguidos y tiene el mismo tope. El `.sha256` conserva un marcador de respaldo incompleto, por lo que borrar el informe no elimina la protección. Las copias incompletas no se restauran sin `restore --allow-incomplete`.
- **Pruebas de corte:** una prueba registra las escrituras de una operación FATX y reproduce cada prefijo en una imagen limpia, comprobando que `fsck` no detecte errores estructurales. Otra simula una caché de disco que pierde, desordena y trunca las escrituras posteriores al último `flush`, y comprueba que todo lo confirmado antes sobrevive y que los daños se limitan a lo creado después.

## Segunda etapa: comodidad de uso (ventana)

- **Revisar, aplicar y descartar cambios:** el botón «Try-out changes...» abre una ventana con las tres acciones. Usan la misma lógica de `fx-core` (`changes.rs`) que `diff list`, `diff apply` y `diff discard`, por lo que ambas interfaces coinciden. Aplicar pide el respaldo y, para un disco real, escribir su nombre; para una imagen, una casilla.
- **Desmontaje externo:** la ventana mira en cada fotograma si alguien desmontó con `fusermount3 -u` o `umount`; la fila vuelve a «sin montar» y se guarda lo pendiente. En Windows no es posible: el controlador no lo indica.
- **Preferencias de montaje guardadas:** carpeta, nombres largos, propietario, grupo, máscara y modo de prueba con su archivo se conservan entre ejecuciones (`settings.json`, junto al modo oscuro). «Allow writing» no se guarda a propósito.
- **Copia tolerante desde la ventana:** casilla en la ventana de respaldo, con el resumen de lo ilegible. Al restaurar una copia incompleta se muestra un aviso y hace falta marcar una casilla.
- **Egui 0.37:** `eframe` y `egui_extras` pasan de 0.36.2 a 0.37.0. El único cambio de código fue `Id::new` por `Id::unique`, que generan el mismo identificador. Exige Rust 1.95.

## Identidad de los archivos de cambios

Un `.fxdiff` ya no depende de cómo está conectado el disco (`/dev/sdX`, número de disco, bus, modelo, adaptador USB) ni de dónde está la imagen. Lo atan el tamaño exacto y el contenido en cinco puntos del disco, siempre en múltiplos de 4096, y el tamaño de sector con el que se ve el disco ya no cuenta (el mismo disco visto con sectores de 512 o de 4096 acepta el mismo archivo). Cada bloque cambiado se vuelve a comprobar con sus hashes antes de sobrescribirlo. El archivo guarda una nota del disco y de cómo estaba conectado, que `diff list` y `diff apply` muestran como `Made for:` y `Used with:` junto a la conexión actual. Los archivos hechos por versiones anteriores, que también dependían de la conexión, se siguen abriendo mientras el disco esté conectado igual. Consecuencia conocida: un clon exacto de un disco aceptaría los mismos cambios (es seguro por la comprobación bloque a bloque).

## Aplicación interrumpida

Si `diff apply` se interrumpe, vuelve a ejecutarlo con el mismo archivo: comprueba cada bloque, omite los que ya son lo que los cambios producen, escribe el resto y rechaza cualquier otra cosa. Si todo está ya aplicado, lo dice y no escribe nada. `diff list` indica cuántos bloques están ya escritos. El respaldo hecho al continuar es del disco tal como está entonces: conserva también el del primer intento. Una vez que empieza a escribir ya no se puede detener.

## Verificaciones sin caché

La relectura de `put --verify`, de la comprobación de `backup`, de la de `restore` y del `fsck` posterior a `diff apply` se hace después de pedir al sistema que olvide su caché (`posix_fadvise` y `BLKFLSBUF` en Linux; el dispositivo crudo `/dev/rdiskN` de macOS no usa caché). En Windows y con imágenes en macOS no se puede, y los resultados lo indican (`read_back_uncached`) para que la salida avise de que la relectura pudo salir de memoria.

## Pruebas añadidas al código

Se agregaron pruebas para desbordamiento de offsets, protección de atributos `READ_ONLY`, reparación de huérfanos con propiedad incierta, entradas de directorio fuera del límite, ocultamiento de clústeres por entradas inválidas, límite de mensajes de `fsck`, protección de archivos de checksum y detección de metadatos de disco obsoletos. En las rondas posteriores: identidad (mismo disco en otro puerto, imagen movida o copiada, archivo antiguo, otro disco), aplicación interrumpida y reanudada, copia tolerante en dos pasadas y su tope, verificación sin caché, preferencias guardadas, ventanas de la GUI dibujadas sin pantalla y el flujo de cambios de punta a punta.

## Tamaño de sector y uso sin root

- **Tamaño de sector visible:** `list`, `info` y la lista de unidades de la ventana dicen cómo direcciona el sistema cada disco (`512 B sectors`) y, cuando lo dice (hoy solo Linux, desde `queue/physical_block_size`), qué almacena la unidad (`512 B sectors, 4096 B physical` es un disco 512e). Si un disco aparece con sectores de 4096, que una consola no usa, se avisa de que suele ser el modo 4K del adaptador USB.
- **Pruebas con sectores de 4096:** un dispositivo simulado que solo acepta sectores completos en posiciones alineadas (y cuenta cualquier acceso que no lo sea) sirve para comprobar el acceso por bytes, el formateo y el escaneo de una unidad de consola, la lectura de sus ficheros, `fsck`, la copia y la restauración entre unidades con sector de 512 y de 4096, un respaldo que termina dentro de un sector y la aplicación de cambios. Ningún acceso llegó desalineado y todo dio los mismos resultados que con 512. No se probó con una unidad de 4096 real. Se añadieron `put` y `get` (escritura en trozos que no coinciden con los sectores y lectura completa, en pequeños trozos y desde mitad de sector, con borrar, mover y volver a poner, y la unidad vuelta a abrir desde cero), el respaldo tolerante con sectores ilegibles de 4096 y los cambios de prueba hechos a través de un adaptador y aplicados a través del otro. Los comandos reales de la línea de comandos se prueban aparte, con el mismo tipo de unidad (ver el punto siguiente).
- **Fuzzing (`fuzz/`):** `cargo-fuzz` con cuatro objetivos: el escáner de particiones, la apertura de un volumen (con recorrido, lectura, `check`, búsqueda de borrados y `repair`), el lector de `.fxdiff` y el de preferencias de la ventana (que además comprueba que lo que escribe lo vuelve a leer igual). Hay semillas (`cargo run --example make_seeds`) y un README con cómo correrlo. Encontró un fallo real: `find_deleted` (`recover`) no terminaba si la entrada de una carpeta apuntaba al clúster de otra ya recorrida, porque entraba una y otra vez en la misma con nodos nuevos. Ahora cada carpeta se mira una vez y se dice en las notas. Tras la corrección se corrieron unas 600.000 ejecuciones más sin más fallos. El lector de `.fxdiff` llega poco más allá de la cabecera porque cada registro lleva un SHA-256 que un fuzzer no puede adivinar. Para poder alcanzar el lector de preferencias, `parse` y `render` de `settings.rs` pasaron de privadas a `pub(crate)`.
- **`fsck --fix` y las carpetas ilegibles:** una carpeta con la cadena bien pero con entradas cuyo largo de nombre es imposible, o con más de 4096 entradas, ya no se queda como error sin salida. Se ofrece, en este orden: (1) marcar como borradas las entradas imposibles (seguro, es la respuesta por defecto; lo que apuntaban va a `lost_found` como archivos), o terminar la carpeta tras las 4096 que lee la consola (no seguro); (2) si eso se rechaza, sacar la carpeta del árbol: se pierden los nombres que tenía, pero sus clústeres y los de lo que contenía se mueven a `lost_found`, y `lost_found/README.txt` dice qué carpeta era y qué `FILE` guarda sus entradas. La raíz nunca se saca. `--auto` y `--yes` no sacan carpetas. Pruebas: una por cada caso y una de daños aleatorios (cadenas, tamaños, primeros clústeres, nombres imposibles, carpetas pisadas, sin clúster o enviadas a otra cadena) que comprueba que la reparación termina, que no quedan errores, que una segunda no pregunta nada y que los archivos que el daño no tocó siguen idénticos (`FX_REPAIR_SEEDS=20000` mira muchos más volúmenes; 20000 pasaron).
- **Identidad del `.fxdiff` sin tamaño de sector:** los archivos nuevos se atan al tamaño exacto y al contenido en cinco puntos alineados a 4096, sin el tamaño de sector, así que el mismo disco visto por otro adaptador (512 o 4096) ya no se rechaza. `apply` tampoco compara el sector del destino. Los archivos hechos por versiones anteriores siguen abriéndose, por cualquiera de los dos adaptadores: se comprueban con el tamaño de sector que guarda su cabecera. Se verificó con los hashes que calcula la versión anterior sobre los mismos discos de prueba. Sigue pidiéndose el mismo tamaño exacto: un adaptador que recorte el último sector incompleto presentaría otro tamaño.
- **Sin `unsafe` explícito en Linux y macOS:** se quitaron los 34 usos que había. Las llamadas a `libc` (`geteuid`, `getegid`, `chown`, `access`, `statvfs`, `posix_fadvise`, `setsid`) pasan por `rustix` (envoltorios seguros) o por la biblioteca estándar (`std::os::unix::fs::chown`), y cada crate dice `#![deny(unsafe_code)]` (la CLI, `#![forbid(unsafe_code)]`), así que un `unsafe` nuevo no compila. En Windows, esta revisión sustituyó las operaciones Win32 de alto nivel, el acceso al Registro, la carga de DLL, la comprobación del token/elevación y la solicitud UAC de la GUI por abstracciones seguras de `winsafe`/`winreg`. Quedan 10 expresiones `unsafe` explícitas en tres áreas acotadas: IOCTL de dispositivos/archivos y solicitudes de energía; FFI de versión/descriptores de seguridad de WinFsp; y copia de un descriptor a un búfer propiedad de WinFsp. Están aisladas en módulos específicos y `#[allow(unsafe_code)]` se aplica únicamente a las funciones que contienen esas llamadas; siguen siendo necesarias porque sus contratos exponen handles, punteros o buffers crudos. El código específico de Windows aún necesita compilación y validación real en los runners de GitHub. Tres cambios de comportamiento a conocer: (1) `drop_file_cache` ya no envía `BLKFLSBUF` al disco (no existe forma segura de hacerlo), solo `posix_fadvise(DONTNEED)` tras sincronizar, que descarta las páginas limpias del disco; no pude probarlo con un dispositivo de bloques real, y es lo que usa `put --verify` y la copia de seguridad para leer lo que de verdad llegó; (2) `mount --background` ya no usa `pre_exec` sino que el proceso hijo llama a `setsid` al arrancar (probado: queda como líder de su sesión, sin terminal y con el montaje funcionando, y termina al desmontar); (3) en macOS el sistema de archivos de una ruta se averigua leyendo la salida de `/sbin/mount` en vez de `statfs` (con pruebas del analizador, sin probar en un Mac). Se comprobó que `fx_core` y `fx_platform` compilan para `x86_64-pc-windows-msvc` y `aarch64-apple-darwin`, y que las llamadas de `rustix` que usa el montaje existen en macOS; el crate de montaje y la CLI no se pudieron compilar para esos sistemas aquí (WinFsp necesita libclang y las cabeceras de Windows, `fuser` necesita macFUSE).
- **`put`, `get` y el resto de la CLI con sectores de 4096:** se probaron los comandos reales (`put --verify`, `get`, `mkdir`, `mv`, `rm -r`, `label`, `fsck`, `format`, `backup`, `restore`) contra una unidad simulada que solo acepta sectores completos de 4096 bytes, y contra una de 512 para comparar. Para ello `Target::open` reconoce, solo en las pruebas (`#[cfg(test)]`), unidades registradas en memoria. Todo dio el mismo resultado que con 512 y ningún acceso llegó desalineado, salvo un problema real: `get --tolerate-read-errors` volvía a leer en trozos de 512 bytes fijos, así que un sector malo de 4096 se pedía **9 veces** (la lectura grande y ocho trozos, cada uno un intento sobre el sector entero) en un disco que ya falla. Ahora los trozos son del tamaño del sector de la unidad (`FatxVolume::sector_size()`, nuevo) y se pide 2 veces (la lectura grande y el sector). El informe `.bad-sectors.txt` marca un solo rango de 4096 bytes en el sitio correcto. Había otras divisiones por 512 en `format`, `diff` y `--offset/--size`, pero redondean longitudes en bytes y no afectan a unidades de 4096.
- **Recorridos que bajan por carpetas:** se revisaron todos. Una carpeta cuya entrada apunta al clúster de otra ya recorrida (lo que `fsck` llama «cluster used by another file or loops back») hace que bajar por ella no termine, porque cada vuelta crea nodos nuevos. Estaban protegidos `check`, `repair`, el `put` desde el PC (los enlaces simbólicos se saltan) y el montaje (lista una carpeta cada vez). Faltaban: `find_deleted` (`recover`), que no terminaba; `get`, que creaba unas 2.000 carpetas anidadas en el PC y copiaba los archivos en cada nivel hasta que el nombre era demasiado largo (llegó a llenar el disco de pruebas), justo al sacar datos de un volumen dañado; `diff list`, que repetía el hash de los archivos 256 veces antes de fallar; y, sin que la CLI pueda llegar hoy a ello porque no escribe en volúmenes con errores estructurales, `rm -r` (recursión sin fin y, peor, borrar una entrada que apunta a un clúster compartido liberaría el de la otra carpeta) y la comprobación de longitud de ruta al mover una carpeta (`deepest_below`, sin fin y con memoria creciente). Ahora: `recover` mira cada carpeta una vez y lo dice en sus notas; `get` salta la entrada, la cuenta como fallo y copia lo demás; `diff list` falla enseguida con un mensaje claro; `rm -r` mira todo antes de borrar nada y se niega sin borrar; y `deepest_below` termina cuando la ruta ya no cabe. Pruebas: una por recorrido, y las de `find_deleted` y `deepest_below` se cuelgan o agotan la memoria si se quita la protección.
- **Uso sin root en Linux:** la ventana y la línea de comandos no piden más que permiso sobre el archivo del dispositivo. `packaging/70-freexplorer-rs.rules` es una plantilla, comentada a propósito, para dar acceso a un grupo a la unidad concreta; `packaging/freexplorer-rs-gui.desktop` pone la ventana en el menú de aplicaciones, con el icono que ya lleva la ventana (`crates/fx-gui/assets/icon.png`, que el README indica instalar como `freexplorer-rs`). El mensaje de permiso denegado menciona esta alternativa. No pude probar el acceso con un usuario sin privilegios en esta máquina, porque su sistema impide abrir dispositivos de bloque sin privilegios aunque los permisos del archivo lo permitan.

## Documentación

La documentación se rehízo para reflejar el estado actual: `README.md` es ahora un resumen (qué hace, estado, avisos, inicio rápido) con enlaces a `docs/CLI.md` (todos los comandos y opciones explicados, recetas y archivos que se crean), `docs/GUI.md` (cada botón de la ventana y su equivalente en la CLI), `docs/BUILDING.md` (requisitos por sistema, compilación, instalación, uso sin root en Linux, comprobaciones y problemas habituales). Las páginas `man/freexplorer-rs.1` y `man/freexplorer-rs-gui.1` (nueva) dicen lo mismo en formato de manual y se comprobaron con `groff -ww` sin avisos. `PHYSICAL_DISK_TEST_PLAN.md` incluye ahora las pruebas físicas de 4096, de `fsck --fix` y de `recover`. Todo existe también en español: `README.es.md`, `docs/es/` (`CLI.md`, `GUI.md`, `COMPILAR.md`), `fuzz/README.es.md` y las páginas de manual en `man/es/man1/` (comprobadas con `groff -k -ww`, sin avisos); cada documento enlaza a su otra versión. `docs/es/COMPARATIVA.md` (y `docs/COMPARISON.md`) compara FATX 1.20 (SourceForge), FATXplorer (desde su información pública), el freeXplorer-rs original y esta versión, con lo que FATX tiene y aquí falta (borrados visibles en el montaje, restaurar en el sitio...), lo que documenta cada proyecto como pendiente (el `TODO` de FATX) y una lista de propuestas que no tiene ninguno de los tres; lo que no está documentado se marca como tal en lugar de darlo por inexistente. Lo que dicen las guías se comprobó con el programa compilado (`ls -l`, `info --usage`, `format` con y sin confirmación, `new-image`, enlaces simbólicos en `put`, `get` sin `--force`) y varias correcciones salieron de ahí: por ejemplo que un diseño completo de consola exige algo más de 5 GiB y que `format` sobre una imagen también pide confirmación.

## Límites que siguen vigentes

- No se probó con un disco real. `diff apply`, la recuperación de sectores defectuosos, las copias y restauraciones siguen requiriendo pruebas controladas con imágenes y luego con un disco físico prescindible. La limpieza de la caché se midió en archivos normales, no sobre un dispositivo de bloque.
- La revalidación del dispositivo reduce el riesgo de usar una lista obsoleta, pero ningún chequeo por nombre/ruta/metadatos puede eliminar por completo las carreras de hardware o identificar de forma infalible todos los adaptadores USB que no exponen un número de serie estable.
- `diff apply` advierte que la copia previa debe guardarse en otro disco físico, pero no puede demostrar que el destino elegido pertenezca a un dispositivo diferente en todas las combinaciones de USB, RAID, volúmenes y sistemas de archivos. Compruébalo manualmente. Aplicar no es atómico: tras un corte, vuelve a ejecutarlo con el mismo `.fxdiff` o restaura el respaldo verificado.
- Un corte de corriente puede dejar dañado lo que se creaba y aún no se había confirmado con un `flush` (por ejemplo una carpeta nueva cuya entrada llegó al disco y su contenido no). Las pruebas simuladas no mostraron daños en lo anterior, pero no sustituyen cortes eléctricos reales, cachés internas de discos ni adaptadores USB.
- El modo de lectura tolerante recupera el contenido legible, pero no puede reconstruir sectores perdidos, y no cubre errores de directorio o metadatos. Los archivos y respaldos resultantes quedan incompletos y los rangos ilegibles se reemplazan por ceros. Un disco muy dañado puede tardar muchísimo; para eso es mejor una herramienta como `ddrescue`.
- Windows y macOS: solo se compilaron `fx-core` y `fx-platform`. No se compiló el módulo de montaje (WinFsp, macFUSE) ni lo que depende de él, y nada se ejecutó allí (eso vale para aquella revisión local; hoy `ci.yml` está configurado para compilar y probar todo el workspace en las seis plataformas, y el resultado se ve en Actions). En Windows no se puede vaciar la caché ni detectar un desmontaje externo.
- La ventana se comprobó visualmente solo con X11 en una pantalla virtual, en modo claro.
- El `.fxdiff` sigue pidiendo el mismo tamaño exacto del disco: un adaptador que recorte el último sector incompleto presentaría otro tamaño y se rechazaría. Un `.fxdiff` creado con esta versión no lo abre la anterior (la identidad cambió), aunque esta sí abre los de la anterior.
- `fsck --fix` y `recover` solo se probaron con imágenes, con daños simulados y con fuzzing. Sacar una carpeta del árbol pierde los nombres de lo que había dentro: está pensado para imágenes o copias, no para el único ejemplar de los datos.
- El fuzzing del lector de `.fxdiff` apenas pasa de la cabecera, porque cada registro lleva un SHA-256 que un fuzzer no puede adivinar. El resto lo cubren las pruebas normales.
- Desde el 26 de diciembre la ventana repara y su explorador crea carpetas, mueve y renombra. Siguen sin estar en ella `new-image`, `rescue` ni `diff undo`.
- **Corregido:** si en una carpeta quedaban entradas después de la marca de fin, `put`, `mkdir` y `mv` podían escribir en esa marca y hacer reaparecer una entrada vieja con los clústeres libres. Ahora esas entradas quedan marcadas como borradas al escribir donde estaba el fin.
- **Cambio de comportamiento:** el primer Ctrl+C durante `get` o `put` ahora detiene la copia y borra el archivo que iba a medias (antes no lo atendían y hacía falta un segundo Ctrl+C, que cortaba el programa).
- La secuencia de validación para una unidad física está en `PHYSICAL_DISK_TEST_PLAN.md`.

## Revisión de seguridad y dependencias (1.0.0-rc.2)

- Se sustituyeron llamadas Win32 de alto nivel por envoltorios seguros de `winsafe`, el acceso manual al Registro por `winreg` y la elevación de la GUI por `winsafe::ShellExecute`.
- Las expresiones `unsafe` explícitas de Windows bajan de 19 a 10 en el árbol de código actual. El FFI restante se limita a IOCTL de dispositivos/archivos, solicitudes de energía, llamadas de versión/descriptores de seguridad de WinFsp y copia de un descriptor a un buffer propiedad de WinFsp. Estos límites requieren revisar handles, validez de punteros, tamaños de buffers y propiedad de memoria; no deben eliminarse solo para reducir el contador.
- Se reemplazó `chrono` por `jiff` debido al aviso de mantenimiento de Chrono. Los tipos públicos de fecha FATX ahora usan `jiff::civil::DateTime`; las aplicaciones que consuman la API deben actualizar ese tipo.
  Ejemplo: reemplaza `chrono::NaiveDateTime` por `jiff::civil::DateTime`; construye valores con `jiff::civil::date(2024, 5, 17).at(13, 45, 30, 0)`. Los campos de fecha FATX siguen siendo hora civil local; la conversión a un instante utiliza la zona horaria del equipo.
- Dependencias revisadas: `jiff` 1.1.1 sustituye a `chrono`; `sha2` 0.11.3, `winfsp` 0.13.3, `winsafe` 0.0.29, `winreg` 0.56.0, `rustix` 1.1.6, `ctrlc` 3.5.4 y `rfd` 0.18.0. Se conserva `fuser` 0.18: la versión 0.22 introduce cambios incompatibles en callbacks FUSE y requiere una migración/pruebas específicas. Se mantienen `eframe`/`egui_extras` 0.37.0 y `windows-sys` 0.61.2 para no mezclar más cambios de API en esta revisión.
- Tras cambiar dependencias, regenera y confirma `Cargo.lock` con `cargo update` antes de publicar una Release (el workflow compila con `--locked`).
