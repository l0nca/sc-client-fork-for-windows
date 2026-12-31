<script lang="ts">
  import { native, openSoundCloudPage } from './bridge'
  import { expiredOAuth, expiredOAuthMessage } from './oauth-error'

  let { profile, registered, remembered, imported, oauthExpired, busy, login, disconnect, save, importFile, useToken }: {
    profile?: string
    registered: boolean
    remembered?: boolean
    imported?: boolean
    oauthExpired: boolean
    busy: boolean
    login: () => Promise<void>
    disconnect: () => Promise<void>
    save: (clientId: string, clientSecret: string) => Promise<void>
    importFile: (file: File) => Promise<void>
    useToken: (token: string) => Promise<void>
  } = $props()

  let editing = $state(false)
  let saving = $state(false)
  let clientId = $state('')
  let clientSecret = $state('')
  let oauthToken = $state('')
  let message = $state('')
  let oauthPicker: HTMLInputElement

  const redirect = 'http://127.0.0.1:53749/callback'
  const redirectLabel = 'Адрес перенаправления'

  function showError(reason: unknown) {
    message = reason === expiredOAuth ? expiredOAuthMessage
      : typeof reason === 'string' ? reason : 'Не удалось сохранить подключение.'
  }

  async function saveAndLogin(event: SubmitEvent) {
    event.preventDefault()
    if (busy || saving) return
    saving = true
    message = ''
    try {
      const request = save(clientId.trim(), clientSecret.trim())
      clientSecret = ''
      await request
      clientId = ''
      editing = false
      await login()
    } catch (reason) { showError(reason) }
    finally { clientSecret = ''; saving = false }
  }

  async function copyRedirect() {
    try {
      await navigator.clipboard.writeText(redirect)
      message = 'Адрес скопирован.'
    } catch { message = 'Выделите адрес и скопируйте его.' }
  }

  async function chooseFile(event: Event) {
    const picker = event.currentTarget as HTMLInputElement
    const file = picker.files?.[0]
    picker.value = ''
    if (!file || busy || saving) return
    saving = true
    message = ''
    try { await importFile(file) }
    catch (reason) { showError(reason) }
    finally { saving = false }
  }

  async function useOAuth(event: SubmitEvent) {
    event.preventDefault()
    if (busy || saving) return
    saving = true
    message = ''
    try {
      const request = useToken(oauthToken)
      oauthToken = ''
      await request
    } catch (reason) { showError(reason) }
    finally { oauthToken = ''; saving = false }
  }
</script>

