import { invoke, isTauri } from '@tauri-apps/api/core'
import fixtures from '../../fixtures/catalog.json'

export interface Track { id: string; title: string; creator_id: string; duration_ms: number }
export interface User { id: string; display_name: string }
export interface Playlist { id: string; title: string; owner_id: string; track_ids: string[] }
export interface Album { id: string; title: string; creator_id: string; track_ids: string[] }
export interface Catalog { tracks: Track[]; users: User[]; playlists: Playlist[]; albums: Album[] }
export type Hit =
  | { kind: 'track'; item: Track }
  | { kind: 'user'; item: User }
  | { kind: 'playlist'; item: Playlist }
  | { kind: 'album'; item: Album }

export type Repeat = 'off' | 'all' | 'one'
export interface Transport {
  state: 'stopped' | 'playing' | 'paused'
  current: number | null
  position_ms: number
  duration_ms: number
  volume: number
  repeat: Repeat
  shuffled: boolean
  play_order: number[]
}
export type Action =
  | { op: 'snapshot' | 'toggle' | 'next' | 'prev' }
  | { op: 'select'; index: number }
  | { op: 'play_collection'; indices: number[]; shuffled: boolean }
  | { op: 'seek'; position_ms: number }
  | { op: 'volume'; volume: number }
  | { op: 'shuffle'; enabled: boolean }
  | { op: 'repeat'; mode: Repeat }

export const native = isTauri()

export const initial: Transport = {
  state: 'stopped', current: null, position_ms: 0, duration_ms: 0,
  volume: 0.2, repeat: 'off', shuffled: false, play_order: [],
}

export async function browse(): Promise<Catalog> {
  return native ? invoke('preview_catalog', { action: { op: 'browse' } }) : fixtures
}

export async function search(query: string): Promise<Hit[]> {
  if (native) return invoke('preview_catalog', { action: { op: 'search', query } })
  const term = query.trim().toLowerCase()
  const match = (value: string) => term.length > 0 && value.toLowerCase().includes(term)
  return [
    ...fixtures.tracks.filter((item) => match(item.title)).map((item): Hit => ({ kind: 'track', item })),
    ...fixtures.users.filter((item) => match(item.display_name)).map((item): Hit => ({ kind: 'user', item })),
    ...fixtures.playlists.filter((item) => match(item.title)).map((item): Hit => ({ kind: 'playlist', item })),
    ...fixtures.albums.filter((item) => match(item.title)).map((item): Hit => ({ kind: 'album', item })),
  ]
}

const browser = { ...initial }
let lastStart = 0
const indices = () => fixtures.tracks.map((_, index) => index)
let collection = indices()
let order = [...collection]
const duration = 12_000

function select(index: number) {
  browser.current = index
  browser.duration_ms = duration
  browser.position_ms = 0
  browser.state = 'playing'
  lastStart = performance.now()
}

function neighbor(direction: number) {
  if (browser.current === null) return order[0]
  const adjacent = order.indexOf(browser.current) + direction
  return order[adjacent] ?? (browser.repeat === 'all'
    ? order[(adjacent + order.length) % order.length]
    : undefined)
}

function setOrder(shuffled: boolean, preserve: number | null = null) {
  browser.shuffled = shuffled
  order = [...collection]
  if (!shuffled) return
  let seed = 17n
  for (let tail = order.length - 1; tail > 0; tail--) {
    seed = BigInt.asUintN(64, seed * 6364136223846793005n + 1n)
    const swap = Number((seed >> 32n) % BigInt(tail + 1))
    ;[order[tail], order[swap]] = [order[swap], order[tail]]
  }
  if (preserve !== null) {
    const current = order.indexOf(preserve)
    if (current >= 0) {
      ;[order[0], order[current]] = [order[current], order[0]]
    }
  }
}

function updateBrowser(action: Action): Transport {
  const now = performance.now()
  if (browser.state === 'playing') {
    browser.position_ms = Math.min(duration, browser.position_ms + now - lastStart)
    lastStart = now
    if (browser.position_ms === duration && browser.current !== null) {
      const next = browser.repeat === 'one' ? browser.current : neighbor(1)
      if (next === undefined) browser.state = 'stopped'
      else select(next)
    }
  }

  switch (action.op) {
    case 'toggle':
      if (browser.state === 'playing') browser.state = 'paused'
      else if (browser.state === 'paused') {
        browser.state = 'playing'
        lastStart = now
      } else select(browser.current ?? order[0])
      break
    case 'select':
      if (!indices().includes(action.index)) throw new Error('Invalid fixture index')
      if (!collection.includes(action.index)) {
        collection = indices()
        setOrder(browser.shuffled)
      }
      select(action.index)
      break
    case 'play_collection':
      if (!action.indices.length || new Set(action.indices).size !== action.indices.length
        || action.indices.some((index) => !indices().includes(index))) {
        throw new Error('Invalid fixture collection')
      }
      collection = [...action.indices]
      setOrder(action.shuffled)
      select(order[0])
      break
    case 'next':
    case 'prev': {
      const next = neighbor(action.op === 'next' ? 1 : -1)
      if (next !== undefined) select(next)
      break
    }
    case 'seek': {
      if (browser.current !== null) browser.position_ms = Math.min(duration, action.position_ms)
      break
    }
    case 'volume': browser.volume = action.volume; break
    case 'repeat': browser.repeat = action.mode; break
    case 'shuffle':
      setOrder(action.enabled, browser.current)
      break
  }
  return { ...browser, play_order: order, position_ms: Math.floor(browser.position_ms) }
}

export async function transport(action: Action): Promise<Transport> {
  return native ? invoke('preview_transport', { action }) : updateBrowser(action)
}

export async function testSound(): Promise<void> {
  if (native) await invoke('preview_test_sound')
}

export interface SourceStatus { active: 'demo' | 'official'; official_available: boolean }

export async function catalogSource(source?: 'demo' | 'official'): Promise<SourceStatus> {
  if (native) {
    const action = source ? { op: 'select', source } : { op: 'read' }
    return invoke('preview_source', { action })
  }
  if (source === 'official') throw 'official_unavailable'
  return { active: 'demo', official_available: false }
}

export interface TokenHelp {
  token_var: string
  refresh_var: string
  token_kind: string
  refresh_present: boolean
}

export async function tokenHelp(): Promise<TokenHelp> {
  return invoke('token_help')
}

/// Refresh the stored session token. Resolves true when the token renewed.
export async function renewToken(): Promise<boolean> {
  if (!native) return false
  return invoke('renew_token')
}

export async function openOfficialSite(): Promise<void> {
  if (native) await invoke('open_official_site')
}

export async function sidebar(compact?: boolean): Promise<boolean> {
  if (native) {
    const action = compact === undefined ? { op: 'read' } : { op: 'sidebar', compact }
    const layout = await invoke<{ compact: boolean }>('preview_preferences', { action })
    return layout.compact
  }
  if (compact !== undefined) localStorage.setItem('sc-offline-sidebar', compact ? 'compact' : 'expanded')
  return localStorage.getItem('sc-offline-sidebar') === 'compact'
}
