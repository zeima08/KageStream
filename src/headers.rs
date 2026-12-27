use serde::{Deserialize, Serialize};

use crate::tools::is_twitch_url;

/// Un en-tête HTTP fourni par l'utilisateur pour contourner un refus de la
/// source (Referer, Origin, Cookie, jeton d'autorisation…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

impl HttpHeader {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

pub const DEFAULT_USER_AGENT: &str = "curl/8.22.0";
pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Analyse le champ « En-têtes HTTP » : une ligne `Nom: valeur` par en-tête.
/// Les lignes vides et les commentaires `#` sont ignorés.
pub fn parse_headers(input: &str) -> Result<Vec<HttpHeader>, String> {
    let mut headers = Vec::new();
    for (index, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("En-tête {} invalide : « Nom: valeur » attendu.", index + 1))?;
        let name = name.trim();
        let value = value.trim();
        validate_header_name(name).map_err(|message| format!("Ligne {} : {message}", index + 1))?;
        validate_header_value(value)
            .map_err(|message| format!("Ligne {} : {message}", index + 1))?;
        headers.push(HttpHeader::new(name, value));
    }
    Ok(headers)
}

fn validate_header_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("le nom de l'en-tête est vide.".into());
    }
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
    {
        return Err(format!("nom d'en-tête invalide « {name} »."));
    }
    Ok(())
}

fn validate_header_value(value: &str) -> Result<(), String> {
    if value
        .bytes()
        .any(|byte| byte == b'\r' || byte == b'\n' || byte == 0)
    {
        return Err("la valeur contient un retour à la ligne ou un octet nul.".into());
    }
    Ok(())
}

fn upsert(headers: &mut Vec<HttpHeader>, header: HttpHeader) {
    if let Some(existing) = headers
        .iter_mut()
        .find(|existing| existing.name.eq_ignore_ascii_case(&header.name))
    {
        *existing = header;
    } else {
        headers.push(header);
    }
}

/// En-têtes effectifs pour une source HTTP : les valeurs par défaut ne sont
/// ajoutées que hors Twitch (le user-agent de Streamlink y est nécessaire
/// pour obtenir les jetons d'accès), puis les en-têtes personnalisés les
/// remplacent, insensiblement à la casse.
pub fn effective_headers(url: &str, custom: &[HttpHeader]) -> Vec<HttpHeader> {
    let mut effective = Vec::new();
    if !is_twitch_url(url) {
        effective.push(HttpHeader::new("User-Agent", DEFAULT_USER_AGENT));
        effective.push(HttpHeader::new("Accept", "*/*"));
    }
    for header in custom {
        upsert(&mut effective, header.clone());
    }
    effective
}

/// Profil de secours utilisé quand la source refuse les en-têtes par défaut :
/// navigateur, langue, et Referer/Origin déduits du domaine ciblé.
pub fn automatic_headers(url: &str) -> Vec<HttpHeader> {
    if is_twitch_url(url) {
        return Vec::new();
    }
    let mut headers = vec![
        HttpHeader::new("User-Agent", BROWSER_USER_AGENT),
        HttpHeader::new("Accept", "*/*"),
        HttpHeader::new("Accept-Language", "fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7"),
    ];
    if let Some(origin) = origin_of(url) {
        headers.push(HttpHeader::new("Referer", format!("{origin}/")));
        headers.push(HttpHeader::new("Origin", origin));
    }
    headers
}

/// En-têtes automatiques, sauf ceux que l'utilisateur a explicitement fournis.
pub fn effective_headers_with_auto(url: &str, custom: &[HttpHeader]) -> Vec<HttpHeader> {
    let mut effective = automatic_headers(url);
    for header in custom {
        upsert(&mut effective, header.clone());
    }
    effective
}

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{authority}"))
}

/// Arguments `--http-header` de Streamlink.
pub fn streamlink_http_args(url: &str, custom: &[HttpHeader]) -> Vec<String> {
    let mut args = Vec::new();
    for header in effective_headers(url, custom) {
        args.push("--http-header".into());
        args.push(format!("{}={}", header.name, header.value));
    }
    args
}

