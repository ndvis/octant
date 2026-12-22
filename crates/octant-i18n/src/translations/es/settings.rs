use crate::keys::SettingsKey;

pub fn text(key: SettingsKey) -> Option<&'static str> {
    Some(match key {
        SettingsKey::ReasonComposite => "Los colores provienen de los canales de la composición.",
        SettingsKey::ReasonCustomColor => {
            "Color personalizado dibuja todos los puntos de un solo color."
        }
        SettingsKey::ReasonAllSeries => "Todas las series colorea cada línea según su índice.",
        SettingsKey::ReasonIndexed => {
            "RGBA indexado colorea los vóxeles según su índice de etiqueta."
        }
        SettingsKey::ReasonIndexedMissing => "RGBA indexado omite los vóxeles faltantes.",
        SettingsKey::ReasonClassicOpaque => {
            "Solo Raymarching volumétrico (DVR) dibuja colores translúcidos."
        }
        SettingsKey::ReasonNotTranslucent => {
            "Surte efecto con una Opacidad menor que 1 o una Curva alfa."
        }
        SettingsKey::ReasonCompositeOpaque => "Las composiciones se dibujan opacas.",
        SettingsKey::ReasonAlwaysBlends => "Este algoritmo siempre mezcla a lo largo del rayo.",
        SettingsKey::CloseSettingsHover => "Cerrar configuración",
        SettingsKey::CloseColorHover => "Cerrar configuración de color",
        SettingsKey::SectionProjection => "Proyección",
        SettingsKey::SectionOverlays => "Superposiciones",
        SettingsKey::SectionResolution => "Resolución",
        SettingsKey::SectionView => "Vista",
        SettingsKey::ViewCamera => "Cámara",
        SettingsKey::ViewGuides => "Guías",
        SettingsKey::Layers => "Capas",
        SettingsKey::BaseLayerHover => "Capa base: determina el lienzo, los ejes y la vista",
        SettingsKey::BaseTag => "base",
        SettingsKey::Color => "Color",
        SettingsKey::HideLayerHover => "Ocultar capa",
        SettingsKey::ShowLayerHover => "Mostrar capa",
        SettingsKey::RemoveLayerHover => "Quitar capa",
        SettingsKey::MoveDownHover => "Bajar",
        SettingsKey::MoveUpHover => "Subir",
        SettingsKey::NoVariable => "(sin variable)",
        SettingsKey::ResetLabelHover => {
            "Restablecer la etiqueta de la barra de color a su valor predeterminado"
        }
        SettingsKey::ColorRange => "Rango de color",
        SettingsKey::Categorical => "Categórico",
        SettingsKey::CategoricalHover => {
            "Barra de color discreta (detecta valores únicos o usa 10 intervalos iguales)."
        }
        SettingsKey::LockBoundsHover => {
            "Fijar mín./máx. para que la asignación de colores no cambie entre pasos de tiempo."
        }
        SettingsKey::ResetBoundsHover => {
            "Restablecer los límites al mínimo y máximo del corte o conjunto de datos actual"
        }
        SettingsKey::ResetAllColorbar => "Restablecer la barra de color",
        SettingsKey::ResetAllColorbarHover => {
            "Restablecer la etiqueta y el rango de la barra de color a sus valores predeterminados"
        }
        SettingsKey::RangeMin => "Mín.:",
        SettingsKey::RangeMax => "Máx.:",
        SettingsKey::NanColor => "Color NaN",
        SettingsKey::NanColorHover => {
            "Si no está marcado, los valores NaN/Inf se muestran transparentes."
        }
        SettingsKey::NanColorPickerHover => "Color NaN. Haga clic para seleccionar el color.",
        SettingsKey::LowClip => "Bajo el rango",
        SettingsKey::LowClipHover => "Los valores < cmin toman este color.",
        SettingsKey::LowClipPickerHover => {
            "Color bajo el rango (< Mín.). Haga clic para seleccionar el color."
        }
        SettingsKey::HighClip => "Sobre el rango",
        SettingsKey::HighClipHover => "Los valores > cmax toman este color.",
        SettingsKey::HighClipPickerHover => {
            "Color sobre el rango (> Máx.). Haga clic para seleccionar el color."
        }
        SettingsKey::Scale => "Escala",
        SettingsKey::ScaleLinear => "Lineal",
        SettingsKey::ScaleLog => "Logarítmica",
        SettingsKey::ScaleSymlog => "Symlog",
        SettingsKey::ScaleSqrt => "Raíz cuadrada",
        SettingsKey::ScaleExponential => "Exponencial",
        SettingsKey::ScaleLogHover => "Escala logarítmica (datos no negativos)",
        SettingsKey::ScaleLogDisabledHover => {
            "Desactivado: requiere mín. >= 0. Use Symlog para datos negativos."
        }
        SettingsKey::ScaleParam => "Parám.:",
        SettingsKey::Opacity => "Opacidad",
        SettingsKey::OpacityHover => {
            "Opacidad de los valores con mapa de color. Los colores NaN y fuera del rango conservan su propio alfa. \
             Doble clic para restablecer."
        }
        SettingsKey::AlphaCurve => "Curva alfa",
        SettingsKey::AlphaCurveHint => "0.1, 0.4, 0.3  o  0:0, 0.5:1, 1:0",
        SettingsKey::AlphaCurveHover => {
            "Alfa a lo largo de la barra de color, de su inicio a su fin. Los valores se \
             reparten uniformemente (Escalón: un intervalo igual cada uno); las paradas \
             posición:alfa se colocan a lo largo de la barra. Vacío para ninguna."
        }
        SettingsKey::ClearCurveHover => "Borrar curva",
        SettingsKey::Presets => "Predefinidas",
        SettingsKey::InterpStep => "Escalón",
        SettingsKey::InterpLinear => "Lineal",
        SettingsKey::PresetRampUp => "Rampa ascendente",
        SettingsKey::PresetRampDown => "Rampa descendente",
        SettingsKey::PresetPeak => "Pico",
        SettingsKey::PresetSink => "Valle",
        SettingsKey::PresetHideLow => "Ocultar bajos",
        SettingsKey::PresetHideCenter => "Ocultar centro",
        SettingsKey::Transparency => "Transparencia",
        SettingsKey::TransparencyHover => {
            "Con colores translúcidos (Opacidad o Curva alfa), dibujar todas las capas \
             en lugar de dejar que la más cercana oculte las que están detrás."
        }
        SettingsKey::Lighting => "Iluminación",
        SettingsKey::LightingHover => {
            "Sombrear las muestras según su gradiente para que frentes y bordes ganen forma"
        }
        SettingsKey::ProjectionNative => "Nativa (SRC de los datos)",
        SettingsKey::ProjectionLonLat => "Longitud / latitud",
        SettingsKey::ProjectionHover => "En qué se dibujan los mapas de calor de datos geográficos: el SRC propio de los datos, longitud / latitud o una proyección mundial. Las líneas de costa siguen la elección; la esfera usa siempre el SRC de los datos.",
        SettingsKey::ProjectionEqualEarth => "Equal Earth",
        SettingsKey::ProjectionRobinson => "Robinson",
        SettingsKey::ProjectionMollweide => "Mollweide",
        SettingsKey::ProjectionFailed => "Los datos no se pudieron colocar en esta proyección: se dibujan como antes.",
        SettingsKey::ProjectionOrthographic => "Ortográfica (arrastrar para girar)",
        SettingsKey::ProjectionCustom => "Personalizada...",
        SettingsKey::ProjectionCustomHint => "EPSG:8857, +proj=robin +lon_0=150 o WKT, luego Intro",
        SettingsKey::ProjectionCustomUnknown => "No es un código EPSG, una cadena proj ni WKT",
        SettingsKey::ProjectionCustomPending => "Buscando el código EPSG...",
        SettingsKey::ProjectionCustomFailed => "No se pueden dibujar los datos en esta proyección",
        SettingsKey::Coastlines => "Costas",
        SettingsKey::CoastlinesHover => {
            "Superponer las líneas de costa de Natural Earth en gráficos geográficos."
        }
        SettingsKey::ResetCoastlineColor => "restablecer",
        SettingsKey::ResetCoastlineColorHover => {
            "Restablecer el color de la costa al predeterminado del tema"
        }
        SettingsKey::CoastlineColorHover => {
            "Color de la línea de costa. Haga clic para seleccionarlo."
        }
        SettingsKey::CoastlineResolution => "Resolución:",
        SettingsKey::Lod110mHover => "110 m: rápida, siempre disponible (integrada)",
        SettingsKey::Lod50mHover => "50 m: detalle medio (se carga en segundo plano)",
        SettingsKey::Lod10mHover => "10 m: alto detalle (se carga en segundo plano)",
        SettingsKey::LineWidth => "Grosor de línea",
        SettingsKey::CropToDomain => "Recortar al dominio de datos",
        SettingsKey::CropToDomainHover => {
            "Recortar las costas estrictamente al límite espacial del conjunto de datos activo."
        }
        SettingsKey::AutoRotate => "Rotación automática",
        SettingsKey::ResetView => "Restablecer vista",
        SettingsKey::ResetViewHover => "Restablecer la orientación de la cámara 3D",
        SettingsKey::HoverCard => "Tarjeta flotante",
        SettingsKey::HideHoverCardHover => "Ocultar la tarjeta flotante",
        SettingsKey::ShowHoverCardHover => "Mostrar la tarjeta flotante",
        SettingsKey::Export => "Exportar",
        SettingsKey::ExportFormat => "Formato:",
        SettingsKey::ExportFolder => "Carpeta:",
        SettingsKey::OpenSaveDialog => "Abrir diálogo de guardado",
        SettingsKey::CropTool => "Herramienta de recorte",
        SettingsKey::Share => "Compartir",
        SettingsKey::ShareLinkHover => "Compartir enlace",
        SettingsKey::ShareLinkCopied => "Enlace copiado",
        SettingsKey::Aggregation => "Agregación 2D",
        SettingsKey::AggregationMandatoryHover => {
            "Obligatoria: el arreglo supera el límite de un búfer de GPU ({} MB). \
             La agregación no se puede desactivar."
        }
        SettingsKey::AggregationHover => {
            "Submuestreo en pirámide multirresolución y remuestreo de la vista."
        }
        SettingsKey::AggregationMode => "Modo:",
        SettingsKey::AggMean => "Media (filtro de caja)",
        SettingsKey::AggMax => "Máx. (conserva picos)",
        SettingsKey::AggMin => "Mín. (conserva valles)",
        SettingsKey::AggNearest => "Vecino más cercano",
        SettingsKey::AggMeanHover => "Promedia subpíxeles en celdas de 2x2, ignorando los NaN.",
        SettingsKey::AggMaxHover => "Conserva los valores extremos altos.",
        SettingsKey::AggMinHover => "Conserva los valores extremos bajos.",
        SettingsKey::AggNearestHover => {
            "Selección rápida del punto más cercano, sin interpolación."
        }
        SettingsKey::ResolutionLevel => "Nivel de resolución",
        SettingsKey::ResolutionLevelHover => {
            "El nivel de los datos multiescala que lee el gráfico. Auto lee el nivel más fino que cabe en el lienzo."
        }
        SettingsKey::CmykAutoMapped => {
            "Canales asignados automáticamente: C (1), M (2), Y (3), K (4)"
        }
        SettingsKey::MultiChannelOverlay => "Superposición multicanal",
        SettingsKey::MultiChannelOverlayHover => {
            "Superpone varios canales de forma aditiva, cada uno con su propio tinte de color."
        }
        SettingsKey::CmykComposite => "Composición CMYK",
        SettingsKey::CmykCompositeHover => {
            "Combina los 4 canales cian, magenta, amarillo y negro (CMYK) en RGB de color verdadero."
        }
        SettingsKey::RgbComposite => "Composición RGB",
        SettingsKey::RgbCompositeHover => {
            "Combina los 3 canales seleccionados en RGB de color verdadero."
        }
        SettingsKey::Channels => "Canales:",
        SettingsKey::ChannelsAll => "Todos",
        SettingsKey::ChannelsNone => "Ninguno",
        SettingsKey::ChannelTintHover => "Haga clic para personalizar el tinte del canal",
        SettingsKey::BandNumber => "Banda {}",
        SettingsKey::ScaleBar => "Barra de escala",
        SettingsKey::ShowScaleBarHover => "Mostrar la barra de escala",
        SettingsKey::HideScaleBarHover => "Ocultar la barra de escala",
        SettingsKey::Compass => "Brújula",
        SettingsKey::ShowCompassHover => "Mostrar la brújula",
        SettingsKey::HideCompassHover => "Ocultar la brújula",
        SettingsKey::Slicer => "Corte",
        SettingsKey::SlicerOff => "Desactivado",
        SettingsKey::SlicerOffHover => "Sin corte",
        SettingsKey::SlicerBox => "Caja",
        SettingsKey::SlicerBoxHover => {
            "Conservar la parte dentro de una caja: arrastra sus aristas y esquinas"
        }
        SettingsKey::SlicerPlanes => "Planos",
        SettingsKey::SlicerPlanesHover => {
            "Mostrar los datos sobre planos: arrastra cada uno por su eje"
        }
        SettingsKey::SlicerPlaneV => "V",
        SettingsKey::SlicerPlaneH => "H",
        SettingsKey::SlicerPlaneD => "P",
        SettingsKey::SlicerPlaneVHover => "Mostrar u ocultar el plano vertical a través de {}",
        SettingsKey::SlicerPlaneHHover => "Mostrar u ocultar el plano horizontal a través de {}",
        SettingsKey::SlicerPlaneDHover => {
            "Mostrar u ocultar el plano de profundidad a través de {}"
        }
        SettingsKey::SlicerHideGuidesHover => "Ocultar las guías del corte (el corte se mantiene)",
        SettingsKey::SlicerShowGuidesHover => "Mostrar las guías del corte",
        SettingsKey::SlicerCutCoastlines => "Cortar costas",
        SettingsKey::SlicerCutCoastlinesHover => "Cortar las líneas de costa con el gráfico",
        SettingsKey::SlicerBounds => "Marco",
        SettingsKey::SlicerBoundsHover => "Mostrar u ocultar el marco de referencia del dominio completo",
        SettingsKey::AxisMajor => "Principales",
        SettingsKey::AxisMinor => "Secundarias",
        SettingsKey::AxisTicks => "Marcas",
        SettingsKey::AxisTicksHover => "Marcas de graduación en los ejes",
        SettingsKey::AxisGrid => "Cuadrícula",
        SettingsKey::AxisGridHover => "Líneas de cuadrícula sobre el gráfico",
        SettingsKey::AxisGraticule => "Retícula",
        SettingsKey::AxisBackdrop => "Fondo",
        SettingsKey::AxisBackdropHover => "Un fondo detrás de las etiquetas dibujadas sobre el gráfico",
        SettingsKey::MinorRound => "Valores redondos",
        SettingsKey::MinorRoundHover => "En valores redondos entre las marcas etiquetadas",
        SettingsKey::MinorCells => "Celdas",
        SettingsKey::MinorCellsHover => {
            "En el centro de cada celda de datos, donde se ajusta el puntero; en valores redondos donde las celdas son demasiado estrechas"
        }
        SettingsKey::ChannelsAuto => "Auto",
        SettingsKey::ChannelsAutoHover => {
            "Ajustar el rango de visualización de cada canal a los datos mostrados (del 0,1 al 99,9 por ciento de sus valores)"
        }
        SettingsKey::ChannelsAutoUnavailable => {
            "El contraste automático funciona sobre un corte 2D"
        }
        SettingsKey::ChannelSettingsHover => "Rango de visualización, curva e inversión",
        SettingsKey::ChannelWindow => "Rango de visualización",
        SettingsKey::ChannelWindowHover => {
            "Los valores de inicio a fin recorren el canal del negro a su color pleno"
        }
        SettingsKey::ChannelInvert => "Invertir",
        SettingsKey::ChannelCurve => "Curva",
        SettingsKey::CurveLinear => "Lineal",
        SettingsKey::CurveLogarithmic => "Logarítmica",
        SettingsKey::CurveExponential => "Exponencial",
        SettingsKey::CurvePolynomial => "Polinómica",
        SettingsKey::ChannelCoefficientHover => "Coeficiente de la curva",
        SettingsKey::LabelsFill => "Relleno",
        SettingsKey::LabelsFillHover => "Colorear cada etiqueta entera",
        SettingsKey::LabelsOutline => "Contorno",
        SettingsKey::LabelsOutlineHover => "Dibujar solo los bordes entre etiquetas",
        SettingsKey::SmoothCamera => "Movimiento suave",
        SettingsKey::SmoothCameraHover => "Activar inercia al soltar, zoom amortiguado y transiciones suaves",
        SettingsKey::CameraMotionAdvanced => "Avanzado",
        SettingsKey::MotionCoastTau => "Decaimiento inercia",
        SettingsKey::MotionZoomTau => "Amortiguación zoom",
        SettingsKey::MotionVelocityEma => "Suavizado velocidad",
        SettingsKey::MotionMinSpeed => "Umbral de parada",
        SettingsKey::MotionMaxSpeed => "Velocidad máxima",
        SettingsKey::MotionReleasePause => "Pausa al soltar",
        SettingsKey::MotionTweenDuration => "Duración transición",
        SettingsKey::SphereTilt => "Inclinación",
        SettingsKey::SphereTiltHover => "Inclinar la cámara del globo hacia el horizonte (0° = cenit)",
        SettingsKey::SphereHeading => "Rumbo",
        SettingsKey::SphereHeadingHover => {
            "Rotar el rumbo del globo (-180° a 180°, 0° = norte arriba)"
        }
    })
}
