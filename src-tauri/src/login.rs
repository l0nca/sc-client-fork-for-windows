//! Interactive authorization for the owner's own SoundCloud application.
//! No application credentials or authorization codes cross the UI bridge.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::Url;

const ADDRESS: &str = "127.0.0.1:53749";
pub const REDIRECT: &str = "http://127.0.0.1:53749/callback";
const TIMEOUT: &str =
    "SoundCloud — браузер не подтвердил вход вовремя. Проверьте вход на сайте SoundCloud и повторите попытку.";
const INVALID: &str = "SoundCloud — некорректный ответ при входе.";
const CANCELLED: &str = "SoundCloud — вход отменён или отклонён.";
pub const USER_CANCELLED: &str = "oauth_login_cancelled";

#[derive(Default)]
pub struct LoginAttempt(AtomicBool);

impl LoginAttempt {
    /// Either the callback or the user can end the wait, whichever comes first.
    pub fn finish_waiting(&self) -> bool {
        !self.0.swap(true, Ordering::Relaxed)
    }

    fn check_waiting(&self) -> Result<(), &'static str> {
        if self.0.load(Ordering::Relaxed) {
            return Err(USER_CANCELLED);
        }
        Ok(())
    }
}

#[cfg(windows)]
pub fn open_browser(url: &Url) -> Result<(), &'static str> {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        core::w,
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };

    let target: Vec<_> = url.as_str().encode_utf16().chain([0]).collect();
    // SAFETY: Both strings are terminated and live through the call. The
    // caller supplies a validated HTTPS site without command arguments.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("SoundCloud — не удалось открыть браузер.");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_browser(_: &Url) -> Result<(), &'static str> {
    Err("official_unavailable")
}

fn nonce() -> Result<String, &'static str> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "SoundCloud — не удалось начать безопасный вход.")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn authorization(client_id: &str, verifier: &str, state: &str) -> Url {
    let mut url = Url::parse("https://secure.soundcloud.com/authorize").unwrap();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("response_type", "code")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state);
    url
}

// Unrelated connections (including browser probes) cannot cancel a pending login.
fn callback(request: &str, expected: &str) -> Option<Result<String, &'static str>> {
    let mut lines = request.split("\r\n");
    let target = lines
        .next()?
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    if target.contains('#') || !target.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let mut host = None;
    for line in lines.take_while(|line| !line.is_empty()) {
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("host") && host.replace(value.trim()).is_some() {
            return None;
        }
    }
    if host != Some(ADDRESS) {
        return None;
    }

    let mut url = Url::parse(REDIRECT).ok()?;
    url.set_query(Some(target));
    let (mut state, mut code, mut error) = (None, None, false);
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code" if code.is_none() => code = Some(value.into_owned()),
            "error" if !error => error = true,
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if state.as_deref() != Some(expected) {
        return None;
    }
    Some(match (code, error) {
        (Some(code), false) if !code.is_empty() && code.bytes().all(|b| b.is_ascii_graphic()) => {
            Ok(code)
        }
        (None, true) => Err(CANCELLED),
        _ => Err(INVALID),
    })
}

fn receive(
    stream: &mut TcpStream,
    state: &str,
    deadline: Instant,
    attempt: &LoginAttempt,
) -> Option<Result<String, &'static str>> {
    let mut buffer = [0; 16_384];
    let mut used = 0;
    while used < buffer.len() {
        attempt.check_waiting().ok()?;
        let timeout = deadline
            .checked_duration_since(Instant::now())?
            .min(Duration::from_millis(200));
        stream.set_read_timeout(Some(timeout)).ok()?;
        let count = match stream.read(&mut buffer[used..]) {
            Ok(count) => count,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                continue;
            }
            Err(_) => return None,
        };
        if count == 0 {
            break;
        }
        used += count;
        if buffer[..used].windows(4).any(|s| s == b"\r\n\r\n") {
            return callback(std::str::from_utf8(&buffer[..used]).ok()?, state);
        }
    }
    None
}

