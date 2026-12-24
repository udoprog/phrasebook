use crate::Lang;

/// How well `offered` serves someone who wants `wanted`, for two tags of the
/// same language: the script counts first, then the region.
pub(crate) fn closeness(wanted: Lang, offered: Lang) -> (u8, u8) {
    let script = match (usual_script(&wanted), usual_script(&offered)) {
        (wanted, offered) if wanted == offered => 2,
        (Some(_), Some(_)) => 0,
        // One of them does not say, so they may be the same.
        _ => 1,
    };

    let region = if wanted.region() == offered.region() {
        2
    } else if latin_american(wanted, offered) || latin_american(offered, wanted) {
        1
    } else {
        0
    };

    (script, region)
}

/// The script of `lang`, spelled out or the usual one, for languages whose
/// tags often leave out which of two it is.
fn usual_script(lang: &Lang) -> Option<&str> {
    lang.script().or(match (lang.language(), lang.region()) {
        ("zh", Some("TW" | "HK" | "MO")) => Some("Hant"),
        ("zh", _) => Some("Hans"),
        ("sr", Some("ME")) => Some("Latn"),
        ("sr", _) => Some("Cyrl"),
        _ => None,
    })
}

/// Whether `area` is Latin American Spanish, `es-419`, and `lang` the Spanish
/// of a region CLDR places under it.
fn latin_american(area: Lang, lang: Lang) -> bool {
    area.language() == "es"
        && area.region() == Some("419")
        && matches!(
            lang.region(),
            Some(
                "AR" | "BO"
                    | "BR"
                    | "BZ"
                    | "CL"
                    | "CO"
                    | "CR"
                    | "CU"
                    | "DO"
                    | "EC"
                    | "GT"
                    | "HN"
                    | "MX"
                    | "NI"
                    | "PA"
                    | "PE"
                    | "PR"
                    | "PY"
                    | "SV"
                    | "US"
                    | "UY"
                    | "VE"
            )
        )
}