<section class="notice source-panel" aria-label="Аккаунт SoundCloud">
  <h2>Аккаунт SoundCloud</h2>
  {#if oauthExpired}
    <p role="alert">{expiredOAuthMessage}</p>
    <button class="secondary-button" type="button"
      onclick={() => void openSoundCloudPage('https://soundcloud.com/login').catch(showError)}>Открыть вход SoundCloud</button>
  {/if}
  {#if !native}
    <p>Подключение аккаунта доступно в приложении Windows.</p>
  {:else if profile}
    <p>{oauthExpired ? 'Последний аккаунт' : 'Вы вошли как'} <strong>{profile}</strong>.</p>
    {#if imported}<p>Подключение действует, пока действителен токен из файла.</p>{/if}
    {#if remembered === false}
      <p>Windows не сохранила сеанс. При следующем запуске потребуется вход.</p>
    {/if}
    <div class="local-actions">
      {#if !imported || registered}
        <button class="secondary-button" type="button" disabled={busy} onclick={() => void login()}>
          Войти заново
        </button>
      {/if}
      <button class="secondary-button" type="button" disabled={busy} onclick={() => void disconnect()}>
        Отключить аккаунт
      </button>
    </div>
  {:else if !registered || editing}
    {@render fileImport()}
    <button class="secondary-button" type="button" aria-expanded={editing} disabled={busy || saving}
      onclick={() => { editing = !editing; clientSecret = ''; clientId = ''; message = '' }}>
      Настроить ключи приложения
    </button>
    {#if editing}
    <div class="registration">
    <p>Для регистрации нового приложения SoundCloud требует Artist Pro. Укажите этот адрес возврата в настройках регистрации.</p>
    <div class="registration-redirect">
      <code aria-label={redirectLabel}>{redirect}</code>
      <button class="secondary-button" type="button" onclick={() => void copyRedirect()}>Скопировать</button>
    </div>
    <button class="secondary-button" type="button"
      onclick={() => void openSoundCloudPage('https://soundcloud.com/you/apps').catch(showError)}>Открыть регистрацию SoundCloud</button>
    <form class="registration-form" onsubmit={saveAndLogin}>
      <p>Возьмите Client ID и Client Secret из карточки одного приложения SoundCloud. Для токена из oauth.env есть отдельный вход по OAuth.</p>
      <label>Client ID<input type="text" autocomplete="off" spellcheck="false" maxlength="256" bind:value={clientId} required /></label>
      <label>Client Secret<input type="password" autocomplete="off" maxlength="1280" bind:value={clientSecret} required /></label>
      <p>Ключи хранятся в диспетчере учётных данных Windows.</p>
      <div class="local-actions">
        <button type="submit" class="pill" disabled={busy || saving || !clientId.trim() || !clientSecret.trim()}>
          Сохранить и войти
        </button>
        {#if registered}
          <button type="button" class="secondary-button" disabled={busy || saving}
            onclick={() => { editing = false; clientSecret = ''; clientId = ''; message = '' }}>Отмена</button>
        {/if}
      </div>
    </form>
    </div>
    {/if}
  {:else}
    <p>SC Client использует сохранённые ключи приложения и открывает подтверждение доступа в браузере.</p>
    <div class="local-actions">
      <button class="pill" type="button" disabled={busy || saving} onclick={() => void login()}>Войти в SoundCloud</button>
      <button class="secondary-button" type="button" disabled={busy || saving}
        onclick={() => { editing = true; message = '' }}>Изменить ключи</button>
      {#if !oauthExpired}
        <button class="secondary-button" type="button" disabled={busy || saving}
          onclick={() => void openSoundCloudPage('https://soundcloud.com/login').catch(showError)}>
          Проверить вход на сайте
        </button>
      {/if}
    </div>
  {/if}
  {#if native && ((profile && imported) || (!profile && registered && !editing))}
    {@render fileImport()}
  {/if}
  {#if message}<p role="status">{message}</p>{/if}
</section>

{#snippet fileImport()}
  <form class="registration-form" onsubmit={useOAuth}>
    <label>OAuth-токен<input type="password" autocomplete="off" maxlength="2560" bind:value={oauthToken} required /></label>
    <div class="local-actions">
      <button class="pill" type="submit" disabled={busy || saving || !oauthToken.trim()}>Войти по OAuth</button>
      <input type="file" accept=".env,.txt" aria-label="OAuth-файл" hidden bind:this={oauthPicker}
        onchange={(event) => void chooseFile(event)} />
      <button class="secondary-button" type="button" disabled={busy || saving}
        onclick={() => oauthPicker.click()}>Импортировать oauth.env</button>
    </div>
  </form>
{/snippet}

<style>
  .registration-redirect {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 12px 0;
  }
  .registration-redirect code {
    padding: 8px 10px;
    background: #23201e;
    color: #ffe3d4;
    border-radius: 6px;
    user-select: all;
  }
  .registration-form { display: grid; gap: 12px; max-width: 430px; margin-block-start: 14px; }
  .registration-form label { display: grid; gap: 6px; font-size: 13px; color: var(--muted); }
  .registration-form input {
    width: 100%;
    padding: 9px 10px;
    color: inherit;
    border: 1px solid #55453b;
    border-radius: 6px;
    background: #181614;
  }
  .registration-form p, .registration-form .local-actions { margin: 0; }
  .registration { margin-top: 16px; }
</style>