fn wait_for_code(
    listener: TcpListener,
    state: &str,
    deadline: Instant,
    attempt: &LoginAttempt,
) -> Result<String, &'static str> {
    while Instant::now() < deadline {
        attempt.check_waiting()?;
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(_) => return Err("SoundCloud — не удалось принять ответ браузера."),
        };
        if stream.set_nonblocking(false).is_err() {
            continue;
        }
        let result = receive(
            &mut stream,
            state,
            deadline.min(Instant::now() + Duration::from_secs(2)),
            attempt,
        );
        if result.is_some() {
            if !attempt.finish_waiting() {
                return Err(USER_CANCELLED);
            }
        } else {
            attempt.check_waiting()?;
        }
        let (status, message) = match &result {
            Some(Ok(_)) => (
                "200 OK",
                "Ответ получен. Вернитесь в SC Client, чтобы завершить вход.",
            ),
            Some(Err(_)) => (
                "400 Bad Request",
                "Вход не выполнен. Вернитесь в SC Client.",
            ),
            None => ("400 Bad Request", "Запрос отклонён."),
        };
        if stream
            .set_write_timeout(Some(Duration::from_millis(500)))
            .is_ok()
        {
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{message}", message.len());
        }
        if let Some(result) = result {
            return result;
        }
    }
    if attempt.finish_waiting() {
        Err(TIMEOUT)
    } else {
        Err(USER_CANCELLED)
    }
}

/// Blocking. Run on a worker thread, never the Tauri event loop.
pub fn login(client_id: &str, attempt: &LoginAttempt) -> Result<(String, String), &'static str> {
    attempt.check_waiting()?;
    let listener =
        TcpListener::bind(ADDRESS).map_err(|_| "SoundCloud — порт 53749 занят или недоступен.")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "SoundCloud — не удалось подготовить вход.")?;
    let state = nonce()?;
    let verifier = nonce()?;
    attempt.check_waiting()?;
    open_browser(&authorization(client_id, &verifier, &state))?;
    let code = wait_for_code(
        listener,
        &state,
        Instant::now() + Duration::from_secs(180),
        attempt,
    )?;
    Ok((code, verifier))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_uses_s256_without_exposing_the_verifier() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let url = authorization("test&state=spoof", verifier, "expected");
        assert_eq!(
            url.origin().ascii_serialization(),
            "https://secure.soundcloud.com"
        );
        assert_eq!(url.path(), "/authorize");
        assert!(!url.as_str().contains(verifier));
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["client_id"], "test&state=spoof");
        assert_eq!(params["state"], "expected");
        assert_eq!(params["redirect_uri"], format!("http://{ADDRESS}/callback"));
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(
            params["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    fn request(query: &str) -> String {
        format!("GET /callback?{query} HTTP/1.1\r\nHost: {ADDRESS}\r\n\r\n")
    }

    #[test]
    fn only_a_single_matching_callback_can_complete_login() {
        let valid = request("state=nonce&code=demo%2B1");
        assert_eq!(callback(&valid, "nonce"), Some(Ok("demo+1".into())));
        for invalid in [
            valid.replace("GET", "POST"),
            valid.replace("/callback?", "/callback/other?"),
            valid.replace(ADDRESS, "example.org"),
            valid.replace(ADDRESS, &format!("{ADDRESS}\r\nHost: {ADDRESS}")),
            request("code=test"),
            request("state=wrong&code=test"),
            request("state=nonce&state=nonce&code=test"),
            request("state=nonce&code=a&code=b"),
        ] {
            assert_eq!(callback(&invalid, "nonce"), None);
        }
        assert_eq!(
            callback(&request("state=nonce&error=access_denied"), "nonce"),
            Some(Err(CANCELLED))
        );
        for query in [
            "state=nonce",
            "state=nonce&code=",
            "state=nonce&code=test&error=denied",
        ] {
            assert_eq!(callback(&request(query), "nonce"), Some(Err(INVALID)));
        }
    }

    #[test]
    fn listener_ignores_unrelated_requests_and_closes_on_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let attempt = LoginAttempt::default();
            let result = wait_for_code(
                listener,
                "ok",
                Instant::now() + Duration::from_secs(5),
                &attempt,
            );
            assert!(!attempt.finish_waiting());
            result
        });
        for (state, status) in [("wrong", "400"), ("ok", "200")] {
            let mut socket = TcpStream::connect(address).unwrap();
            socket
                .write_all(request(&format!("code=synthetic&state={state}")).as_bytes())
                .unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(!response.contains("synthetic"));
        }
        assert_eq!(worker.join().unwrap(), Ok("synthetic".into()));
        let idle = TcpListener::bind("127.0.0.1:0").unwrap();
        idle.set_nonblocking(true).unwrap();
        assert_eq!(
            wait_for_code(idle, "none", Instant::now(), &LoginAttempt::default()),
            Err(TIMEOUT)
        );
    }

    #[test]
    fn cancelled_listener_cannot_accept_a_late_browser_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        socket
            .write_all(request("code=synthetic&state=nonce").as_bytes())
            .unwrap();
        let attempt = LoginAttempt::default();
        assert!(attempt.finish_waiting());
        assert_eq!(
            wait_for_code(
                listener,
                "nonce",
                Instant::now() + Duration::from_secs(5),
                &attempt
            ),
            Err(USER_CANCELLED)
        );
    }
}
