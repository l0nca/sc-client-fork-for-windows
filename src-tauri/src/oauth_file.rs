//! Import user-selected OAuth assignments as data.

use std::{fs::File, io::Read, path::Path};

pub const MAX_BYTES: usize = 16 * 1024;
const INVALID: &str = "SoundCloud — в OAuth-файле есть некорректные или повторяющиеся поля.";
const MISSING_ACCESS: &str = "SoundCloud — в файле нужен действующий oauth_token или access_token.";
const MISSING_SECRET: &str =
    "SoundCloud — для входа нужны Client ID и Client Secret одного приложения.";

pub enum OAuthFile {
    Access(String),
    Registration { id: String, secret: String },
}

pub fn read(path: &Path) -> Result<OAuthFile, &'static str> {
    let file = File::open(path).map_err(|_| "SoundCloud — не удалось открыть OAuth-файл.")?;
    let mut input = String::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_string(&mut input)
        .map_err(|_| "SoundCloud — не удалось прочитать OAuth-файл в UTF-8.")?;
    parse(&input)
}

pub fn access_token(value: &str) -> Result<String, &'static str> {
    let mut token = value.trim();
    if let Some((scheme, rest)) = token.split_once(' ') {
        if scheme.eq_ignore_ascii_case("oauth") || scheme.eq_ignore_ascii_case("bearer") {
            token = rest.trim_start();
        }
    }
    if token.is_empty() || token.len() > 2560 || !token.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err(INVALID);
    }
    Ok(token.to_owned())
}

fn value(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    if let Some(quote @ ('\'' | '"')) = raw.chars().next() {
        let (value, trailing) = raw[1..].split_once(quote)?;
        let trailing = trailing.trim_start();
        return (trailing.is_empty() || trailing.starts_with('#')).then_some(value);
    }
    let end = raw
        .char_indices()
        .find(|(index, ch)| {
            *ch == '#' && (*index == 0 || raw.as_bytes()[index - 1].is_ascii_whitespace())
        })
        .map_or(raw.len(), |(index, _)| index);
    Some(raw[..end].trim_end())
}

pub fn parse(input: &str) -> Result<OAuthFile, &'static str> {
    if input.len() > MAX_BYTES {
        return Err("SoundCloud — размер OAuth-файла превышает 16 КБ.");
    }
    let (mut id, mut secret, mut access) = (None, None, None);
    for line in input.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let target = match key.as_str() {
            "client_id" | "sc_client_id" | "soundcloud_client_id" => &mut id,
            "client_secret" | "sc_client_secret" | "soundcloud_client_secret" => &mut secret,
            "oauth_token" | "access_token" | "sc_oauth_token" => &mut access,
            // A refresh token is bound to the app that issued it. Do not mix it
            // with registration credentials taken from another source.
            _ => continue,
        };
        let text = value(raw).ok_or(INVALID)?.trim();
        if text.is_empty() {
            continue;
        }
        if target.is_some() {
            return Err(INVALID);
        }
        *target = Some(
            if matches!(
                key.as_str(),
                "oauth_token" | "access_token" | "sc_oauth_token"
            ) {
                access_token(text)?
            } else {
                if !text.bytes().all(|byte| byte.is_ascii_graphic()) {
                    return Err(INVALID);
                }
                text.to_owned()
            },
        );
    }
    match (id, secret, access) {
        (Some(id), Some(secret), _) => Ok(OAuthFile::Registration { id, secret }),
        (_, _, Some(token)) => Ok(OAuthFile::Access(token)),
        (Some(_), _, _) | (_, Some(_), _) => Err(MISSING_SECRET),
        _ => Err(MISSING_ACCESS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_the_supplied_format_without_using_the_refresh_token() {
        let result = parse("\u{feff}# notes\r\noauth_token=\"example-access\"\r\noauth_refresh_token=example-refresh");
        assert!(matches!(result, Ok(OAuthFile::Access(ref token)) if token == "example-access"));
    }

    #[test]
    fn recognizes_a_complete_application_registration() {
        let result =
            parse("export SC_CLIENT_ID=example-id\nSC_CLIENT_SECRET='example-secret' # comment");
        assert!(
            matches!(result, Ok(OAuthFile::Registration { ref id, ref secret }) if id == "example-id" && secret == "example-secret")
        );
    }

    #[test]
    fn rejects_conflicting_fields_and_incomplete_credentials() {
        assert!(matches!(parse("client_id=example"), Err(MISSING_SECRET)));
        assert!(matches!(
            parse("oauth_refresh_token=example"),
            Err(MISSING_ACCESS)
        ));
        assert!(matches!(
            parse("oauth_token=first\naccess_token=other"),
            Err(INVALID)
        ));
        assert!(matches!(parse("oauth_token='unclosed"), Err(INVALID)));
        assert!(matches!(parse("oauth_token=two words"), Err(INVALID)));
        assert_eq!(access_token(" OAuth example "), Ok("example".to_owned()));
        assert!(access_token("example\r\nAuthorization: other").is_err());
    }
}
