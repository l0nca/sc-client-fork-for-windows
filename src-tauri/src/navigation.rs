use tauri::Url;

pub const SOUND_CLOUD_HOME: &str = "https://soundcloud.com/";

pub fn soundcloud_page(url: &Url) -> bool {
    secure_origin(url)
        && matches!(
            url.host_str(),
            Some("soundcloud.com" | "www.soundcloud.com" | "secure.soundcloud.com")
        )
}

pub fn local_page(url: &Url) -> bool {
    secure_origin(url)
        && url.host_str() == Some("tauri.localhost")
        && matches!(url.path(), "/" | "/index.html" | "/next.html" | "/legacy-index.html")
        && url.query().is_none()
}

fn secure_origin(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_official_pages_and_login_origin() {
        for url in [
            SOUND_CLOUD_HOME,
            "https://soundcloud.com/discover",
            "https://soundcloud.com/search?q=synthetic",
            "https://www.soundcloud.com/",
            "https://secure.soundcloud.com/",
        ] {
            assert!(soundcloud_page(&url.parse().unwrap()), "{url}");
        }
    }

    #[test]
    fn rejects_external_and_nonstandard_targets() {
        for url in [
            "https://example.invalid/",
            "https://soundcloud.com.example.invalid/",
            "https://custom.soundcloud.com/",
            "https://soundcloud.com@example.invalid/",
            "https://example.invalid:password@soundcloud.com/",
            "https://soundcloud.com:8443/",
            "https://soundcloud.com./",
            "http://soundcloud.com/",
            "https://tauri.localhost/",
            "about:blank",
            "javascript:alert(1)",
            "file:///C:/test/index.html",
            "blob:https://soundcloud.com/synthetic",
        ] {
            assert!(!soundcloud_page(&url.parse().unwrap()), "{url}");
        }
    }

    #[test]
    fn local_mode_stays_on_its_bundled_page() {
        for url in [
            "https://tauri.localhost/",
            "https://tauri.localhost/index.html",
        ] {
            assert!(local_page(&url.parse().unwrap()), "{url}");
        }
        for url in [
            SOUND_CLOUD_HOME,
            "http://tauri.localhost/",
            "https://tauri.localhost:8443/",
            "https://tauri.localhost/other.html",
            "https://tauri.localhost/?test=1",
        ] {
            assert!(!local_page(&url.parse().unwrap()), "{url}");
        }
    }
}
