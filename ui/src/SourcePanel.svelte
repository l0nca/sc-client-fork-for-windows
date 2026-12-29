<script lang="ts">
  import { onMount } from 'svelte'
  import { catalogSource, native, openOfficialSite, renewToken, tokenHelp } from './bridge'
  import type { SourceStatus, TokenHelp } from './bridge'

  let status = $state<SourceStatus>()
  let pending = $state(false)
  let message = $state('')
  let opening = $state(false)
  let refreshing = $state(false)
  let help = $state<TokenHelp>()
  // 'ok' | 'fail' | '' — результат последнего обновления токена.
  let tokenResult = $state('')

  onMount(() => {
    void catalogSource().then((value) => { status = value }).catch(report)
    if (native) void tokenHelp().then((value) => { help = value }).catch(() => {})
  })

  async function renew() {
    refreshing = true
    tokenResult = ''
    try {
      tokenResult = (await renewToken()) ? 'ok' : 'fail'
    } catch {
      tokenResult = 'fail'
    } finally {
      refreshing = false
    }
  }
  function report(reason: unknown) {
    message = reason === 'official_unavailable'
      ? 'Официальный каталог пока недоступен. Источник остался «Демо».'
      : String(reason)
  }
  async function choose(source: 'demo' | 'official') {
    pending = true
    message = ''
    try { status = await catalogSource(source) }
    catch (reason) { report(reason) }
    finally { pending = false }
  }
  async function openPlayer() {
    opening = true
    message = ''
    try { await openOfficialSite() }
    catch (reason) { report(reason) }
    finally { opening = false }
  }
</script>

<section class="notice source-panel" aria-label="Источники">
  <h2>Источник каталога</h2>
  <p>В демо доступны синтетические треки, профили, альбомы и плейлисты.</p>
  <div class="local-actions">
    <button class="pill" type="button" disabled={pending || !status} aria-pressed={status?.active === 'demo'}
      onclick={() => void choose('demo')}>Демо</button>
    <button class="secondary-button" type="button" disabled={pending || !status}
      aria-pressed={status?.active === 'official'} onclick={() => void choose('official')}>Официальный каталог</button>
  </div>
  <p>Подключение каталога ждёт регистрации приложения, разрешения SoundCloud и защищённого серверного хранения секрета.</p>
  {#if help}
    <p class="token-kind">Токен: {help.token_var} — {help.token_kind}.</p>
    {#if !help.refresh_present}
      <p class="token-kind">{help.refresh_var} не задан — обновлять нечем.</p>
    {/if}
  {/if}
  {#if native && help?.refresh_present}
    <button class="secondary-button" type="button" disabled={refreshing}
      onclick={() => void renew()}>{refreshing ? 'Обновляю…' : 'Обновить токен'}</button>
    {#if tokenResult === 'ok'}
      <p role="status" class="token-ok">Токен обновлён.</p>
    {:else if tokenResult === 'fail'}
      <p role="status" class="token-fail">Не удалось обновить: нужен client_id зарегистрированного приложения. Повтори вход.</p>
    {/if}
  {/if}
  <h2 class="section-title">Официальный плеер</h2>
  <p>Сайт SoundCloud откроется в отдельном браузере. Вход и воспроизведение выполняются там, независимо от локальной очереди.</p>
  {#if native}
    <button class="secondary-button" type="button" disabled={opening}
      onclick={() => void openPlayer()}>Открыть официальный сайт</button>
  {:else}
    <a class="secondary-button" href="https://soundcloud.com/" target="_blank" rel="noopener noreferrer">Открыть официальный сайт</a>
  {/if}
  <p role="status">{message}</p>
</section>
