import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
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

async function pageFor(t) {
  const page = await browser.newPage({ viewport: { width: 1060, height: 710 } })
  const errors = []
  const remote = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.route('**/*', (route) => {
    if (route.request().url().startsWith(base + '/')) return route.continue()
    remote.push(route.request().url())
    return route.abort()
  })
  t.after(async () => {
    await page.close()
    assert.deepEqual(errors, [])
    assert.deepEqual(remote, [])
  })
  await page.goto(base)
  await page.getByRole('link', { name: 'Paper Circuit' }).waitFor()
  return page
}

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
  await page.getByRole('complementary', { name: 'Очередь' }).getByRole('button', { name: /Quiet Grid/ }).click()
  await player.getByText(/Quiet Grid/).waitFor()
  await page.getByRole('button', { name: 'Закрыть очередь' }).click()
  await page.getByRole('link', { name: 'Library', exact: true }).click()
  await page.getByRole('link', { name: 'History', exact: true }).click()
  await page.locator('main').getByRole('link', { name: /Quiet Grid/ }).waitFor()
})

test('official source stays blocked and the demo remains active', async (t) => {
  const page = await pageFor(t)
  await page.getByRole('link', { name: 'Настройки', exact: true }).click()
  const sources = page.getByRole('region', { name: 'Источники' })
  await sources.getByRole('button', { name: 'Официальный каталог', exact: true }).click()
  await sources.getByRole('status').filter({ hasText: 'Источник остался' }).waitFor()
  assert.equal(await sources.getByRole('button', { name: 'Демо', exact: true }).getAttribute('aria-pressed'), 'true')
  assert.equal(await sources.getByRole('link', { name: 'Открыть официальный сайт' }).getAttribute('href'), 'https://soundcloud.com/')
  await page.getByRole('link', { name: 'Home', exact: true }).click()
  await page.getByRole('link', { name: 'Paper Circuit' }).waitFor()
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
