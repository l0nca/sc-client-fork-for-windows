import { invoke, isTauri } from '@tauri-apps/api/core'
import fixtures from '../../fixtures/catalog.json'
import { prepareSession } from './session'
import type { MusicSession, Source } from './session'
import type { AccountRequest } from './official'

export interface Track {
  id: string
  title: string
  creator_id: string
  duration_ms: number
  artwork?: string
  permalink?: string
}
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
export type StreamQuality = 'standard' | 'high'
export interface AudioFormat {
  codec: 'aac' | 'mp3' | null
  bitrate_kbps: number | null
  high_quality: boolean
}
export interface ResolvedStream { url: string; format: AudioFormat }
export interface Transport {
  state: 'stopped' | 'playing' | 'paused'
  current: number | null
  position_ms: number
  duration_ms: number
  volume: number
  repeat: Repeat
  shuffled: boolean
  play_order: number[]
  audio_format?: AudioFormat
}
export type Action =
  | { op: 'snapshot' | 'toggle' | 'next' | 'prev' }
  | { op: 'select'; index: number }
  | { op: 'play_collection'; indices: number[]; shuffled: boolean }
  | { op: 'edit_queue'; indices: number[] }
  | { op: 'seek'; position_ms: number }
  | { op: 'volume'; volume: number }
  | { op: 'shuffle'; enabled: boolean }
  | { op: 'repeat'; mode: Repeat }

export const native = isTauri()

export const initial: Transport = {
  state: 'stopped', current: null, position_ms: 0, duration_ms: 0,
  volume: 0.2, repeat: 'off', shuffled: false, play_order: [],
}

async function browse(): Promise<Catalog> {
  return native ? invoke('preview_catalog', { action: { op: 'browse' } }) : fixtures
}

async function search(query: string): Promise<Hit[]> {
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
    case 'edit_queue':
    case 'play_collection':
      if (!action.indices.length || new Set(action.indices).size !== action.indices.length
        || action.indices.some((index) => !indices().includes(index))) {
        throw new Error('Invalid fixture collection')
      }
      if (action.op === 'edit_queue') {
        if (browser.current !== null && !action.indices.includes(browser.current)) {
          throw new Error('Current track must stay in the queue')
        }
        collection = [...action.indices]
        setOrder(false)
        break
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

async function transport(action: Action): Promise<Transport> {
  return native ? invoke('preview_transport', { action }) : updateBrowser(action)
}

export async function testSound(): Promise<void> {
  if (native) await invoke('preview_test_sound')
}

async function demo(): Promise<MusicSession> {
  const catalog = structuredClone(await browse())
  const local: MusicSession = {
    source: 'demo', catalog, profileId: 'fixture-user-01',
    feed: catalog.tracks.map((track) => track.id).reverse(),
    following: catalog.users.map((user) => user.id),
    likes: ['fixture-track-01'], history: [], search, transport,
    async like(id, liked) {
      if (!catalog.tracks.some((track) => track.id === id)) throw new Error('Unknown track')
      local.likes = local.likes.filter((entry) => entry !== id)
      if (liked) local.likes.push(id)
    },
    async clearHistory() { local.history = [] },
    async reorder(playlistId, ids) {
      const playlist = catalog.playlists.find((item) => item.id === playlistId)
      const unique = new Set(ids)
      if (!playlist || playlist.track_ids.length !== ids.length || unique.size !== ids.length
        || !playlist.track_ids.every((id) => unique.has(id))) throw new Error('Invalid playlist order')
      playlist.track_ids = [...ids]
    },
  }
  return local
}

export function connect(source: Source) {
  return prepareSession({ demo }, source)
}

export async function connectOfficial(action: AccountRequest) {
  const session = await (await import('./official')).official(action)
  if (!session) return
  try {
    const prepared = await prepareSession({ official: async () => session }, 'official')
    const result = await invoke<{ active: Source }>('preview_source', { action: { op: 'select', source: 'official' } })
    if (result.active !== 'official') throw new Error('Unexpected catalog source')
    return prepared
  } catch (reason) {
    session.dispose?.()
    throw reason
  }
}

export async function hasRegistration(): Promise<boolean> {
  return native && invoke<boolean>('preview_source', { action: { op: 'read_registration' } })
}

export async function saveRegistration(clientId: string, clientSecret: string): Promise<void> {
  if (native) await invoke('preview_source', {
    action: { op: 'save_registration', client_id: clientId, client_secret: clientSecret },
  })
}

export function cancelOfficialLogin(): Promise<boolean> {
  return invoke('preview_source', { action: { op: 'cancel_login' } })
}

export async function disconnectOfficial(): Promise<void> {
  await invoke('preview_source', { action: { op: 'disconnect' } })
}

export async function openSoundCloudPage(url: string): Promise<void> {
  if (native) await invoke('preview_source', { action: { op: 'open_permalink', url } })
}

type PreferenceAction =
  | { op: 'read' }
  | { op: 'sidebar'; compact: boolean }
  | { op: 'quality'; quality: StreamQuality }
export interface PlayerPreferences { compact: boolean; stream_quality: StreamQuality }

export async function preferences(action: PreferenceAction = { op: 'read' }): Promise<PlayerPreferences> {
  if (native) {
    return invoke<PlayerPreferences>('preview_preferences', { action })
  }
  if (action.op === 'sidebar') {
    localStorage.setItem('sc-offline-sidebar', action.compact ? 'compact' : 'expanded')
  } else if (action.op === 'quality') {
    localStorage.setItem('sc-stream-quality', action.quality)
  }
  return {
    compact: localStorage.getItem('sc-offline-sidebar') === 'compact',
    stream_quality: localStorage.getItem('sc-stream-quality') === 'high' ? 'high' : 'standard',
  }
}
