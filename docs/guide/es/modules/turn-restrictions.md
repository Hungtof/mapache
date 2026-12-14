# Restricciones de giro (módulo)

[English](../../modules/turn-restrictions.md) · Español

Consulta y edita los giros permitidos, prohibidos y obligatorios en una
intersección. Activa el módulo en **Ajustes → Módulos** y selecciona un
nodo de cruce (donde se unen tres o más calles, o cualquier nodo que ya
tenga restricciones); seleccionar una relación de restricción también
abre su intersección.

## Editar giros

El panel **Giros** dibuja un esquema de las calles que confluyen en el
cruce:

1. **Elige la calle de entrada**: haz clic en el tirador redondo del
   extremo de la calle desde la que llega el tráfico.
2. **Cambia cada giro de salida** (incluidos los cambios de sentido
   hacia la misma calle): haz clic en cualquier ramal de salida para
   alternar entre **permitido** (verde) → **prohibido** (rojo, `no_*`) →
   **único permitido** (azul, `only_*`) → **permitido**.

Un giro que una restricción limita solo para algunos vehículos u
horarios (`except=psv`, `restriction:hgv`, `restriction:conditional`)
aparece en amarillo, **permitido con límites**; al pasar el puntero se
ve qué restricción es. Los giros ya impedidos por sentidos únicos
aparecen en gris. Cada cambio
crea, actualiza o elimina la relación `type=restriction` correspondiente y
divide la calle que atraviesa el cruce si hace falta. Si una entrada
tiene una restricción `only_*` y vuelves a permitir otro giro desde esa
misma calle, Mapache convierte automáticamente los giros restantes no
permitidos en restricciones `no_*` individuales.

> [!NOTE]
> El diagrama edita intersecciones de un solo nodo (`via` = nodo). Las
> restricciones que usan una vía como `via` (habituales en avenidas de
> doble calzada) aparecen listadas como relaciones existentes, pero
> deben editarse desde sus miembros de relación.

![Un cruce seleccionado: el panel Giros con la vía desde la que llega el tráfico, sus giros y una restricción en la lista](../images/turn-restrictions.jpg)

## En el mapa y en el validador

- **Restricciones condicionales o por vehículo** (`restriction:hgv`,
  `restriction:conditional`, `except`): se muestran en el panel y se
  conservan sin modificar.
- **Señales en el mapa**: las restricciones aparecen como pequeñas
  señales en el cruce —anillo rojo para prohibido (`no_*`), azul para
  único permitido (`only_*`) y naranja para restricciones según vehículo
  u horario.
- **Comprobaciones del validador**: detecta valores de restricción
  desconocidos, restricciones contradictorias y restricciones redundantes
  (que prohíben un giro ya impedido por el sentido único). Las
  restricciones rotas (miembros `from`, `via` o `to` ausentes o
  desconectados) se detectan con o sin este módulo.
