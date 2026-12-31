import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { after, before, test } from 'node:test'
import { chromium } from 'playwright-core'
import { preview } from 'vite'

let browser
let server
let base
const source = process.env.SC_PREVIEW_BROWSER ?? [
  join(process.env['ProgramFiles(x86)'] ?? '', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
  join(process.env.ProgramFiles ?? '', 'Google', 'Chrome', 'Application', 'chrome.exe'),
].find(existsSync)

before(async () => {
  assert.ok(source, 'Set SC_PREVIEW_BROWSER to an installed Chrome or Edge executable')
  server = await preview({ preview: { host: '127.0.0.1', port: 0 } })
  const address = server.httpServer.address()
  base = 'http://127.0.0.1:' + address.port
  browser = await chromium.launch({ executablePath: source })
})

after(async () => {
  await browser?.close()
  if (server) await new Promise((resolve) => server.httpServer.close(resolve))
})

async function pageFor(t, nativeFixture, hls = false, onboarding = {}) {
  const page = await browser.newPage({ viewport: { width: 1060, height: 710 } })
  const errors = []
  const remote = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.route('**/*', (route) => {
    const url = new URL(route.request().url())
    if (url.origin === base) {
      const name = url.pathname.split('/').at(-1)
      if (hls && (name === 'silence.m3u8' || name === 'silence0.ts')) {
        return route.fulfill({
          path: fileURLToPath(new URL('./fixtures/hls/' + name, import.meta.url)),
          contentType: name.endsWith('.m3u8') ? 'application/vnd.apple.mpegurl' : 'video/mp2t',
        })
      }
      return route.continue()
    }
    remote.push(route.request().url())
    return route.abort()
  })
  t.after(async () => {
    await page.close()
    assert.deepEqual(errors, [])
    assert.deepEqual(remote, [])
  })
  if (nativeFixture) await page.addInitScript(nativeFixture, { hls, ...onboarding })
  await page.goto(base)
  if (!nativeFixture) await page.getByRole('link', { name: 'Paper Circuit' }).waitFor()
  return page
}

function mockDesktop({ hls, configured = true, resume = false, expired = false, waitForCancel = false }) {
  const me = { id: 'soundcloud:users:1', display_name: 'Local Listener' }
  const guest = { id: 'soundcloud:users:2', display_name: 'Guest Artist' }
  const song = (n, title) => ({
    id: 'soundcloud:tracks:' + n, title, user: guest, artwork: null, duration_ms: 120000,
    permalink: 'https://soundcloud.com/fixture/track-' + n,
  })
  const first = song(1, 'Original')
  const second = song(2, 'Remix')
  const hidden = song(3, 'Guest Recording')
  const own = {
    id: 'soundcloud:playlists:1', user: me, title: 'Private List', tracks: [first, second],
    album: false, complete: true,
  }
  const partial = { ...own, id: 'soundcloud:playlists:3', title: 'Partial List', complete: false }
  const external = {
    ...own, id: 'soundcloud:playlists:2', user: guest, title: 'Guest List', tracks: [hidden, first],
  }
  const library = {
    me, likes: [first], lists: [own, partial], following: [guest], feed: [second],
    history: [], uploads: [], remembered: true,
  }
  let cancelLogin
  window.isTauri = true
  window.requests = []
  window.__TAURI_INTERNALS__ = {
    async invoke(command, { action } = {}) {
      if (command === 'preview_preferences') {
        if (action.op === 'quality') localStorage.setItem('test-stream-quality', action.quality)
        if (action.op === 'sidebar') localStorage.setItem('test-compact', String(action.compact))
        return {
          compact: localStorage.getItem('test-compact') === 'true',
          stream_quality: localStorage.getItem('test-stream-quality') ?? 'standard',
        }
      }
      if (command !== 'preview_source') throw new Error('Unexpected desktop command ' + command)
      const credentialAction = ['save_registration', 'import_oauth', 'use_oauth'].includes(action.op)
      window.requests.push(credentialAction ? { op: action.op } : structuredClone(action))
      switch (action.op) {
        case 'read': return { active: 'demo', official_available: true }
        case 'read_registration': return configured
        case 'save_registration':
          if (action.client_id !== 'example-app' || action.client_secret !== 'example-secret') {
            throw new Error('Unexpected sample credentials')
          }
          configured = true
          return null
        case 'resume':
          if (expired) throw 'oauth_session_expired'
          return resume ? structuredClone(library) : null
        case 'login':
          if (waitForCancel) {
            waitForCancel = false
            return new Promise((_, reject) => {
              cancelLogin = () => reject('oauth_login_cancelled')
            })
          }
          return structuredClone(library)
        case 'cancel_login':
          if (!cancelLogin) return false
          cancelLogin()
          cancelLogin = undefined
          return true
        case 'import_oauth':
          if (action.contents !== 'oauth_token=fixture-token\noauth_refresh_token=fixture-refresh') {
            throw 'SoundCloud — API отклонил токен из файла (403).'
          }
          return structuredClone({ ...library, imported: true })
        case 'use_oauth':
          assertToken(action.token)
          return structuredClone({ ...library, imported: true, more_likes: true,
            lists: [{ ...own, tracks: [], lazy: true, complete: false }] })
        case 'more_likes': return structuredClone({ tracks: [hidden], more: false })
        case 'collection': return structuredClone({ ...own, complete: false })
        case 'disconnect': return { active: 'demo', official_available: false }
        case 'select': return { active: action.source, official_available: true }
        case 'search': return structuredClone({ tracks: [hidden], users: [guest], lists: [external] })
        case 'like':
        case 'open_permalink':
        case 'reorder': return null
        case 'stream': {
          if (hls) {
            const high = localStorage.getItem('test-stream-quality') === 'high' && action.id === second.id
            return {
              url: location.origin + '/_test_audio/silence.m3u8',
              format: { codec: 'aac', bitrate_kbps: high ? 256 : 160, high_quality: high },
            }
          }
          throw 'SoundCloud — воспроизведение этого трека недоступно.'
        }
        default: throw new Error('Unexpected source action ' + action.op)
      }
    },
  }
  function assertToken(token) {
    if (token !== 'fixture-token') throw new Error('Unexpected sample token')
  }
}

test('desktop API session links the library, search, likes, playlists and unavailable playback', async (t) => {
  const page = await pageFor(t, mockDesktop)
  const link = (name) => page.getByRole('link', { name, exact: true })
  const main = page.getByRole('main')
  const button = (name) => main.getByRole('button', { name, exact: true })
  await page.getByRole('button', { name: 'Войти в SoundCloud', exact: true }).click()
  await page.waitForURL('**/#/library/overview')
  await link('Original').waitFor()
  assert.equal(await page.getByText('Paper Circuit').count(), 0)
  await link('Playlists').click()
  await link('Private List').click()
  await button('Поднять Remix').click()
  await main.locator('.tracks li:first-child').getByText('Remix').waitFor()

  await link('Поиск').click()
  await page.getByRole('searchbox').fill('guest')
  await link('Guest List').click()
  await main.getByText(/Только владелец/).waitFor()
  assert.equal(await button('Опустить Guest Recording').count(), 0)
  await link('Guest Recording').click()
  await main.getByRole('heading', { name: 'Guest Recording' }).waitFor()
  await button('Открыть трек на SoundCloud').click()
  await button('Лайк Guest Recording').click()
  await button('Воспроизвести Guest Recording').click()
  await main.getByRole('alert').filter({ hasText: /воспроизведение этого трека недоступно/ }).waitFor()
  await page.getByRole('contentinfo').getByText('Guest Recording').waitFor()
  await page.getByRole('contentinfo').getByText('остановлено').waitFor()
  await link('Library').click()
  await link('Likes').click()
  await main.getByRole('link', { name: 'Guest Recording' }).waitFor()
  await link('Original').waitFor()
  await link('Playlists').click()
  await link('Private List').waitFor()
  assert.equal(await link('Guest List').count(), 0)
  await link('Partial List').click()
  await main.getByText(/Порядок треков в этом плейлисте изменить нельзя/).waitFor()
  assert.equal(await button('Поднять Remix').count(), 0)

  const requests = await page.evaluate(() => window.requests)
  assert.ok(requests.some((action) => action.op === 'select' && action.source === 'official'))
  assert.ok(requests.some((action) => action.op === 'search' && action.query === 'guest'))
  assert.ok(requests.some((action) => action.op === 'like' && action.id === 'soundcloud:tracks:3' && action.liked))
  assert.ok(requests.some((action) => action.op === 'stream' && action.id === 'soundcloud:tracks:3'))
  assert.ok(requests.some((action) => action.op === 'open_permalink' && action.url === 'https://soundcloud.com/fixture/track-3'))
  assert.deepEqual(requests.find((action) => action.op === 'reorder'), {
    op: 'reorder', id: 'soundcloud:playlists:1',
    before: ['soundcloud:tracks:1', 'soundcloud:tracks:2'],
    after: ['soundcloud:tracks:2', 'soundcloud:tracks:1'],
  })
})

test('the desktop player advances on a local HLS stream and keeps its queue across routes', async (t) => {
  const page = await pageFor(t, mockDesktop, true, { configured: false })
  const player = page.getByRole('contentinfo')
  const position = player.getByRole('slider', { name: 'Позиция' })
  await page.getByRole('link', { name: 'Вход из файла', exact: true }).click()
  const pick = page.getByRole('button', { name: 'Импортировать oauth.env' })
  const choose = async (contents) => {
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), pick.click()])
    await chooser.setFiles({ name: 'oauth.env', mimeType: 'text/plain', buffer: Buffer.from(contents) })
  }
  await choose('oauth_token=rejected-sample')
  await page.getByText('SoundCloud — API отклонил токен из файла (403).', { exact: true }).waitFor()
  assert.equal(await player.getByRole('button', { name: 'Воспроизвести', exact: true }).isDisabled(), true)
  await choose('oauth_token=fixture-token\noauth_refresh_token=fixture-refresh')
  await page.getByRole('button', { name: 'Воспроизвести Original' }).click()
  await player.getByRole('button', { name: 'Пауза', exact: true }).waitFor()
  await player.getByText('AAC 160 кбит/с', { exact: true }).waitFor()
  await page.waitForFunction(() => document.querySelector('[aria-label="Позиция"]').valueAsNumber >= 250)
  await player.getByRole('button', { name: 'Пауза', exact: true }).click()
  await player.getByText('пауза', { exact: true }).waitFor()
  await position.fill('3500')
  await page.waitForFunction(() => document.querySelector('[aria-label="Позиция"]').valueAsNumber === 3500)
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  const quality = page.getByRole('combobox', { name: 'Качество звука' })
  await quality.selectOption('high')
  await page.waitForFunction(() => localStorage.getItem('test-stream-quality') === 'high')
  assert.equal(await position.inputValue(), '3500')
  await player.getByText('AAC 160 кбит/с', { exact: true }).waitFor()
  await page.getByRole('link', { name: 'Feed', exact: true }).click()
  await player.getByText('Original', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Следующий' }).click()
  await player.getByText('Remix', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Пауза', exact: true }).waitFor()
  await player.getByText('AAC 256 кбит/с', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Предыдущий', exact: true }).click()
  await player.getByText('AAC 160 кбит/с', { exact: true }).waitFor()
  const streamed = await page.evaluate(() => window.requests.filter((entry) => entry.op === 'stream').map((entry) => entry.id))
  assert.deepEqual(streamed, ['soundcloud:tracks:1', 'soundcloud:tracks:2', 'soundcloud:tracks:1'])
  assert.equal(await page.evaluate(() => window.requests.some((entry) => entry.op === 'login')), false)
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  await page.reload()
  await page.waitForFunction(() => document.querySelector('.quality-setting select')?.value === 'high')
})

test('an expired saved OAuth session leads directly to renewal without losing access to quality settings', async (t) => {
  const page = await pageFor(t, mockDesktop, false, { configured: false, expired: true })
  await page.getByRole('alert').getByText(/Сеанс SoundCloud закончился/).waitFor()
  await page.getByRole('link', { name: 'Обновить OAuth', exact: true }).click()
  await page.getByRole('heading', { name: 'Настройки', exact: true }).waitFor()
  await page.getByRole('button', { name: 'Открыть вход SoundCloud', exact: true }).waitFor()
  await page.getByLabel('OAuth-токен', { exact: true }).fill('fixture-token')
  await page.getByRole('combobox', { name: 'Качество звука' }).selectOption('high')
  await page.getByRole('button', { name: 'Войти по OAuth' }).click()
  await page.getByRole('link', { name: 'Original', exact: true }).waitFor()
  assert.equal(await page.getByRole('link', { name: 'Обновить OAuth', exact: true }).count(), 0)
})

test('Windows starts in the main player and connects from its own settings', async (t) => {
  const page = await pageFor(t, mockDesktop, false, { configured: false })
  const player = page.getByRole('contentinfo')
  await page.getByRole('heading', { name: 'Главная', exact: true }).waitFor()
  assert.equal(await player.getByRole('button', { name: 'Воспроизвести', exact: true }).isDisabled(), true)
  assert.equal(await page.getByText('Paper Circuit').count(), 0)
  await page.getByRole('button', { name: 'Войти в SoundCloud', exact: true }).click()
  await page.getByRole('heading', { name: 'Настройки', exact: true }).waitFor()
  await page.getByRole('button', { name: 'Настроить ключи приложения', exact: true }).click()
  await page.getByLabel('Client ID', { exact: true }).fill('example-app')
  await page.getByLabel('Client Secret', { exact: true }).fill('example-secret')
  await page.getByRole('button', { name: 'Сохранить и войти' }).click()
  await page.getByRole('link', { name: 'Original', exact: true }).waitFor()
  assert.equal(await page.locator('iframe').count(), 0)
  const actions = await page.evaluate(() => window.requests.map((request) => request.op))
  assert.deepEqual(actions.slice(-3), ['save_registration', 'login', 'select'])
})

test('browser login can be cancelled and retried from Settings', async (t) => {
  const page = await pageFor(t, mockDesktop, false, { waitForCancel: true })
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  const login = page.getByRole('button', { name: 'Войти в SoundCloud', exact: true })
  const cancel = page.getByRole('button', { name: 'Отменить вход', exact: true })
  await login.click()
  await page.waitForFunction(() => window.requests.some((request) => request.op === 'login'))
  await cancel.click()
  await cancel.waitFor({ state: 'hidden' })
  assert.equal(await page.getByRole('alert').count(), 0)
  await page.getByRole('button', { name: 'Проверить вход на сайте', exact: true }).click()
  assert.ok(await page.evaluate(() => window.requests.some(
    (request) => request.op === 'open_permalink' && request.url === 'https://soundcloud.com/login',
  )))
  await login.click()
  await page.getByRole('link', { name: 'Original', exact: true }).waitFor()
})

test('one OAuth field connects without application keys', async (t) => {
  const page = await pageFor(t, mockDesktop, false, { configured: false })
  await page.getByRole('button', { name: 'Войти в SoundCloud', exact: true }).click()
  await page.getByLabel('OAuth-токен', { exact: true }).fill('fixture-token')
  assert.equal(await page.getByLabel('Client ID', { exact: true }).isVisible(), false)
  await page.getByRole('button', { name: 'Войти по OAuth' }).click()
  await page.getByRole('link', { name: 'Original', exact: true }).waitFor()
  const actions = await page.evaluate(() => window.requests)
  assert.deepEqual(actions.slice(-3), [{ op: 'use_oauth' }, { op: 'select', source: 'official' }, { op: 'read_registration' }])
  await page.getByRole('link', { name: 'Likes', exact: true }).click()
  await page.getByRole('button', { name: 'Загрузить ещё лайки' }).click()
  await page.getByRole('link', { name: 'Guest Recording', exact: true }).waitFor()
  await page.getByRole('link', { name: 'Playlists', exact: true }).click()
  await page.getByRole('link', { name: 'Private List', exact: true }).click()
  await page.getByRole('button', { name: 'Воспроизвести Remix', exact: true }).waitFor()
})

test('a saved account opens the player without a second login and can disconnect', async (t) => {
  const page = await pageFor(t, mockDesktop, false, { configured: false, resume: true })
  await page.getByRole('link', { name: 'Original', exact: true }).waitFor()
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  await page.getByText('Local Listener', { exact: true }).last().waitFor()
  await page.getByRole('button', { name: 'Отключить аккаунт' }).click()
  await page.getByRole('button', { name: 'Импортировать oauth.env', exact: true }).waitFor()
  const actions = await page.evaluate(() => window.requests.map((request) => request.op))
  assert.deepEqual(actions, ['read_registration', 'resume', 'select', 'disconnect'])
})

test('catalog, navigation, sidebar persistence and compact window layout', async (t) => {
  const page = await pageFor(t)
  assert.equal((await page.locator('.sidebar').boundingBox()).width, 220)
  assert.equal((await page.locator('.player').boundingBox()).height, 90)
  await page.getByRole('link', { name: 'Feed', exact: true }).click()
  await page.getByRole('heading', { name: 'Лента' }).waitFor()
  await page.getByRole('link', { name: 'Library', exact: true }).click()
  for (const tab of ['Likes', 'Playlists', 'Albums', 'Stations', 'Following', 'History', 'Overview']) {
    const link = page.getByRole('link', { name: tab, exact: true })
    await link.click()
    await page.waitForFunction((name) => document.querySelector('.tabs [aria-current]')?.textContent === name, tab)
  }
  await page.getByRole('link', { name: 'Playlists', exact: true }).click()
  await page.getByRole('link', { name: 'Fixture Assortment' }).click()
  await page.getByRole('heading', { name: 'Fixture Assortment' }).waitFor()

  await page.getByRole('link', { name: 'Поиск', exact: true }).click()
  await page.getByRole('searchbox').fill('ЭХО')
  await page.getByRole('link', { name: /Quiet Grid/ }).waitFor()
  assert.equal(await page.locator('main .tracks').count(), 1)
  await page.getByRole('link', { name: /Quiet Grid/ }).click()
  await page.getByRole('heading', { name: /Quiet Grid/ }).waitFor()
  await page.getByRole('link', { name: 'Профиль', exact: true }).click()
  await page.getByRole('heading', { name: 'Fixture Author A' }).waitFor()
  await page.getByRole('button', { name: 'Свернуть панель' }).click()
  await page.reload()
  await page.getByRole('button', { name: 'Развернуть панель' }).waitFor()
  assert.equal((await page.locator('.sidebar').boundingBox()).width, 64)

  await page.setViewportSize({ width: 660, height: 500 })
  assert.equal(await page.locator('body').evaluate((body) => body.scrollWidth), 660)
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  assert.equal(await page.getByRole('button', { name: 'Воспроизвести тестовый сигнал' }).isDisabled(), true)
  await page.getByRole('link', { name: 'Сообщения', exact: true }).click()
  await page.getByRole('heading', { name: 'Сообщения' }).waitFor()
})

test('silent transport, seek, volume, repeat, shuffle and history', async (t) => {
  const page = await pageFor(t)
  const player = page.getByRole('contentinfo')
  await page.getByRole('button', { name: 'Воспроизвести Window Test' }).click()
  await player.getByRole('button', { name: 'Пауза' }).click()
  await player.getByText('Демо · пауза').waitFor()
  const seek = player.getByRole('slider', { name: 'Позиция' })
  await seek.fill('6000')
  await player.getByText('0:06', { exact: true }).waitFor()
  const volume = player.getByRole('slider', { name: 'Громкость демо-плеера' })
  await volume.fill('0.55')
  assert.equal(await volume.inputValue(), '0.55')
  await player.getByRole('button', { name: 'Воспроизвести' }).click()
  await player.getByRole('button', { name: 'Предыдущий' }).click()
  await player.getByText('Paper Circuit', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Следующий' }).click()
  await player.getByText('Window Test', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Перемешать' }).click()
  await page.waitForFunction(() => document.querySelector('.transport [aria-pressed="true"]') !== null)
  await player.getByRole('button', { name: 'Повтор: Выкл.' }).click()
  await player.getByRole('button', { name: 'Повтор: Вся очередь' }).click()
  await player.getByRole('button', { name: 'Повтор: Один трек' }).waitFor()
  await player.getByRole('button', { name: 'Очередь' }).click()
  await page.getByRole('complementary', { name: 'Очередь' }).getByRole('button', { name: /^Quiet Grid/ }).click()
  await player.getByText(/Quiet Grid/).waitFor()
  await page.getByRole('button', { name: 'Закрыть очередь' }).click()
  await page.getByRole('link', { name: 'Library', exact: true }).click()
  await page.getByRole('link', { name: 'History', exact: true }).click()
  await page.locator('main').getByRole('link', { name: /Quiet Grid/ }).waitFor()
})

test('the browser fixture keeps the demo available', async (t) => {
  const page = await pageFor(t)
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  await page.getByRole('region', { name: 'Аккаунт SoundCloud' }).getByText(/доступно в приложении Windows/).waitFor()
  await page.getByRole('link', { name: 'Home', exact: true }).click()
  await page.getByRole('link', { name: 'Paper Circuit' }).waitFor()
})

test('settings preserve playback progress, likes and queue', async (t) => {
  const page = await pageFor(t)
  const player = page.getByRole('contentinfo')
  const main = page.getByRole('main')
  await main.getByRole('button', { name: 'Лайк Window Test' }).click()
  await main.getByRole('button', { name: 'Воспроизвести Window Test' }).click()
  await page.getByRole('link', { name: 'Настройки' }).click()
  await player.getByRole('button', { name: 'Пауза' }).click()
  const seek = player.getByRole('slider', { name: 'Позиция' })
  await seek.fill('3750')
  assert.equal(await seek.inputValue(), '3750')
  await player.getByText('Window Test').waitFor()
  await page.getByRole('link', { name: 'Library' }).click()
  await page.getByRole('link', { name: 'Likes' }).click()
  const like = main.getByRole('button', { name: 'Лайк Window Test' })
  assert.equal(await like.getAttribute('aria-pressed'), 'true')
  await like.click()
  await like.waitFor({ state: 'detached' })
  await player.getByRole('button', { name: 'Следующий' }).click()
  await player.getByText(/Quiet Grid/).waitFor()
})

test('editing the queue preserves the current track, position and pause across screens', async (t) => {
  const page = await pageFor(t)
  const player = page.getByRole('contentinfo')
  const queue = page.getByRole('complementary', { name: 'Очередь' })
  const titles = queue.locator('.queue-title')
  const toggle = player.getByRole('button', { name: 'Очередь' })
  await page.getByRole('button', { name: 'Воспроизвести Paper Circuit' }).click()
  await player.getByRole('button', { name: 'Пауза' }).click()
  const seek = player.getByRole('slider', { name: 'Позиция' })
  await seek.fill('4500')
  const shuffle = player.getByRole('button', { name: 'Перемешать' })
  await shuffle.click()
  await toggle.click()
  assert.equal(await queue.getByRole('button', { name: 'Убрать из очереди Paper Circuit' }).isDisabled(), true)
  await queue.getByRole('button', { name: 'Убрать из очереди Window Test' }).click()
  assert.equal(await shuffle.getAttribute('aria-pressed'), 'false')
  await queue.getByRole('button', { name: /Убрать из очереди Quiet Grid/ }).click()
  assert.deepEqual(await titles.allTextContents(), ['Paper Circuit'])
  await toggle.click()
  await page.getByRole('link', { name: 'Поиск' }).click()
  await page.getByRole('searchbox').fill('эхо')
  await page.getByRole('button', { name: /Добавить в очередь Quiet Grid/ }).click()
  await page.getByRole('link', { name: 'Feed' }).click()
  await page.getByRole('button', { name: 'Добавить в очередь Window Test' }).click()
  await toggle.click()
  await queue.getByRole('button', { name: 'Выше в очереди Window Test' }).click()
  assert.deepEqual(await titles.allTextContents(), ['Paper Circuit', 'Window Test', 'Quiet Grid · Эхо'])
  await queue.getByRole('button', { name: 'Ниже в очереди Paper Circuit' }).click()
  assert.deepEqual(await titles.allTextContents(), ['Window Test', 'Paper Circuit', 'Quiet Grid · Эхо'])
  await player.getByText('Демо · пауза').waitFor()
  assert.equal(await seek.inputValue(), '4500')
  assert.equal(await queue.locator('[aria-current]').textContent(), 'Paper Circuit')
  await player.getByRole('button', { name: 'Следующий' }).click()
  await player.getByText(/Quiet Grid/).waitFor()
})

test('entity filters, collection transport and local library mutations', async (t) => {
  const page = await pageFor(t)
  await page.getByRole('link', { name: 'Поиск', exact: true }).click()
  const search = page.getByRole('searchbox')
  const filters = page.getByRole('combobox', { name: 'Тип результата' })
  await search.fill('fixture')
  await filters.selectOption('user')
  await page.getByRole('main').getByRole('link', { name: 'Fixture Author A' }).waitFor()
  assert.equal(await page.getByRole('main').getByRole('link', { name: 'Fixture Assortment' }).count(), 0)
  await filters.selectOption('playlist')
  await page.getByRole('link', { name: 'Fixture Assortment' }).click()
  const main = page.getByRole('main')
  const rows = main.locator('.tracks li')
  assert.match(await rows.first().innerText(), /Window Test/)
  await main.getByRole('button', { name: 'Поднять Paper Circuit' }).click()
  assert.match(await rows.first().innerText(), /Paper Circuit/)
  await rows.first().dragTo(rows.last())
  assert.match(await rows.first().innerText(), /Window Test/)

  await main.getByRole('button', { name: 'Воспроизвести плейлист' }).click()
  const player = page.getByRole('contentinfo')
  await player.getByText('Window Test', { exact: true }).waitFor()
  await player.getByRole('button', { name: 'Следующий' }).click()
  await player.getByText('Paper Circuit', { exact: true }).waitFor()
  await main.getByRole('button', { name: 'Перемешать плейлист' }).click()
  await page.waitForFunction(() => document.querySelector('.transport [aria-pressed="true"]') !== null)
  await player.getByRole('button', { name: 'Очередь' }).click()
  assert.equal(await page.getByRole('complementary', { name: 'Очередь' }).locator('li').count(), 2)
  await page.getByRole('button', { name: 'Закрыть очередь' }).click()

  await main.getByRole('button', { name: 'Лайк Window Test' }).click()
  await page.getByRole('link', { name: 'Library', exact: true }).click()
  await page.getByRole('link', { name: 'Likes', exact: true }).click()
  await main.getByRole('link', { name: 'Window Test' }).waitFor()
  await page.getByRole('link', { name: 'History', exact: true }).click()
  await main.getByRole('button', { name: 'Очистить историю' }).click()
  await main.getByText('Здесь пока нет записей.').waitFor()
  const seek = player.getByRole('slider', { name: 'Позиция' })
  const before = Number(await seek.inputValue())
  await page.waitForFunction((previous) => Number(document.querySelector('.progress input')?.value) > previous, before)
  assert.equal(await main.locator('.tracks li').count(), 0)
  await player.getByRole('button', { name: 'Пауза' }).click()
  await page.getByRole('link', { name: 'Поиск', exact: true }).click()
  await filters.selectOption('album')
  await search.fill('signal')
  await main.getByRole('link', { name: 'Signal Study' }).click()
  await main.getByRole('heading', { name: 'Signal Study' }).waitFor()
  assert.equal(await rows.count(), 2)
})