/// En-têtes à transmettre à FFmpeg : user-agent à part (option `-user_agent`)
/// et le reste dans la valeur CRLF de `-headers`.
pub fn ffmpeg_http_options(url: &str, custom: &[HttpHeader]) -> (Option<String>, String) {
    let effective = effective_headers(url, custom);
    let user_agent = effective
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("User-Agent"))
        .map(|header| header.value.clone());
    let mut headers = String::new();
    for header in effective {
        if header.name.eq_ignore_ascii_case("User-Agent") {
            continue;
        }
        headers.push_str(&header.name);
        headers.push_str(": ");
        headers.push_str(&header.value);
        headers.push_str("\r\n");
    }
    (user_agent, headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headers_and_ignores_blank_lines_and_comments() {
        let headers = parse_headers(
            "# contournement\nReferer: https://example.test/\n\nOrigin: https://example.test",
        )
        .unwrap();
        assert_eq!(
            headers,
            vec![
                HttpHeader::new("Referer", "https://example.test/"),
                HttpHeader::new("Origin", "https://example.test"),
            ]
        );
    }

    #[test]
    fn rejects_invalid_header_lines_and_crlf() {
        assert!(parse_headers("Referer sans deux-points").is_err());
        assert!(parse_headers("Referer: bon\rX-Evil: oui").is_err());
        assert!(parse_headers("Nom invalide: valeur").is_err());
    }

    #[test]
    fn defaults_apply_outside_twitch_and_custom_headers_override_them() {
        let custom = vec![
            HttpHeader::new("user-agent", "MonClient/1.0"),
            HttpHeader::new("Referer", "https://example.test/"),
        ];
        let effective = effective_headers("https://iptv.example.test/live.m3u8", &custom);
        assert_eq!(
            effective,
            vec![
                HttpHeader::new("user-agent", "MonClient/1.0"),
                HttpHeader::new("Accept", "*/*"),
                HttpHeader::new("Referer", "https://example.test/"),
            ]
        );
    }

    #[test]
    fn twitch_keeps_its_own_user_agent_unless_the_user_overrides_it() {
        assert!(effective_headers("https://www.twitch.tv/zeima", &[]).is_empty());
        let custom = vec![HttpHeader::new("Referer", "https://www.twitch.tv/")];
        assert_eq!(
            effective_headers("https://www.twitch.tv/zeima", &custom),
            custom
        );
    }

    #[test]
    fn streamlink_and_ffmpeg_receive_the_same_effective_headers() {
        let custom = vec![
            HttpHeader::new("Referer", "https://example.test/"),
            HttpHeader::new("Cookie", "session=abc"),
        ];
        let args = streamlink_http_args("https://example.test/live", &custom);
        assert!(args.contains(&"Referer=https://example.test/".to_string()));
        assert!(args.contains(&"Cookie=session=abc".to_string()));

        let (agent, headers) = ffmpeg_http_options("https://example.test/live", &custom);
        assert_eq!(agent.as_deref(), Some(DEFAULT_USER_AGENT));
        assert_eq!(
            headers,
            "Accept: */*\r\nReferer: https://example.test/\r\nCookie: session=abc\r\n"
        );
    }

    #[test]
    fn automatic_headers_use_the_source_domain_and_are_overridable() {
        let headers = effective_headers_with_auto(
            "https://iptv.example.test/live/channel.m3u8?token=secret",
            &[],
        );
        assert!(headers.contains(&HttpHeader::new("User-Agent", BROWSER_USER_AGENT)));
        assert!(headers.contains(&HttpHeader::new(
            "Accept-Language",
            "fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7"
        )));
        assert!(headers.contains(&HttpHeader::new("Referer", "https://iptv.example.test/")));
        assert!(headers.contains(&HttpHeader::new("Origin", "https://iptv.example.test")));

        let custom = [HttpHeader::new(
            "referer",
            "https://another.example.test/page",
        )];
        let headers = effective_headers_with_auto("https://iptv.example.test/live.m3u8", &custom);
        assert!(headers.iter().any(|header| {
            header.name.eq_ignore_ascii_case("Referer")
                && header.value == "https://another.example.test/page"
        }));
        assert!(!headers.iter().any(|header| {
            header.name.eq_ignore_ascii_case("Referer")
                && header.value == "https://iptv.example.test/"
        }));
    }

    #[test]
    fn automatic_headers_leave_twitch_on_streamlinks_defaults() {
        let headers = effective_headers_with_auto("https://www.twitch.tv/zeima", &[]);
        assert!(headers.is_empty());
    }
}
