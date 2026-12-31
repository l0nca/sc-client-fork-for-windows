# SC Client for Windows

SC Client показывает лайки, ленту, плейлисты и результаты поиска SoundCloud в главном окне. Трек можно запустить из списка и управлять звуком, очередью и перемоткой в нижней панели.

## Версия 0.4.0

Скачайте `SC-Client-0.4.0.exe` из Assets и запустите файл на Windows 10 или 11 x64 с Microsoft Edge WebView2 Runtime. Это предварительная переносимая сборка для ручного запуска. [Выпуск 0.4.0](https://github.com/l0nca/sc-client-fork-for-windows/releases/tag/v0.4.0)

## Вход в SoundCloud

- В **Настройках** вставьте действующий OAuth-токен своего аккаунта или выберите **Импортировать oauth.env**. Файл может содержать `oauth_token` или `access_token`. При истечении сеанса импортируйте обновлённый файл.
- Для входа через браузер укажите Client ID и Client Secret из карточки зарегистрированного приложения SoundCloud. Добавьте в регистрацию адрес возврата `http://127.0.0.1:53749/callback`. Нажмите **Войти в SoundCloud** и подтвердите доступ в системном браузере. [Регистрация приложения SoundCloud](https://developers.soundcloud.com/docs/api/register-app)
- Если страница SoundCloud показывает ошибку, нажмите **Отменить вход** в SC Client и **Проверить вход на сайте**. Повторите подключение в SC Client после успешного входа на сайте. [Справка SoundCloud](https://help.soundcloud.com/hc/en-us/articles/115003566528-Unable-to-Sign-In-to-Your-Account)

## Звук

В **Настройках → Звук** выберите стандартное или высокое качество. Настройка применяется при следующем запуске трека. SC Client использует потоки, доступные вашему аккаунту.

Проект независим от SoundCloud. [Сборка из исходников](DEVELOPMENT.md) · [Стабильный выпуск с установщиком](https://github.com/l0nca/sc-client-fork-for-windows/releases/latest)
