# Política de seguridad

## Reportar una vulnerabilidad

**No abras un issue público.** Usa el aviso privado de GitHub:
<https://github.com/AngelsxRod/folio/security/advisories/new>

Incluye los pasos para reproducirla y la versión afectada. Responderé lo antes posible.

## Versiones con soporte

Solo la última versión publicada recibe correcciones.

## Alcance

Folio abre archivos Markdown locales, puede ejecutar `mmdc` (opcional, para Mermaid) y `wl-paste`/`xclip`
(para pegar imágenes). Los reportes más relevantes son: ejecución de comandos a partir del contenido de un
documento, escritura fuera de la carpeta del documento y pérdida de datos al guardar.
