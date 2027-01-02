# Políticas para la v1.0

[English](../V1_POLICIES.md) · **Español**

## Confirmaciones según el riesgo

| Nivel | Operaciones | CLI | Ventana |
| --- | --- | --- | --- |
| Destruye una unidad entera | `format`, `restore` | Escribir el nombre del disco, o `--confirm` (`--yes` solo en imágenes) | Escribir la frase de confirmación |
| Cambia muchas cosas a la vez | `fsck --fix`, `diff apply` | Pregunta o confirmación explícita | Pregunta por cada arreglo o antes de aplicar |
| Borra | `rm`, `rm -r` | `-r` es el consentimiento; `--dry-run` enseña antes qué se borraría | Diálogo Sí/No |
| Sustituye ficheros | `put`, `get`, copiar desde la ventana | Solo con `--force` | Solo con la casilla de reemplazar |
| Reversible o aislado | leer, extraer a una carpeta nueva, escribir con `--diff` | Sin pregunta | Sin pregunta |

`rm -r` no pregunta a propósito: una pregunta rompería los guiones que ya lo usan y no es lo que hace `rm` en otros sistemas.

Una opción que es un interruptor no admite valor (`--yes=false` es un error), y una opción con valor no se puede repetir.

## Paridad entre la línea de comandos y la ventana

| Función | CLI | Ventana | Decisión para v1.0 |
| --- | --- | --- | --- |
| Listar, ver, comprobar y reparar | Sí | Sí | Paridad |
| Copiar a y desde la unidad, carpetas, borrar, mover | Sí | Sí | Paridad |
| Recuperar borrados | Sí | Sí | Paridad |
| Formatear y restaurar | Sí | Sí | Paridad |
| Copia de seguridad desde un disco físico | Sí | Sí | Paridad |
| Copia de seguridad desde una imagen | Sí | No | Solo CLI |
| Montar | Sí | Sí | Paridad |
| Revisar, aplicar y descartar un `.fxdiff` | Sí | Sí | Paridad |
| Deshacer lo aplicado (`diff undo`) | Sí | No | Solo CLI |
| `rescue` | Sí | No | Solo CLI: proceso largo de experto |
| `new-image` | Sí | No | Solo CLI: sirve para pruebas |
| `--offset` y `--size` | Sí | No | Solo CLI: para discos raros, con riesgo si se usa mal |
| `rm --dry-run` | Sí | No | La ventana ya pregunta antes de borrar |

Esta tabla propone la decisión a partir del estado actual del código. Cambiarla es decisión del mantenedor.

## Qué se garantiza al escribir

- Cuando `flush` (o `fsync` en un montaje) termina sin error, lo hecho antes está en la unidad, en la medida en que el sistema y el hardware cumplan lo que se les pide.
- Un corte antes de eso puede dejar clústeres perdidos, una cadena más larga que su fichero o, al mover entre carpetas, la entrada en los dos sitios. `fsck` lo detecta. Un fichero que estaba creciendo puede quedar con su tamaño anterior.
- No hay transacciones: sustituir un fichero por otro moviéndolo encima puede, si se corta, dejar sin el antiguo antes de que esté el nuevo nombre.
- Cada confirmación pide a la unidad que vacíe su caché, así que copiar muchos ficheros pequeños es más lento que antes.
- Un `restore` de borrados interrumpido deja lo que iba a medias como «dudoso»: se termina repitiéndolo con `--uncertain` (en la ventana, marcando la casilla correspondiente).
- Si un montaje falla al guardar al desmontar, lo dice; hay que pasar `fsck`.

## Copiar al PC

- Cada fichero se escribe en uno temporal (`.freexplorer-….part`) y solo sustituye al destino cuando está completo.
- Los enlaces simbólicos del destino ni se siguen ni se reemplazan.
- Un nombre de la unidad que pudiera salirse de la carpeta (con `/`, `\`, `:` o que sea `..`) se guarda con esos caracteres cambiados por `_`.
