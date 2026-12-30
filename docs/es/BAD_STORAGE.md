# Bad Storage y discos que la consola no ha autenticado

Bad Storage es un programa casero que permite a una consola retail modificada (kernel 17559, con Bad Update y
XeUnshackle) usar discos que la consola no aprovecharía enteros, o no usaría en absoluto. Hay dos versiones:

- [EatonZ/BadStorage](https://github.com/EatonZ/BadStorage), la original, para discos preparados con FATXplorer.
- [Angelpro09xd/BadStorage](https://github.com/Angelpro09xd/BadStorage), un fork que además monta discos que nunca
  pasaron la comprobación del sector de seguridad, y puede formatearlos desde la consola.

Lo que se cuenta aquí sale de su código fuente y de pruebas con imágenes. **Nada se ha probado en una consola ni con un
disco real.**

## Los tipos de disco, y qué hace freeXplorer-rs con cada uno

| el disco | cómo se reconoce | qué pasa aquí |
|---|---|---|
| preparado con FATXplorer para Bad Storage | `BSTORAGE` en Content + `0x858`; la cabecera pone el directorio raíz en el clúster 0; el sector de seguridad declara menos que el disco | Content se lee con todo el disco (hasta 2 TiB), con la raíz en el clúster 1. **Solo lectura.** `format` rechaza Content |
| sin autenticar, para el fork | no tiene sector de seguridad | se usa el disco entero. Se lee y se escribe con normalidad |
| flasheado con SSD Maker o HDD Maker, formateado por la consola | el sector de seguridad declara menos que el disco | solo lo que declara, como la consola |
| el mismo, pero con Content formateado sobre todo el disco, sin la marca | sus archivos solo cuadran con el tamaño completo | **Solo lectura**, porque la consola los buscaría en otro sitio |

`info` dice si un disco está formateado para Bad Storage y por qué un volumen es de solo lectura. `info --json` trae
`bad_storage` para el disco y `read_only_reason` en cada partición. La ventana todavía no explica el motivo: la
escritura falla y lo dice entonces.

## Un volumen solo sirve con el tamaño con el que se formateó

FATX no guarda cuánto mide un volumen. El tamaño de su tabla de asignación, y con él dónde empiezan los archivos, se
calcula a partir de la longitud de la partición. Todo lo que cambie el tamaño con el que se ve el disco deja el volumen
antiguo ilegible hasta que se formatee de nuevo:

- quitar o cambiar el sector de seguridad;
- copiar o restaurar una copia en un disco de otro tamaño, cuando no hay sector de seguridad o el disco está formateado
  para Bad Storage. `restore` rechaza, antes de escribir nada, un destino en el que los archivos de un volumen
  empezarían en otro sitio.

Un volumen leído con el tamaño equivocado puede parecer vacío, con miles de clústeres sin dueño. Cuando su directorio
raíz no se lee como tal y la tabla tiene archivos en uso, se abre solo en lectura, para que ni las escrituras ni
`fsck --fix` lo empeoren. Es una heurística: puede escapársele un volumen cuya raíz por casualidad se lea como
directorio, y también bloquea uno con la raíz dañada de verdad y sin ninguna entrada legible. Copia lo que puedas con
`recover`.

## Formatear un disco sin autenticar

El fork monta la distribución habitual, así que un disco formateado aquí tiene las particiones donde el fork las espera:

```sh
freexplorer-rs format <disco> --partitions sysext,sysext2,compat,content
```

Las cachés de la consola no se formatean desde aquí.

### Después de formatear desde la consola (manteniendo LT)

El formateador del fork (`FatxFormat.cpp`) resta la cabecera y la tabla a la longitud antes de contar los clústeres, así
que su tabla sale más corta que la que calcula la consola, y el directorio raíz queda escrito antes del sitio donde la
consola lo lee. Sus dos tamaños para una partición de 244.943.675.392 bytes y para una de 128 MiB no coinciden con lo
medido en un disco real, que este programa sí cumple.

Reproducido con imágenes: en un disco que estaba vacío los volúmenes se leían vacíos; en uno que ya tenía datos, Content
aparecía dañado. **Vuelve a formatearlo con la orden de arriba antes de copiarle nada.**

LT borra además el sector de seguridad. Haz antes un `backup` del disco si puede que quieras dejarlo como estaba.
