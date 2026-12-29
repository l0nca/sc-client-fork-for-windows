use reqwest::redirect::Policy;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{Url, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{Updater, UpdaterExt};

pub const CHECK_MENU_ID: &str = "check-for-updates";

const TITLE: &str = "Обновление клиента";
const REPOSITORY_RELEASES: &str = "/l0nca/sc-client-fork-for-windows/releases/";
static BUSY: AtomicBool = AtomicBool::new(false);

struct CheckGuard;

impl Drop for CheckGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

pub fn check(window: WebviewWindow, manual: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let guard = CheckGuard;
    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        run_check(window, manual).await;
    });
}

async fn run_check(window: WebviewWindow, manual: bool) {
    let result = match updater(&window) {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    let mut update = match result {
        Ok(Some(update)) if release_asset(&update.download_url, &update.version) => update,
        Ok(None) => {
            if manual {
                notice(
                    &window,
                    "У вас установлена актуальная версия.",
                    MessageDialogKind::Info,
                );
            }
            return;
        }
        _ => {
            if manual {
                notice(
                    &window,
                    "Не удалось проверить обновления. Проверьте подключение или попробуйте позже.",
                    MessageDialogKind::Warning,
                );
            }
            return;
        }
    };

    if !confirm(
        &window,
        format!(
            "Доступна версия {}. Скачать и проверить обновление? Воспроизведение продолжится.",
            update.version
        ),
        "Скачать",
    )
    .await
    {
        return;
    }

    update.timeout = Some(Duration::from_secs(120));
    let Ok(bytes) = update.download(|_, _| {}, || {}).await else {
        notice(
            &window,
            "Не удалось скачать обновление или подтвердить его подпись.",
            MessageDialogKind::Warning,
        );
        return;
    };

    if confirm(
        &window,
        "Подпись проверена. Установить обновление и перезапустить клиент? Воспроизведение прервётся.".into(),
        "Установить и перезапустить",
    )
    .await
        && update.install(bytes).is_err()
    {
        notice(&window, "Не удалось запустить установщик обновления.", MessageDialogKind::Warning);
    }
}

fn updater(window: &WebviewWindow) -> tauri_plugin_updater::Result<Updater> {
    window
        .updater_builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .configure_client(|client| client.redirect(redirect_policy()))
        .build()
}

fn notice(window: &WebviewWindow, message: &str, kind: MessageDialogKind) {
    window
        .dialog()
        .message(message)
        .title(TITLE)
        .parent(window)
        .kind(kind)
        .show(|_| {});
}

async fn confirm(window: &WebviewWindow, message: String, accept: &str) -> bool {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .message(message)
        .title(TITLE)
        .parent(window)
        .buttons(MessageDialogButtons::OkCancelCustom(
            accept.into(),
            "Позже".into(),
        ))
        .show(move |accepted| {
            let _ = sender.send(accepted);
        });
    receiver.await.unwrap_or(false)
}

fn https_origin(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

fn github_release(url: &Url) -> bool {
    https_origin(url)
        && url.host_str() == Some("github.com")
        && url.query().is_none()
        && url.path().starts_with(REPOSITORY_RELEASES)
}

fn release_asset(url: &Url, version: &str) -> bool {
    github_release(url)
        && url.path()
            == format!(
                "{REPOSITORY_RELEASES}download/v{version}/sc-client-fork_{version}_x64-setup.exe"
            )
}

fn asset_cdn(url: &Url) -> bool {
    https_origin(url) && url.host_str() == Some("release-assets.githubusercontent.com")
}

fn redirect_policy() -> Policy {
    Policy::custom(|attempt| {
        let url = attempt.url();
        let from_release = attempt
            .previous()
            .last()
            .is_some_and(|previous| github_release(previous) || asset_cdn(previous));
        if attempt.previous().len() < 5 && from_release && (github_release(url) || asset_cdn(url)) {
            attempt.follow()
        } else {
            attempt.error("update redirected outside this GitHub repository or its asset CDN")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use tauri::test::mock_builder;

    const MANIFEST_URL: &str =
        "https://github.com/l0nca/sc-client-fork-for-windows/releases/latest/download/latest.json";
    const ASSET: &str =
        "https://github.com/l0nca/sc-client-fork-for-windows/releases/download/v0.2.0/sc-client-fork_0.2.0_x64-setup.exe";

    #[test]
    fn restricts_update_asset_to_the_exact_repo_tag_and_filename() {
        let exact = ASSET.parse().unwrap();
        assert!(release_asset(&exact, "0.2.0"));
        assert!(!release_asset(&exact, "0.3.0"));
        for target in [
            ASSET.replace("https", "http"),
            ASSET.replace("github.com", "github.com.example.invalid"),
            ASSET.replace("github.com", "github.com:8443"),
            ASSET.replace("l0nca/", "someone-else/"),
            format!("{ASSET}?extra=1"),
            format!("{ASSET}#fragment"),
        ] {
            assert!(!release_asset(&target.parse().unwrap(), "0.2.0"));
        }
        assert!(github_release(&MANIFEST_URL.parse().unwrap()));
        assert!(asset_cdn(
            &"https://release-assets.githubusercontent.com/synthetic?token=synthetic"
                .parse()
                .unwrap()
        ));
        assert!(!asset_cdn(
            &"https://release-assets.githubusercontent.com.example.invalid/synthetic"
                .parse()
                .unwrap()
        ));
    }

    fn config() -> Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
    }

    #[test]
    fn production_requires_signed_versions_and_has_one_endpoint_without_ipc() {
        let config = config();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["endpoints"], serde_json::json!([MANIFEST_URL]));
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(
            config["app"]["security"]["capabilities"],
            serde_json::json!([])
        );
        assert_eq!(config["app"]["withGlobalTauri"], false);
    }

    #[test]
    fn unavailable_network_returns_an_error_without_trying_another_source() {
        let app = mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(tauri::generate_context!())
            .unwrap();
        let updater = app
            .updater_builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .endpoints(vec![MANIFEST_URL.parse().unwrap()])
            .unwrap()
            .configure_client(|client| {
                client
                    .redirect(redirect_policy())
                    .resolve("github.com", "127.0.0.1:9".parse().unwrap())
            })
            .build()
            .unwrap();
        assert!(tauri::async_runtime::block_on(updater.check()).is_err());
    }

    #[test]
    #[ignore = "requires locally built signed release files"]
    fn verifies_nsis_and_rejects_tampered_package_signature_and_manifest_version() {
        use std::{fs, path::PathBuf};
        let dir = PathBuf::from(std::env::var_os("SC_UPDATE_TEST_DIR").unwrap());
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("latest.json")).unwrap()).unwrap();
        let asset_url: Url = manifest["platforms"]["windows-x86_64"]["url"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let name = asset_url.path_segments().unwrap().next_back().unwrap();
        assert!(release_asset(
            &asset_url,
            manifest["version"].as_str().unwrap()
        ));
        let mut package = fs::read(dir.join(name)).unwrap();
        let public_key = config()["plugins"]["updater"]["pubkey"]
            .as_str()
            .unwrap()
            .to_owned();
        let app = mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(tauri::generate_context!())
            .unwrap();
        let updater = app
            .updater_builder()
            .pubkey(public_key)
            .version_comparator(|_, _| true)
            .endpoints(vec![MANIFEST_URL.parse().unwrap()])
            .unwrap()
            .build()
            .unwrap();

        let update = updater.restore_update(manifest.clone()).unwrap().unwrap();
        update
            .verify(&package)
            .expect("issuer signature and embedded version must verify");
        let last = package.last_mut().unwrap();
        *last ^= 1;
        assert!(update.verify(&package).is_err());
        *package.last_mut().unwrap() ^= 1;

        let mut bad_signature = manifest.clone();
        bad_signature["platforms"]["windows-x86_64"]["signature"] =
            serde_json::json!("invalid signature");
        let bad = updater.restore_update(bad_signature).unwrap().unwrap();
        assert!(bad.verify(&package).is_err());

        let mut wrong_version = manifest;
        wrong_version["version"] = serde_json::json!("9.9.9");
        let mismatched = updater.restore_update(wrong_version).unwrap().unwrap();
        assert!(mismatched.verify(&package).is_err());
    }
}
