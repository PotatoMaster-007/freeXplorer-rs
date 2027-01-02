# Referencia de la línea de comandos

[English](../CLI.md) · **Español**

`freexplorer-rs` es el programa de línea de comandos. Casi todo lo que hace está también en [la ventana](GUI.md); solo aquí
están, entre otras cosas, `new-image`, `rescue`, `diff undo`, `diff list --full`, `info --find-volumes` y `--json`.
`freexplorer-rs help` muestra una versión corta de esta página, y
`man freexplorer-rs` tiene lo mismo en forma de manual.

- [Lo básico](#lo-básico): destinos, particiones, rutas, seguridad, código de salida
- [Mirar](#mirar): `list`, `info`, `ls`, `fsck`, `recover`, `label`
- [Mover archivos](#mover-archivos): `get`, `put`, `mkdir`, `rm`, `mv`
- [Formatear](#formatear): `format`, `new-image`
- [Copias de seguridad](#copias-de-seguridad): `backup`, `restore`
- [Probar las cosas antes](#probar-las-cosas-antes): `--diff`, `diff list`, `diff apply`, `diff discard`
- [Montar](#montar): `mount`
- [Opciones de todos los comandos](#opciones-de-todos-los-comandos)
- [Recetas](#recetas)
- [Archivos que crea el programa](#archivos-que-crea-el-programa)

## Lo básico

### Destinos

Casi todos los comandos empiezan con un *destino* (*target*), que es uno de estos:

| destino | qué es | ejemplo |
|---|---|---|
| `disk:N` | un disco físico. En Windows `disk:3`, en Linux `disk:sdb`, en macOS `disk:disk2`. `list` los muestra. | `disk:sdb` |
| un archivo | una imagen en bruto de un disco o de una partición, como las que hacen `backup` y `new-image` | `practica.img` |
| una carpeta | una memoria USB que preparó una consola: la carpeta donde está montada (o su carpeta `Xbox360`) | `/run/media/tu/MEMORIA`, `E:\` |

Los discos físicos necesitan un símbolo con permisos de administrador o `sudo` (en Linux se puede dar acceso a un solo disco a
un grupo, mira [COMPILAR.md](COMPILAR.md#usarlo-sin-root-linux)). Los archivos de imagen no necesitan permisos especiales,
así que son el sitio donde practicar.

**Memorias USB.** Una consola no convierte una memoria USB en un disco propio. Guarda lo que sería un disco duro en archivos
llamados `Data0000`, `Data0001` y así, dentro de una carpeta llamada `Xbox360`, y deja el resto de la memoria como está. Da
como destino la carpeta donde está montada la memoria, o su carpeta `Xbox360`, y los archivos se leen y escriben como un solo
disco. `Data0000` dice cuánto ocupan los datos de los archivos que vienen después de los dos primeros, y los archivos tienen
que sumar exactamente eso, o no se abre nada. A una memoria se le puede copiar y de ella sacar, comprobarla, montarla y
probarla como cualquier otro destino, pero no se puede formatear ni restaurar una copia de seguridad sobre ella, porque
quedaría organizada como un disco duro y se escribiría encima del principio de los archivos. Formatea la memoria con la consola. Una
memoria que no muestra sus particiones se puede mirar con `info --find-volumes`.

**Unidades de memoria y discos de kit de desarrollo** también se reconocen. Una unidad de memoria muestra las particiones
`syscache` y `content`, un disco de kit de desarrollo `dashboard` (`xdv`) y `content`. Dónde está cada una se tomó de lo que
hace `fatx`, y nada de eso se ha probado con una unidad de memoria ni un disco de kit reales. Se pueden navegar, copiar a ellas
y de ellas, comprobar y montar, pero `format` organiza un disco como el disco duro de una consola comercial, así que no lo
uses en ellos.

**Sectores.** Un disco de consola normalmente se direcciona en sectores de 512 bytes. `list` e `info` dicen cómo direcciona el
sistema cada disco. `4096 B sectors` suele ser el modo 4K de un adaptador USB, y `512 B sectors, 4096 B physical` es un disco
512e (el disco de portátil de siempre, nada de lo que preocuparse). El programa trabaja en bytes, así que el contenido es el
mismo de una forma y de otra, y el mismo disco visto con uno u otro tipo de adaptador es también el mismo disco para un archivo
de cambios. `put`, `get` (incluido `--tolerate-read-errors`), `mkdir`, `mv`, `rm`, `label`, `fsck`, `format`, `backup` y
`restore` se prueban a través de la propia línea de comandos contra una unidad simulada que solo acepta sectores completos de
4096 bytes.

### Particiones

Un disco duro de consola tiene estas: `content` (juegos y partidas, la grande), `compat` (compatibilidad con Xbox 1), `sysext`
y `sysext2`. `syscache` y `gamecache` también aparecen en la lista. En un disco duro son las cachés de la consola y
normalmente no son FATX; cuando una lleva la firma `XTAF` porque un juego la formateó, se puede **leer** (`ls`, `get`, `fsck`,
`recover`, `mount`) y nunca se escribe. Hay que nombrarla: no se elige sola y `mount all` la deja fuera. Se toma que el volumen
mide 2 GiB, lo que la consola da a cada caché; para una `gamecache` creada con `mkfs.fatx`, que es más larga, se prueba también
esa medida. No se ha probado en un disco real. Una unidad de memoria muestra `syscache` y `content`, y un disco de kit de
desarrollo `dashboard` y `content`. También valen los nombres cortos de `fatx`: `x2` (content), `x1` (compat), `se1`, `se2`,
`sc`, `gc` y `xdv` (dashboard). Una imagen de una sola partición se llama `partition`. Los comandos que reciben una partición la
reciben justo después del destino. Se puede omitir cuando el disco solo tiene una partición FATX que abrir, y si no el comando
lista las que se pueden elegir.

Una memoria USB preparada por una consola muestra `syscache`, `sysext`, `sysext2` y `content`, y ahí las cuatro son FATX.
En la partición `content` de una memoria USB la FAT se toma con entradas de 4 bytes aunque mida menos de 1 GiB, salvo que
la tabla muestre entradas de 2. Aún no se ha probado con una memoria real: haz una copia antes de escribir en una pequeña.

### Rutas

Las rutas dentro del disco usan barras invertidas, empezando por la raíz de la partición: `\Content\0000000000000000`. En un
terminal de Linux o macOS ponlas entre comillas (`'\Games'`) o duplica la barra (`\\Games`), o el terminal se la come. Los
nombres no distinguen mayúsculas (FATX las ignora), tienen como mucho 42 caracteres y solo usan letras sin acentos, dígitos, espacio y
``! # $ % & ' ( ) - . @ [ ] ^ _ ` { } ~``. No valen `" * + , / : ; < = > ? \ |`.
`--cutname` acorta los nombres más largos en vez de rechazarlos, y `put --dry-run` dice de antemano cuáles se rechazarían.

Los tamaños admiten los sufijos `K`, `M`, `G` y `T` en potencias de 1024 (`512M`, `8G`, `1.5T`).

### Seguridad

- Todo es de **solo lectura** salvo que el comando cambie cosas. Los montajes son de solo lectura salvo que pases `--rw`.
- Todo lo que borra un disco te pide que escribas su nombre (`disk 3`), o que pases `--confirm "disk 3"` en un guion.
- El programa se niega a escribir en el disco desde el que arranca el ordenador y en cualquier disco con letras de unidad o
  sistemas de archivos montados, salvo que pases `--allow-pc-disk`.
- Los comandos que escriben en un volumen y los montajes de lectura y escritura hacen antes una comprobación y **rechazan un
  volumen con errores estructurales**. Usa `fsck --fix` (mejor con `--diff`, mira más abajo) para arreglarlo antes.
- `--diff ARCHIVO` convierte cualquier comando en un ensayo: no se escribe en el disco y los cambios van a un archivo que
  puedes revisar, aplicar o tirar.
- Sacar datos **de** un volumen dañado siempre está permitido: `get`, `ls`, `recover`, `backup` y los montajes de solo lectura
  no se niegan.

### Código de salida

`0` éxito, `1` el comando no se pudo hacer (o terminó con algo que falló o con un aviso, como `get` saltando una carpeta
dañada o rellenando con ceros partes ilegibles), `2` el comando se usó mal, `130` cancelado con Ctrl+C. Excepción: `backup` y `restore` interrumpidos salen con `1`, igual que un borrado sin confirmar.

## Mirar

### `list [--scan]`

Muestra los discos conectados a este ordenador y cómo se direcciona cada uno (`512 B sectors`, o `512 B sectors, 4096 B
physical` para un disco 512e), con una nota cuando no son los sectores de 512 bytes que normalmente muestra un disco de consola.
`--scan` además mira dentro de cada disco para decir cuáles tienen un disco de Xbox 360; eso solo funciona como root o
administrador, y un disco con sistemas de archivos montados aparece como `[has file systems mounted]` y no se abre.

### `info <destino> [--usage] [--find-volumes]`

Muestra las particiones de un disco o imagen: nombre, tamaño, desplazamiento, formato y, para un disco, cómo se direcciona.
`--usage` añade cuánto se usa de cada partición. `--find-volumes` lee todo el disco y dice dónde está cada volumen XTAF o FATX,
para un disco que no se reconoce (y es la forma de mirar una memoria USB que no muestra nada).

Además muestra, cuando el disco los tiene:

- **Sector de seguridad** (disco duro de 360): modelo, firmware, número de serie, sectores que la consola puede usar, el
  logo de Microsoft (tamaño y si coincide con el hash que guarda el sector), ese hash y la firma RSA. La firma se lee pero
  **no se comprueba**.
- **Memoria USB:** quién la configuró (una consola Xbox 360 o Microsoft, según el tamaño del certificado), el ID del dispositivo y
  las velocidades de lectura y escritura en KB/s que se anotaron al configurarla. La firma no se verifica.

En una unidad de memoria, la *System Cache* es una caché de consola (SFCX según free60), no una partición FATX: solo se trata como
FATX, y se puede abrir, si de verdad lleva la firma `XTAF`.

Algunos volúmenes solo se leen, e `info` dice por qué: el maquetado para un tamaño distinto del de la consola, el
formateado para [Bad Storage](BAD_STORAGE.md), el que tiene clústeres de más de 64 KB (se leen hasta 512 KB) y aquel
cuyo directorio raíz no se lee como tal mientras la tabla tiene archivos en uso.

### `ls <destino> [partición] [ruta] [-l]` (alias `dir`)

Lista una carpeta (la raíz por defecto). `-l` añade los atributos, el tamaño y la fecha de cada entrada.

### `fsck <destino> [partición] [--fix [--auto | --yes | --no] | --no-fat]`

Comprueba si una partición tiene daños y dice lo que encontró. Sin `--fix` solo mira.

Con `--fix` pregunta cada reparación, una a una, y no cambia nada a lo que no se haya dicho que sí:

| encuentra | ofrece |
|---|---|
| una cadena que da vueltas, sale del volumen o termina en un clúster libre o malo | cortar la cadena después del último clúster que está bien; si ninguno lo está, dejar un archivo vacío (o quitar la entrada de una carpeta) |
| un archivo cuyo tamaño es mayor que lo que contiene su cadena | poner su tamaño a lo que contiene la cadena |
| una cadena más larga de lo que necesita su tamaño | liberar los clústeres del final (`[y/N]`), o dejar el archivo tan grande como la cadena |
| clústeres compartidos por dos archivos | darle a uno una copia propia, o cortar su cadena antes de ellos, o quitar su entrada |
| una carpeta o archivo cuya entrada no tiene clúster | quitar la entrada, o dejarla como un archivo vacío |
| una carpeta que no se puede leer porque algunas entradas tienen una longitud de nombre que ninguna entrada puede tener | **marcar esas entradas como borradas**: la carpeta vuelve a leerse y lo que apuntaban va a `lost_found` |
| la misma carpeta, con más de 4096 entradas, que son las que lee una consola | terminarla después de las 4096 primeras (`[y/N]`) |
| una carpeta ilegible, cuando se han rechazado las ofertas anteriores | **sacar la carpeta** del árbol (`[y/N]`), mira más abajo |
| clústeres que no son de nadie | mover cada cadena a `lost_found` como un archivo llamado `FILE000`, `FILE001`..., o liberarlos (`[y/N]`) |
| en un volumen de 360, una cadena que acaba en algo distinto de `0xFFFF` o `0xFFFFFFFF` | escribir la marca correcta (no pierde nada) |
| dos entradas con el mismo nombre en una carpeta, sin distinguir mayúsculas | renombrar la segunda (`nombre~1.ext`) |

Cada pregunta tiene una respuesta que no pierde nada, que es la que se ofrece (`[Y/n]`). Todo lo que podría perder algo es
`[y/N]`: liberar clústeres, terminar una carpeta en 4096 entradas, sacar una carpeta.

- `--auto` responde solo con las que no pierden nada y deja el resto.
- `--yes` responde que sí a todas las preguntas, salvo que **nunca libera clústeres que no son de nadie** y nunca saca una
  carpeta (eso solo se ofrece cuando rechazaste marcar las entradas).
- `--no` responde que no a todo, que es una forma de ver qué se preguntaría.

**Sacar una carpeta** pierde los nombres que había dentro y nada más. Los clústeres de la propia carpeta y todo lo que
había en ella (también las subcarpetas) se mueven a `lost_found` como archivos, y `lost_found\README.txt` dice qué carpeta
era, por qué, y qué `FILE` guarda sus entradas tal como estaban. La nota se amplía si ya hay una de una reparación anterior.
La raíz no se puede sacar: solo se le aplican las dos primeras ofertas.

Los clústeres que no son de nadie solo se miran cuando ya no quedan errores, porque una carpeta que no se puede leer puede
estar escondiendo los archivos que son sus dueños. El nombre `lost_found` no lleva el `+` que usa `fatx`, porque la consola
no lo acepta en un nombre.

**Marcas de fin de cadena.** La consola solo da por buenos `0xFFFF` y `0xFFFFFFFF`. Los demás valores desde `0xFFF8` se
siguen leyendo como un final, así que el archivo se puede copiar, pero `fsck` los marca como error y, mientras estén, no se
escribe en el volumen.

**Carpetas escritas por otras herramientas.** FATXplorer admite más de 4096 entradas en una carpeta. Aquí una carpeta así
no se puede leer, y `--yes` aceptaría terminarla en la entrada 4096: mira antes con `fsck` sin `--fix`.

Una reparación cambia el volumen. Pruébala antes con `--diff ARCHIVO`, o haz una copia del disco.

**`--no-fat` (o `-f`): cuando lo dañado es la FAT.** Sirve para lo mismo que `fsck.fatx --nofat`: la comprobación no juzga la
FAT, así que en vez de una queja por cada cadena rota ves lo que contienen las carpetas. Solo informa de lo que una entrada dice
por sí misma (nombres que no se pueden leer, una carpeta o archivo sin clúster, un clúster fuera del volumen, un tamaño mayor
que el volumen). Para listar una carpeta sigue haciendo falta su cadena; cuando no se puede seguir, solo se lee su primer
clúster, así que pueden faltar entradas. Las cadenas, los tamaños frente a las cadenas y los clústeres compartidos o perdidos
**no** se miran, así que un resultado limpio no significa que el volumen esté sano. No se puede combinar con `--fix`.

### `recover <destino> [partición] [--extract CARPETA] [--path TEXTO] [--only-intact] [--all] [--by-date] [--leaked-as-free | --no-leaked-chains] [--restore [--uncertain] [--allow-pc-disk]]`

Busca archivos y carpetas que se borraron y dice lo seguro que está de cada uno. **Solo `--restore` escribe en el disco.**

Borrar algo solo cambia el primer byte de su entrada, así que su nombre, tamaño y fecha siguen ahí, pero la lista de clústeres
en que estaba no: el sistema de archivos la libera. Entonces los clústeres se adivinan, como lo hace `fatx`: desde el primer
clúster se van tomando los libres uno tras otro hasta que hay los suficientes para el tamaño. Cada archivo se adivina por
separado, y luego se comparan las suposiciones:

- **intact** (intacto): sus clústeres estaban libres y seguidos. Si se escribió así y nada lo sobrescribió, está como estaba.
- **scattered** (disperso): hubo que saltar clústeres en uso (o se incorporó una cadena de clústeres perdidos), así que pudo
  estar en trozos o estar parcialmente sobrescrito.
- **contested** (disputado): la suposición de otro archivo borrado tiene algunos de los mismos clústeres, y nada dice cuál de
  los dos es. A diferencia de `fatx`, un clúster que dos archivos borrados quieren no se le quita a uno para dárselo al otro
  salvo que lo pidas con `--by-date`, porque eso puede quitárselo a un archivo que nunca se tocó: los dos se quedan con su
  suposición, y cada uno dice con qué otro archivo compite y cuál es más nuevo.
- **lost** (perdido): su primer clúster vuelve a estar en uso o no hay suficientes clústeres libres.

`--extract CARPETA` copia a este ordenador lo que se puede leer, con las carpetas en que estaba, y un `recovery-report.txt` que
dice lo que vale cada uno; un nombre que ya existe recibe otro. `--path TEXTO` se queda con lo que tenga el texto en su ruta,
`--only-intact` deja fuera el resto, `--all` lista también lo perdido, y `--no-leaked-chains` no incorpora cadenas de clústeres
que no son de nadie. Un archivo cuya entrada se reutilizó para otro
no deja nada que encontrar, y una suposición es solo una suposición: mira lo que sea disperso o disputado antes de fiarte. Un
volumen donde una carpeta vuelve a otra de más arriba se recorre sin dar vueltas.

Se puede elegir cómo se hacen las suposiciones. Son las opciones de `fatx`, y `mount --deleted` también las admite:

| opción | efecto | en `fatx` |
|---|---|---|
| (nada) | las fechas no le quitan nada a nadie; se puede incorporar una cadena de clústeres perdidos; los demás perdidos se apartan | `--nodate` para las fechas |
| `--by-date` | el archivo modificado más tarde se queda con los clústeres que quieren dos borrados, y el más antiguo busca más adelante (se pierde si era su primer clúster). Las carpetas conservan el suyo, y los archivos modificados en el mismo momento siguen disputados | lo que hace por defecto |
| `--no-leaked-chains` | no se incorporan cadenas que no son de nadie | |
| `--leaked-as-free` | los clústeres que no son de nadie cuentan como libres, así que se puede suponer que eran de un borrado; lo que tome uno es como mucho **scattered** | `--nolost` |

`fatx --nofat` se salta el ofrecimiento de rescatar cadenas perdidas después de recuperar. `recover` nunca hace eso: quien las
mueve a `lost_found` es `fsck --fix`.

`--restore` devuelve cada archivo a su sitio, dentro del volumen. Solo escribe las entradas de la FAT de clústeres que no son
de nadie y la entrada de carpeta; los datos no se tocan, así que no puede dañar un archivo que esté ahí. Sí puede devolverte
un archivo con el contenido equivocado si la suposición falló, y por eso sin `--uncertain` solo restaura los **intact**.
`--uncertain` añade los dispersos y disputados. Los perdidos, nunca.

- Si el archivo estaba en una carpeta borrada, la carpeta vuelve primero. Lo demás que había en ella sigue borrado, y se puede
  restaurar después. De una carpeta borrada solo se conoce su primer clúster.
- Se salta, diciendo por qué, lo que ya no puede volver: hay algo con el mismo nombre, sus clústeres vuelven a estar en uso,
  la carpeta en la que estaba ya no existe, o el clúster de la carpeta tiene ahora otra cosa. De dos archivos que quieren los
  mismos clústeres solo vuelve el primero.
- Se niega a escribir en un volumen con errores. Al terminar comprueba el volumen entero.
- Puedes ensayarlo sin tocar el disco: `recover ... --restore --diff prueba.fxdiff`, y luego `diff list` y `diff apply`.

### `label <destino> [partición] [NOMBRE | --clear]`

Muestra la etiqueta del volumen, o la cambia (15 caracteres como máximo) o la quita (`--clear`). La etiqueta es lo que la
consola y el administrador de archivos muestran para la partición.

## Mover archivos

### `get <destino> [partición] <ruta> <destino-en-el-PC> [--force] [--quiet] [--tolerate-read-errors [--max-unreadable TAMAÑO]]`

Copia un archivo o una carpeta del disco a este ordenador. `--force` reemplaza lo que ya está (sin ello, un nombre que ya
existe se salta y cuenta como un fallo), `--quiet` imprime menos.

`--tolerate-read-errors` es para un disco que falla: la parte de un archivo que no se puede leer se sustituye por ceros y se
lista en un informe `.bad-sectors.txt` junto a la copia (los sectores que van seguidos son una sola entrada), y el comando
termina con un estado de aviso. Cuando una lectura falla, se vuelve a intentar en trozos tan grandes como un sector del disco
(512 bytes, o 4096 en un disco que muestra sectores de 4096 bytes), así que un sector malo se pide una vez y no ocho, que en un
disco que falla es la diferencia entre una espera y otra mucho más larga. Se detiene, conservando lo copiado, cuando
`--max-unreadable` (64M si no se indica) seguidos no se pueden leer, que casi siempre es un cable que se soltó o un disco que
dejó de responder. Esto solo cubre el contenido de los archivos: una carpeta o la tabla de archivos que no se pueda leer termina
la copia.

Una carpeta cuya entrada apunta a otra que ya se copió (un daño que `fsck` informa como un clúster que «loops back») se salta
y se informa, y el comando termina con un estado de fallo. No da vueltas y vueltas.

### `put <destino> [partición] <origen> <ruta> [--force] [--quiet] [--verify] [--dry-run]`

Copia un archivo o una carpeta al disco. Si `ruta` es una carpeta que existe, el origen va dentro; si no, `ruta` es el nombre
nuevo.

- `--dry-run` no escribe nada y dice qué nombres rechazaría o acortaría FATX, y qué carpetas chocarían porque FATX ignora las
  mayúsculas.
- `--verify` hace permanente lo escrito, le pide al sistema que olvide lo que recuerda del disco (Linux, y discos en bruto de
  macOS; donde no puede, lo dice y la relectura puede venir de la memoria), relee cada archivo copiado y compara el SHA-256 con
  el del origen. Al final abre el volumen de nuevo desde cero y lo comprueba, así que también se detecta una FAT o una carpeta
  dañadas. Una diferencia es un fallo, y el archivo copiado no se deshace.

Los enlaces simbólicos del PC no se siguen: cada uno se salta y cuenta como un fallo.

### `mkdir <destino> [partición] <ruta>`, `rm <destino> [partición] <ruta> [-r] [--dry-run]`, `mv <destino> [partición] <de> <a>`

Crean una carpeta, quitan un archivo o carpeta (`-r` para una carpeta con cosas dentro), mueven o renombran. `rm -r` mira todo
lo que borraría antes de borrar nada, y se niega (sin borrar nada) si una carpeta vuelve a otra de más arriba.
No pide confirmación: `-r` es el consentimiento, y `--dry-run` lista lo que se borraría sin cambiar nada. Ver [las políticas de la v1.0](POLITICAS_V1.md).

## Formatear

### `format <destino> (--all | --partitions a,b | --whole) [--label NOMBRE] [--cluster-size 16K] [--dry-run] [--yes | --no] [--confirm "disk 3"]`

**Borra.** Organiza un disco como el de una consola y crea los sistemas de archivos.

- `--all` formatea todas las particiones de una estructura de consola (las particiones del sistema se crean si el disco no las
  tiene).
- `--partitions content,compat` formatea solo esas (`--partitions compat` es la forma de rehacer solo la partición de
  compatibilidad con Xbox 1).
- `--whole` crea un volumen que ocupa toda la imagen; solo para archivos de imagen.
- `--cluster-size` (de 4K a 64K) elige el tamaño de clúster de Content, o del volumen con `--whole`; sin él son 16K (más
  en particiones de varios TB). `compat`, `sysext` y `sysext2` usan siempre 16K.
- `--label` pone nombre a Content, o al volumen con `--whole`. `--dry-run` muestra lo que se escribiría y no escribe nada.
- Content llega siempre hasta el final de lo que la consola ve del disco. El disco no guarda su longitud, así que uno
  más corto se leería después en el sitio equivocado.
- `--compat-flavor xbox360|xbox1` elige cómo se formatea la partición de compatibilidad: `xbox360` (por defecto, `XTAF`
  *big-endian*) o `xbox1` (`FATX` *little-endian*, al estilo de la Xbox original). Ninguna de las dos se ha probado en una
  consola.
- Lista lo que se va a borrar y pide confirmación: un disco necesita que escribas su nombre (`disk 3`) o `--confirm "disk 3"`,
  y una imagen necesita que escribas `yes` o `--yes`. Sin ninguna de las dos cosas, no se cambia nada.
- `--no` (o `-n`) responde de antemano que no a esa pregunta: se muestra el plan, no se pregunta ni se escribe nada, y el
  código de salida es el de una negativa (1). No se puede usar con `--yes` ni `--confirm`.

No sirve para memorias USB (formatéalas con la consola), unidades de memoria ni discos de kit de desarrollo.

En un kit de desarrollo `format` se rechaza, y también Content en un disco formateado para Bad Storage: ver
[Bad Storage](BAD_STORAGE.md).

### `new-image <archivo> --size 8G [--partition] [--label NOMBRE] [--cluster-size 16K]`

Crea una imagen vacía para practicar: un disco entero organizado como el de una consola (hacen falta algo más de 5 GiB: `5G` no llega y
`6G` sí; el archivo solo ocupa el espacio de lo que se escribe), o con `--partition` una sola partición de cualquier tamaño. La imagen sale ya formateada. No
acepta las opciones de los demás comandos.

## Copias de seguridad

Una copia de seguridad es una copia en bruto de cada sector, el tipo de imagen que hace `dd`, de todo el disco, con todas sus
particiones, con un archivo `.sha256` al lado que se comprueba antes de restaurar. Las partes vacías no se guardan donde el
sistema de archivos lo permite (`--no-sparse` las guarda).

### `backup <destino> <archivo> [--no-verify] [--no-sparse] [--tolerate-read-errors [--max-unreadable TAMAÑO]]`

Salvo con `--no-verify`, el archivo se relee después de pedirle al sistema que olvide lo que recuerda de él, de modo que la
comprobación prueba lo que llegó al disco y no la memoria.

`--tolerate-read-errors` es para un disco viejo o que falla. Funciona en dos pasadas: primero cada parte que se lee bien de una
vez, para que la mayoría sana quede a salvo antes de pedir las partes dañadas, y luego las partes que no se pudieron leer
enteras, sector a sector. Lo que no se puede leer se sustituye por ceros y se lista en un informe `.bad-sectors.txt`, y la copia
se marca como **incompleta**, en el informe y en el `.sha256`, así que borrar el informe no quita la marca. Se rinde y borra lo
que escribió cuando `--max-unreadable` (64M si no se indica, mínimo 512 bytes) seguidos no se pueden leer. Se puede parar en
cualquier momento. Un disco que falla puede tardar segundos por cada sector malo: para un daño así usa `rescue`, que se puede parar y
continuar.

### `rescue <destino> <archivo> [--map ARCHIVO] [--retries N] [--reverse]`

Saca de un disco que falla todo lo que se pueda a una imagen, como hace GNU `ddrescue`. El disco solo se lee.

1. **Copia:** lee trozos grandes y, si uno falla, salta hacia delante para alejarse del daño. Son tres pasadas: hacia
   delante, hacia atrás sobre lo saltado, y una que no salta nada.
2. **Recorte:** en cada trozo fallido lee sector a sector desde los dos extremos hasta el primer sector malo.
3. **Raspado:** lee los sectores que quedaron en medio.
4. **Reintentos:** con `--retries N` pide N veces más los sectores malos, cambiando de dirección cada vez (0 si no se indica).

El **mapa** (`<archivo>.map`, o el que digas con `--map`) anota qué está hecho. Si paras con Ctrl+C, se va la luz o el disco
deja de responder, **ejecuta el mismo comando otra vez** y sigue donde estaba, sin volver a leer lo ya rescatado. Antes de
seguir comprueba que el disco sea el mismo. El mapa usa el formato de `ddrescue`, así que sus herramientas lo entienden y
`ddrescue` puede continuar la copia (y `rescue` una suya, si la imagen y el mapa son del disco entero). `--reverse` empieza
por el final.

Mientras no termine sin ningún sector malo, la imagen está marcada como incompleta y `restore` la rechaza sin
`--allow-incomplete`. Al terminar se escribe el `.sha256` y, si faltó algo, la lista `.bad-sectors.txt`, donde eso es ceros;
el comando sale entonces con 1. Guarda la imagen en otro disco físico. Si el disco deja de responder del todo, se para en
vez de marcar como malo lo que queda.

### `restore <archivo> <destino> [--keep-header] [--no-verify] [--allow-incomplete] [--confirm "disk 3"] [--yes]`

**Borra el destino.** Escribe una copia de seguridad en un disco para dejarlo como un clon exacto. La copia se comprueba primero
con su `.sha256`, el destino tiene que ser al menos tan grande como el disco del que salió la copia, y el disco se relee después
salvo con `--no-verify`. Una copia incompleta se rechaza salvo con `--allow-incomplete`, porque el disco que crea carece de los
datos que no se pudieron leer. `--keep-header` deja como está el primer medio megabyte del destino (su sector de seguridad), lo
cual solo sirve para un disco que la consola ve con el mismo tamaño que el original.

`restore` rechaza además, antes de escribir nada, un destino en el que los archivos de un volumen empezarían en otro
sitio, que es lo que pasa con un disco mayor cuando no hay sector de seguridad o está formateado para Bad Storage. Ver
[Bad Storage](BAD_STORAGE.md).

## Probar las cosas antes

`--diff ARCHIVO` va en cualquier comando que abra un disco o una imagen (es la forma segura de probar `put`, `rm`, `mv`,
`mkdir`, `label`, `fsck --fix` y `mount --rw` en un disco real). El disco se abre de solo lectura y cada cambio va a `ARCHIVO`,
que se crea la primera vez que se escribe algo. Pásale el mismo `ARCHIVO` a los comandos siguientes para ver los cambios, y
omítelo para ver el disco tal como está.

A qué está atado el archivo: a la longitud exacta del disco y a lo que hay guardado en cinco puntos de él, no a cómo está
conectado ni al tamaño de sector con que se muestra. El mismo disco en otro puerto, por otro adaptador USB (de sectores de 512
o de 4096 bytes) o con otro número de disco sigue sirviendo, y también una imagen que se movió, renombró o copió. El archivo
guarda una nota del disco y de cómo estaba conectado, y `diff list` y `diff apply` la muestran (`Made for:`, `Used with:`). Un
disco distinto, o este mismo después de haberlo escrito de otra forma, se rechaza. Los archivos de las primeras versiones
(`FXDIFF01`) hay que volver a crearlos.

### `diff list <destino> --diff ARCHIVO [partición] [--full]` (alias `diff show`)

Compara los cambios con el disco y lista lo que se añadió (`+`), cambió (`~`) o quitó (`-`). Se puede parar y no escribe
nada.

Solo se lee el contenido de los archivos que pueden diferir. Un archivo que ocupa exactamente las mismas posiciones en los
dos lados, ninguna de ellas en un bloque del archivo de cambios, tiene por fuerza el mismo contenido, y no se lee. `--full`
lo lee todo: tarda mucho más en un disco grande, y además descubre archivos que no se pueden leer, aunque no hayan cambiado.

### `diff apply <destino> <ARCHIVO> <copia> [--confirm "disk 3"] [--yes]`

Pide confirmación (un disco real necesita que escribas su nombre o `--confirm`, una imagen acepta `--yes`), hace una **copia de
seguridad verificada de todo el disco** en `<copia>` (guárdala en otro disco físico), escribe los cambios y luego vuelve a
comprobar el disco. El archivo de cambios se conserva. Cada bloque se comprueba justo antes de escribirlo y un disco que haya
cambiado desde entonces se rechaza.

Aplicar no es atómico. Si se interrumpe (corte de luz, disco que falla), ejecuta `diff apply` de nuevo con el mismo archivo:
mira cada bloque, salta los que ya son lo que los cambios dejan, escribe el resto y rechaza cualquier cosa inesperada. `diff
list` dice cuántos bloques ya están escritos. La copia que se hace al continuar es del disco tal como está entonces, así que
guarda también la del primer intento; la otra salida segura es restaurar la primera copia. La escritura no se puede parar una
vez que ha empezado, porque un disco a medio escribir es peor que uno terminado. Parar mientras se hace la copia es seguro.

### `diff undo <destino> <ARCHIVO> <copia> [--confirm "disk 3"] [--yes]`

Deshace un `diff apply`: copia de vuelta, desde la copia de seguridad hecha antes de aplicar, **solo los bloques que se
escribieron**, sin restaurar el disco entero. Antes de escribir nada comprueba cada uno de esos bloques:

- la copia tiene exactamente lo que había antes del cambio (por su SHA-256, guardado en el archivo de cambios), y
- el disco tiene eso o lo que el cambio puso. Cualquier otra cosa se escribió después, y se rechaza.

Además simula el resultado y le pasa `fsck`: si quedara con más errores que antes de aplicar, porque algo se escribió en
otra parte del disco (por ejemplo, la consola), se niega. En ese caso la vuelta atrás es `restore` con la copia entera. La
copia tiene que ser la del primer `diff apply`; la hecha al continuar uno interrumpido no sirve. Si `undo` se interrumpe,
ejecútalo otra vez. El archivo de cambios se conserva, así que se puede volver a aplicar.

### `diff discard <ARCHIVO> [--yes]` (alias `diff drop`)

Borra un archivo de cambios, después de preguntar. Solo borra archivos que sean archivos de cambios.

## Montar

### `mount <destino> [partición|all] [--rw] [--letter X: | --folder RUTA] [--hold SEGUNDOS] [--uid N] [--gid N] [--mask 022] [-o OPCIONES] [--deleted [--by-date] [--leaked-as-free | --no-leaked-chains]] [--background [--log ARCHIVO]]`

Muestra una partición como una unidad (Windows) o una carpeta (Linux, macOS) en tu explorador de archivos. Necesita WinFsp en
Windows, FUSE 3 en Linux y macFUSE en macOS. De solo lectura salvo con `--rw`.

| opción | significado |
|---|---|
| `--rw` | permitir escribir |
| `--deleted` | Linux y macOS: muestra también los archivos y carpetas borrados, en su sitio, para copiarlos fuera (como `fusefatx -r`). Solo en lectura: no se puede usar con `--rw` |
| `--letter X:` | Windows: la letra de unidad. Sin ella se toma una libre, contando hacia atrás desde la Z |
| `--folder RUTA` | Linux y macOS: dónde montar. Sin ella, una carpeta con el nombre de la partición dentro de `freeXplorer-rs` en tu carpeta personal |
| `--hold SEGUNDOS` | se desmonta sola pasado este tiempo. No se puede usar con `--background` |
| `--uid N`, `--gid N` | a quién pertenecen los archivos (Linux y macOS). Por defecto, el usuario que ejecuta el programa |
| `--mask 022` | bits de permiso que nadie tiene, como una umask (Linux y macOS). `022` muestra las carpetas como 755 y los archivos como 644. Un montaje en el que no se puede escribir nunca muestra bits de escritura |
| `-o OPCIONES` | opciones de FUSE como las toma `mount -o`, separadas por comas y repetibles: `allow_other`, `allow_root`, `default_permissions`, `noexec`, `nosuid`, `auto_unmount`... `ro` y `rw` significan lo mismo que omitir o dar `--rw` |
| `--background` | monta y sigue en segundo plano, sin terminal, hasta que el disco se desmonte desde fuera (`fusermount3 -u CARPETA`, `umount`) o el proceso reciba SIGTERM; lo que quedaba sin escribir se guarda antes |
| `--log ARCHIVO` | con `--background`, guarda en `ARCHIVO` lo que imprime la copia en segundo plano |

`--daemon` es un alias de `--background`.

Con `--deleted`, las opciones `--by-date`, `--leaked-as-free` y `--no-leaked-chains` eligen cómo se suponen los borrados, igual
que en `recover`.

Con `--deleted` los borrados se buscan una vez, al montar. Aparecen los que todavía se pueden leer; si su nombre lo usa otro
archivo de la carpeta, llevan ` (deleted)` antes de la extensión. Que aparezca no garantiza que el contenido esté entero:
`recover` dice lo seguro que está de cada uno (**intact**, **scattered**, **contested**) y busca además entre clústeres sueltos.

Sin `--background` el comando se queda en primer plano hasta que pulses Enter o Ctrl+C, y también termina cuando el disco se
desmonta desde fuera. Desmonta antes de desconectar el disco.

## Opciones de todos los comandos

Todos los comandos que abren un disco o una imagen aceptan estas (todos salvo `list`, `format`, `new-image`, `backup`, `rescue`,
`restore` y `diff discard`; `diff apply` y `diff undo` rechazan `--offset` y `--size`):

- `--diff ARCHIVO`: mira [Probar las cosas antes](#probar-las-cosas-antes).
- `--offset POS --size N`: la partición FATX empieza en el byte `POS` (`0x130EB0000`, `4G` o bytes sueltos) y mide `N` (`8G`,
  `512M`), para volcados y discos que no están organizados como los de una consola. Tiene que haber una firma XTAF o FATX en
  `POS`, y el tamaño tiene que ser exacto, porque decide dónde está la tabla de archivos.
- `--cutname`: acorta los nombres de más de 42 caracteres en vez de rechazarlos. Un nombre largo se convierte en su principio,
  una `~`, seis dígitos hexadecimales de un hash del nombre completo y su extensión, así que el mismo nombre da siempre el
  mismo resultado y los nombres que solo difieren después del corte siguen siendo distintos. El nombre largo sigue funcionando
  mientras se dé `--cutname`.
- `--allow-pc-disk`: permite escribir en un disco que el programa toma por un disco del PC. No lo hagas.

## Ayuda y versión

`freexplorer-rs help` (o `--help`, `-h`) muestra el resumen y `freexplorer-rs version` (o `--version`) la versión.

## Salida para scripts (`--json`)

`list`, `info`, `fsck` y `diff list` aceptan `--json`: escriben en la salida estándar un solo documento JSON, con tamaños y
desplazamientos en bytes. Los errores del programa siguen yendo a la salida de errores y los códigos de salida no cambian
(`fsck` sale con 1 si quedan errores, y aun así escribe el documento).

| comando | campos |
|---|---|
| `list --json` | `elevated`, `scanned`, `disks[]`: `target`, `path`, `model`, `bus`, `removable`, `size_bytes`, `sector_size`, `physical_sector_size`, `system_disk`, `mounted_file_systems`, `kind`, `error` |
| `info <destino> --json` | `target`, `sector_size`, `physical_sector_size`, `kind`, `visible_bytes`, `security_sector`, `bad_storage`, `security` (`model`, `firmware`, `serial`, `sectors`, `claimed_bytes`, `logo_hash`, `logo` (`bytes`, `png`, `matches_hash`) o `null`, `signature`), `usb` (`configured_by`, `certificate_size`, `device_id`, `data_bytes`, `read_speed_kb_s`, `write_speed_kb_s`), `volumes_found` (con `--find-volumes`), `partitions[]`: `id`, `name`, `offset`, `size_bytes`, `state`, `format`, `cluster_bytes`, `fat_bits`, `label`, `used_bytes` y `total_bytes` (con `--usage`), `error`, `read_only`, `read_only_reason` |
| `fsck <destino> --json` | `partition`, `result`, `errors`, `warnings`, `directories`, `files`, `file_bytes`, `used_clusters`, `fat_checked`, `issues[]`: `severity`, `message`; y `repair` |
| `diff list <destino> --diff ARCHIVO --json` | `changes_file`, `partition`, `made_for`, `connected_differently`, `applied_blocks`, `total_blocks`, `changes[]`: `change`, `path`, `folder`, `size_bytes`; `changed_blocks`, `changed_bytes` |

- `kind` es `hard_drive`, `partition_image`, `memory_unit`, `devkit`, `usb_drive` o `unknown`; en `list` es `null` si no se
  miró dentro (`--scan` con permisos).
- `state` es `ok`, `not_fatx`, `unformatted` o `damaged`. `result` es `clean`, `warnings` o `errors`. `change` es `added`,
  `changed` o `removed`.
- Con `--fix` hace falta `--yes`, `--no` o `--auto`, porque no puede pararse a preguntar. `repair` trae `fixed`, `declined`,
  los contadores de clústeres, `proposals[]` (qué se propuso y si se aceptó) y `before` (la comprobación anterior); los
  campos de fuera son los de después de reparar.
- La lista `issues` puede venir recortada en un volumen muy dañado; `errors` y `warnings` cuentan todos.

```bash
freexplorer-rs fsck xbox.img content --json | jq -r '.result'
```

## Recetas

**Copiar un juego a un disco, y estar seguro de que llegó**

```
sudo freexplorer-rs put disk:sdb content ~/juegos/MiJuego '\Content\0000000000000000\4D5307E6' --dry-run
sudo freexplorer-rs put disk:sdb content ~/juegos/MiJuego '\Content\0000000000000000\4D5307E6' --verify
```

**Ensayar un cambio en un disco real, mirarlo y aplicarlo detrás de una copia de seguridad**

```
sudo freexplorer-rs put disk:sdb content ~/juegos/MiJuego '\Games' --diff ~/prueba.fxdiff
sudo freexplorer-rs ls disk:sdb content '\Games' --diff ~/prueba.fxdiff
sudo freexplorer-rs diff list disk:sdb --diff ~/prueba.fxdiff content
sudo freexplorer-rs diff apply disk:sdb ~/prueba.fxdiff /media/otro/antes.img --confirm "disk sdb"
```

**Un disco que empieza a fallar: sacarlo todo**

```
sudo freexplorer-rs rescue disk:sdb /media/otro/xbox.img
freexplorer-rs fsck /media/otro/xbox.img content
freexplorer-rs get /media/otro/xbox.img content '\Content' ~/rescatado
freexplorer-rs recover /media/otro/xbox.img content --extract ~/recuperado
```

Si `rescue` se para, repite el mismo comando y sigue donde estaba. Desde la segunda línea, trabaja con la copia, no con
el disco que falla.

**Un volumen que se rechaza por errores estructurales**

```
freexplorer-rs fsck practica.img content                          # ver qué está mal
freexplorer-rs fsck practica.img content --fix --diff arreglo.fxdiff   # ensayar la reparación, respondiendo las preguntas
freexplorer-rs diff list practica.img --diff arreglo.fxdiff content    # ver qué cambiaría
freexplorer-rs fsck practica.img content --fix                    # hacerlo de verdad, tras una copia de seguridad
```

**Montar para tu propio usuario, en segundo plano (Linux)**

```
sudo freexplorer-rs mount disk:sdb content --rw --folder /mnt/xbox --uid $(id -u) --gid $(id -g) --background
fusermount3 -u /mnt/xbox
```

**Practicar sin riesgo**

```
freexplorer-rs new-image practica.img --size 8G
freexplorer-rs format practica.img --all --dry-run
freexplorer-rs format practica.img --all --yes
freexplorer-rs mount practica.img content --rw --letter X: --hold 600
```

## Archivos que crea el programa

| archivo | lo crea | qué es |
|---|---|---|
| `NOMBRE.sha256` | `backup` | la suma de comprobación de la copia, y la marca de que está incompleta cuando lo está |
| `NOMBRE.bad-sectors.txt` | `backup`, `get` con `--tolerate-read-errors` | los rangos que no se pudieron leer y se rellenaron con ceros |
| `recovery-report.txt` | `recover --extract` | lo que vale cada archivo recuperado |
| `lost_found\FILE000`... | `fsck --fix` | cadenas de clústeres que no eran de nadie, guardadas como archivos |
| `lost_found\README.txt` | `fsck --fix` | qué carpetas se sacaron, y qué `FILE` guarda qué |
| `*.fxdiff` | `--diff` | los cambios de una prueba |
