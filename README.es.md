<p align="center">
  <a href="https://supporting.openstreetmap.org/"><img src="docs/images/donate-es.webp" alt="OSM mueve el mundo, sigamos moviendo OSM. Dona a OpenStreetMap" width="100%"></a>
  <br>
  <a href="https://supporting.openstreetmap.org/"><b>Dona a OpenStreetMap →</b></a>
</p>

---

<p align="center">
  <img src="logo/mapache_logo_round.png" alt="Logo de Mapache: un mapache con gafas" width="140">
</p>

<h1 align="center">Mapache</h1>

<p align="center"><a href="README.md">English</a> · Español</p>

Un editor de OpenStreetMap para escritorio que facilita la edición de OSM,
con especial cuidado en la calidad de los datos y en la experiencia de uso.

**[Descarga Mapache para macOS, Windows y Linux](https://oxcar.github.io/mapache/?lang=es)** · [Guía de usuario](https://oxcar.github.io/mapache/guide/es/) · [Sitio web](https://oxcar.github.io/mapache/?lang=es)

> [!WARNING]
> **Mapache está en beta.** Ya funciona, pero todavía tiene
> detalles por pulir. Si algo falla o se te ocurre una mejora, cuéntamelo en un
> [issue](https://github.com/oxcar/mapache/issues).

![Madrid](docs/images/madrid.webp)

![Mapache: un cruce dibujado carril a carril, con las aceras y los carriles de la calle seleccionada](docs/images/mapache.webp)

## Por qué Mapache

Hice Mapache para mapear yo mismo, y lo comparto por si a alguien más le
sirve. Mientras mapeas, te da avisos útiles y herramientas que te
ayudan a crear datos de calidad siguiendo las buenas prácticas de la
comunidad.

- **Un editor moderno y rápido.** Nativo (se ejecuta directamente en tu
  equipo, no en el navegador) y acelerado por GPU, así que el mapa se
  mueve con fluidez al desplazarte y hacer zoom.
- **Tema oscuro o claro, en tu idioma.** Elige el tema que prefieras,
  o deja que siga el de tu equipo, y usa la interfaz en español, inglés
  o portugués de Brasil (alemán en camino).

  ![El tema claro](docs/images/light.webp)

- **Todos los preajustes de iD.** Incluye sus 1700 preajustes con sus
  campos, para que etiquetes una cafetería o una parada de autobús sin
  recordar sus claves. También puedes añadir archivos de preajustes de
  JOSM.
- **Un buscador para todo.** Ctrl+K / ⌘K encuentra
  cualquier comando, preajuste, etiqueta, lugar o coordenada, sin tener
  que recorrer los menús.
- **Deshaz cualquier paso.** Avanza y retrocede por todas las ediciones de
  la sesión, de una en una o saltando directamente a cualquier punto del
  historial.
- **Abre archivos grandes.** Archivos `.osm`, `.osm.bz2` y `.osm.pbf`,
  incluso extractos de países pequeños, y sigue fluido mientras editas.
- **Detecta los errores antes de que lleguen a OSM.** Las comprobaciones
  se hacen mientras editas, y muchas se corrigen con un clic. Antes de
  subir ves cada cambio en el mapa, y los conflictos los resuelves tú.
  Puedes añadir las reglas de JOSM o crear las tuyas sin escribir MapCSS.
- **Funciones modulares.** Calles carril a carril, aceras y pasos
  peatonales, restricciones de giro, edificios en 3D, horarios de apertura
  como un calendario semanal y rutas de transporte público. Cada módulo está
  desactivado hasta que lo activas.
- **Tu ciudad en 3D (módulo opcional).** Recorre los datos de OSM sobre el terreno real para
  ver dónde falta información, como edificios sin altura o sin forma de
  tejado, y previsualizar cómo quedarán tus ediciones. También puedes
  exportarlo.

  ![La vista 3D: la Basílica del Pilar en Zaragoza, a partir de datos de OpenStreetMap](docs/images/pilar-3d.webp)

  ![La vista 3D: Akihabara, Tokio, a partir de datos de OpenStreetMap](docs/images/tokyo-3d.webp)

- **Puedes probarlo sin miedo.** Empieza en el servidor de desarrollo de
  OSM, y nada llega a openstreetmap.org hasta que cambias.
- **Compatible con el control remoto de JOSM.** Los botones «Editar en
  JOSM» de openstreetmap.org, Osmose, MapRoulette, el Tasking Manager y
  otras herramientas se abren en Mapache. [Cómo
  funciona](https://oxcar.github.io/mapache/guide/es/remote-control).
- **Automatiza lo aburrido.** Cada operación es una acción que puedes
  lanzar desde la línea de comandos (mapache-cli) o desde tus propias macros.
- **Mapea codo con codo con un agente de IA.** Mapache tiene un servidor MCP.
  En cuanto conectes tu propio agente de IA, ve lo mismo que tú: el mapa,
  tu selección y sus problemas. Pregúntale por qué la ruta de autobús
  seleccionada tiene huecos, qué falla en este cruce o qué tiendas de la
  pantalla no tienen horario, para revisarlas en tu próximo paseo. Si
  edita algo, nunca lo sube. Tú lo revisas todo y decides. [Cómo
  conectar uno](https://oxcar.github.io/mapache/guide/es/ai-agents).

> [!IMPORTANT]
> **Con la automatización es fácil hacer cambios grandes, y OpenStreetMap
> tiene reglas para ellos.** Cambiar muchos objetos a la vez (con una
> macro, un programa o un agente de IA) es una edición automatizada, y la
> comunidad espera que se acuerde antes. Las ediciones automatizadas
> hechas sin cuidado son difíciles de deshacer y se tratan como
> vandalismo. Antes de subir cambios así, ten en cuenta lo siguiente.
>
> - Sigue el [código de conducta de ediciones
>   automatizadas](https://wiki.openstreetmap.org/wiki/ES:Automated_Edits_code_of_conduct).
>   Documenta en la wiki lo que piensas hacer, coméntalo con la comunidad
>   a la que afecta (el [foro de OSM](https://community.openstreetmap.org)
>   y los canales de tu país o tu ciudad) y espera a que haya acuerdo.
> - Si los datos vienen de otra fuente, también se aplican las [guías de
>   importación](https://wiki.openstreetmap.org/wiki/ES:Import/Guidelines),
>   y su licencia tiene que ser compatible con la de OpenStreetMap.
> - Revisa cada cambio antes de subirlo. Eres responsable de lo que
>   subes, sin importar quién hizo la edición, aunque haya sido un agente
>   de IA.
>
> Las correcciones que revisas una a una son mapeo normal. Si tienes
> dudas, pregunta antes. Consulta también las [buenas
> prácticas](https://wiki.openstreetmap.org/wiki/ES:Good_practice).

## Descarga

Descarga Mapache para macOS, Windows o Linux desde su
[sitio web](https://oxcar.github.io/mapache/?lang=es); todas las versiones, con sus novedades,
están en la página de [versiones (Releases)](https://github.com/oxcar/mapache/releases).
En [Cómo empezar](https://oxcar.github.io/mapache/guide/es/getting-started)
encontrarás los primeros pasos.

## Documentación

- La [guía de usuario](https://oxcar.github.io/mapache/guide/es/) explica cómo empezar,
  editar, los preajustes, el mapa, cómo revisar y subir cambios, los módulos
  y la automatización, e incluye una referencia de todas las acciones y
  herramientas MCP.

## Issues y pull requests

Los issues son bienvenidos, tanto para avisar de errores (con los pasos para
reproducirlos y, si puedes, los datos) como para proponer ideas. No puedo
garantizar que revise los pull requests, así que, antes de ponerte a
trabajar en un cambio, abre un issue y cuenta qué te gustaría hacer, para ver
si encaja con el proyecto ([CONTRIBUTING.md](CONTRIBUTING.md)).

## Colaboradores

Gracias a quienes ayudan a Mapache con fallos 🪲, ideas 💡, traducciones 🌐
y documentación 📖.

<!-- ALL-CONTRIBUTORS-LIST:START - Do not remove or modify this section -->
<!-- prettier-ignore-start -->
<!-- markdownlint-disable -->
<table>
  <tbody>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/MoiraPrime"><img src="https://avatars.githubusercontent.com/u/11623577?v=4?s=80" width="80px;" alt="MoiraPrime"/><br /><sub><b>MoiraPrime</b></sub></a><br /><a href="#ideas-MoiraPrime" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AMoiraPrime" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/maxwellward"><img src="https://avatars.githubusercontent.com/u/13861522?v=4?s=80" width="80px;" alt="Max Ward"/><br /><sub><b>Max Ward</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Amaxwellward" title="Bug reports">🪲</a> <a href="#ideas-maxwellward" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/matkoniecz"><img src="https://avatars.githubusercontent.com/u/899988?v=4?s=80" width="80px;" alt="Mateusz Konieczny"/><br /><sub><b>Mateusz Konieczny</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Amatkoniecz" title="Bug reports">🪲</a> <a href="#ideas-matkoniecz" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/commits?author=matkoniecz" title="Documentation">📖</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/claudiush"><img src="https://avatars.githubusercontent.com/u/428616?v=4?s=80" width="80px;" alt="Claudius"/><br /><sub><b>Claudius</b></sub></a><br /><a href="#translation-claudiush" title="Translation">🌐</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Aclaudiush" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Justin7654"><img src="https://avatars.githubusercontent.com/u/95324492?v=4?s=80" width="80px;" alt="Justin Olsen"/><br /><sub><b>Justin Olsen</b></sub></a><br /><a href="#ideas-Justin7654" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AJustin7654" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/nicolasmaia"><img src="https://avatars.githubusercontent.com/u/23157217?v=4?s=80" width="80px;" alt="nicolasmaia"/><br /><sub><b>nicolasmaia</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Anicolasmaia" title="Bug reports">🪲</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/wangi"><img src="https://avatars.githubusercontent.com/u/1731109?v=4?s=80" width="80px;" alt="Lee Kindness"/><br /><sub><b>Lee Kindness</b></sub></a><br /><a href="#ideas-wangi" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Horizon206"><img src="https://avatars.githubusercontent.com/u/34448964?v=4?s=80" width="80px;" alt="Horizon"/><br /><sub><b>Horizon</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3AHorizon206" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/SlavenDj"><img src="https://avatars.githubusercontent.com/u/53652906?v=4?s=80" width="80px;" alt="SlavenDj"/><br /><sub><b>SlavenDj</b></sub></a><br /><a href="#ideas-SlavenDj" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Zkir"><img src="https://avatars.githubusercontent.com/u/874906?v=4?s=80" width="80px;" alt="Kirill B. aka Zkir"/><br /><sub><b>Kirill B. aka Zkir</b></sub></a><br /><a href="#ideas-Zkir" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AZkir" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/arpadgabor"><img src="https://avatars.githubusercontent.com/u/9270494?v=4?s=80" width="80px;" alt="Arpad Gabor"/><br /><sub><b>Arpad Gabor</b></sub></a><br /><a href="#ideas-arpadgabor" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/pyrog"><img src="https://avatars.githubusercontent.com/u/2158081?v=4?s=80" width="80px;" alt="Yves Pratter"/><br /><sub><b>Yves Pratter</b></sub></a><br /><a href="#ideas-pyrog" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Apyrog" title="Bug reports">🪲</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/mistenman"><img src="https://avatars.githubusercontent.com/u/22960424?v=4?s=80" width="80px;" alt="Mikael S."/><br /><sub><b>Mikael S.</b></sub></a><br /><a href="#ideas-mistenman" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Amistenman" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/mellangr"><img src="https://avatars.githubusercontent.com/u/20912330?v=4?s=80" width="80px;" alt="mellangr"/><br /><sub><b>mellangr</b></sub></a><br /><a href="#ideas-mellangr" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/patricks"><img src="https://avatars.githubusercontent.com/u/132167?v=4?s=80" width="80px;" alt="Patrick"/><br /><sub><b>Patrick</b></sub></a><br /><a href="#ideas-patricks" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/StC-OSM"><img src="https://avatars.githubusercontent.com/u/100076956?v=4?s=80" width="80px;" alt="StC-OSM"/><br /><sub><b>StC-OSM</b></sub></a><br /><a href="#ideas-StC-OSM" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/rodrigoes"><img src="https://avatars.githubusercontent.com/u/36699060?v=4?s=80" width="80px;" alt="Rodrigo"/><br /><sub><b>Rodrigo</b></sub></a><br /><a href="#translation-rodrigoes" title="Translation">🌐</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Robot8A"><img src="https://avatars.githubusercontent.com/u/19521377?v=4?s=80" width="80px;" alt="Héctor Ochoa Ortiz"/><br /><sub><b>Héctor Ochoa Ortiz</b></sub></a><br /><a href="#ideas-Robot8A" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/commits?author=Robot8A" title="Code">💻</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/ShiauPa46"><img src="https://avatars.githubusercontent.com/u/175497877?v=4?s=80" width="80px;" alt="晓怕ShiauPa"/><br /><sub><b>晓怕ShiauPa</b></sub></a><br /><a href="#ideas-ShiauPa46" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/LaoshuBaby"><img src="https://avatars.githubusercontent.com/u/42690037?v=4?s=80" width="80px;" alt="快乐的老鼠宝宝"/><br /><sub><b>快乐的老鼠宝宝</b></sub></a><br /><a href="#ideas-LaoshuBaby" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/hanming5"><img src="https://avatars.githubusercontent.com/u/249250047?v=4?s=80" width="80px;" alt="Han Ming"/><br /><sub><b>Han Ming</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Ahanming5" title="Bug reports">🪲</a> <a href="https://github.com/oxcar/mapache/commits?author=hanming5" title="Code">💻</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Hungtof"><img src="https://avatars.githubusercontent.com/u/370360852?v=4?s=80" width="80px;" alt="Hungtof"/><br /><sub><b>Hungtof</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3AHungtof" title="Bug reports">🪲</a> <a href="#translation-Hungtof" title="Translation">🌐</a></td>
    </tr>
  </tbody>
</table>

<!-- markdownlint-restore -->
<!-- prettier-ignore-end -->

<!-- ALL-CONTRIBUTORS-LIST:END -->

## Licencia

Mapache es software libre. Puedes redistribuirlo y/o modificarlo bajo los
términos de la [Licencia Pública General de GNU](LICENSE), versión 3 o (a tu
elección) cualquier versión posterior. Las tipografías, los iconos, los
preajustes y lo que se descarga de otros servicios tienen sus propias
licencias, que encontrarás en [THIRD_PARTY.md](THIRD_PARTY.md). Datos del mapa ©
colaboradores de OpenStreetMap (ODbL).
