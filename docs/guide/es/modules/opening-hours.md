# Horario de apertura (módulo)

[English](../../modules/opening-hours.md) · Español

Edita `opening_hours` de forma visual como un calendario semanal en
lugar de escribir la sintaxis a mano. Activa el módulo en **Ajustes →
Módulos** y selecciona una tienda, oficina, restaurante, museo o
cualquier lugar con horario (también puedes editar varios objetos
seleccionados a la vez). Cada día de lunes a domingo y los festivos
(`PH`) aparecen como una barra de 24 horas, y las claves adicionales
`opening_hours:*` (`kitchen`, `drive_through`, etc.) tienen su propia
pestaña.

El botón del reloj junto al campo **Horario** (o a otro campo de
horario) en **Campos** despliega el editor y te lleva hasta él.

El módulo también revisa el horario: un valor que la sintaxis de la wiki
de OSM no puede leer (`asdad`, `Mo-Fr 9-17`) aparece como aviso
**Horario de apertura no válido** en la pestaña **Problemas**, y su campo
se resalta con el aviso debajo. El detalle indica dónde deja de poder
leerse. `collection_times` y `service_times`, que usan la misma
sintaxis, se revisan igual (ahí son válidas las horas sueltas, como en
`Mo-Fr 09:00,17:00`); el editor es solo para el horario de apertura.

Con los horarios que pasan de medianoche hay que tener cuidado: después
de un `;`, la regla del día siguiente sustituye ese día entero, incluidas
las horas que quedaban de la noche anterior. `Fr 18:00-02:00; Sa
10:00-14:00` cierra el viernes a medianoche; con una coma, `Fr
18:00-02:00, Sa 10:00-14:00`, cierra a las 2. El editor pone la coma
donde hace falta y escribe primero los días cerrados (`Su off; Fr,Sa
22:00-02:00`). Los valores que pierden así una noche reciben el aviso
**Horario cortado a medianoche**, que dice qué noches son y tiene un
botón para escribir el horario que se quería indicar. La noche anterior a
un festivo, o a un día de una temporada con reglas propias, sigue
terminando a medianoche: la sintaxis no tiene una forma breve de
evitarlo.

Los valores que dicen más que una semana (el primer domingo del mes,
años, reglas alternativas) son válidos: el editor los muestra como texto
y la comprobación los acepta.

## Editar una semana

- **Seleccionar días**: haz clic en un día (`Mayús` para un rango,
  `Ctrl` / `⌘` para añadir o quitar días, o usa los botones **Lun–vie**,
  **Fin de semana** y **Todos los días**).
- **Escribir o elegir estado**: introduce el horario debajo (`9`,
  `9:30` y `0930` son válidos; se admiten tramos nocturnos como
  `22:00-02:00` y horarios sin hora de cierre como `17:00+`), o elige
  **Cerrado**, **Todo el día** (si todos los días están todo el día,
  escribe `24/7`) o **Sin indicar**. Usa **Nota** para añadir un
  comentario a los días seleccionados.
- **Arrastrar sobre las barras**: arrastra sobre una barra para añadir
  un tramo nuevo, arrastra cualquiera de los extremos de un tramo para
  ajustar su hora de inicio o de cierre (con ajuste cada 15 minutos) o
  usa el botón de quitar del tramo para eliminarlo.

Cada cambio escribe un valor normalizado y limpio en OSM, por ejemplo
`Mo-Fr 09:00-14:00,17:00-20:00; Sa 10:00-14:00; Su,PH off`.

## Temporadas y horarios especiales

- **Pestañas de temporada**: los horarios que cambian según el mes
  (`Jun-Sep`), fechas concretas (`Dec 24`), semanas del año
  (`week 01-10`) o vacaciones escolares (`SH`) aparecen como pestañas
  sobre la semana —*Resto del año* más una pestaña por temporada (**+
  Temporada** añade otra)—. En *Resto del año*, **Sin indicar** omite
  ese día en la etiqueta; dentro de una temporada, **Sin indicar** hace
  que ese día herede el horario de *Resto del año*. La pestaña de
  vacaciones escolares no tiene fila de festivos: la sintaxis no permite
  darles un horario propio durante las vacaciones escolares.
- **Horas solares**: las horas de salida y puesta de sol se muestran con
  `☀` y se pueden escribir como `sunrise`, `sunset+0:30`, `dawn` o
  `dusk`.

![Una tienda seleccionada: su horario de apertura en forma de semana](../images/opening-hours.jpg)

> [!TIP]
> Los valores complejos de `opening_hours` que no pueden representarse
> en la cuadrícula semanal se conservan intactos para que los edites
> como texto. Pulsar **Empezar una semana nueva** solo reemplaza el
> valor anterior cuando realmente defines un horario.
