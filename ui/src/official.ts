import { invoke } from '@tauri-apps/api/core'
import type { Catalog, Hit, ResolvedStream, Track, User } from './bridge'
import type { MusicSession } from './session'
import { playback } from './playback'

interface Song {
  id: string
  user: User
  title: string
  duration_ms: number
  artwork: string | null
  permalink: string | null
}
interface List {
  id: string
  user: User
  title: string
  tracks: Song[]
  album: boolean
  complete: boolean
  lazy?: boolean
}
interface Library {
  me: User
  likes: Song[]
  lists: List[]
  following: User[]
  feed: Song[]
  history: Song[]
  uploads: Song[]
  remembered: boolean
  imported: boolean
  more_likes?: boolean
}
interface Results { tracks: Song[]; users: User[]; lists: List[] }
export type AccountRequest =
  | { op: 'login' | 'resume' }
  | { op: 'import_oauth'; contents: string }
  | { op: 'use_oauth'; token: string }

function request<T>(action: object) {
  return invoke<T>('preview_source', { action })
}

export async function official(action: AccountRequest): Promise<MusicSession | undefined> {
  const library = await request<Library | null>(action)
  if (!library) return
  const accountId = library.me.id
  const catalog: Catalog = { tracks: [], users: [], playlists: [], albums: [] }
  const users = new Map<string, User>()
  const tracks = new Map<string, Track>()
  const lists = new Map<string, Hit>()
  const writable = new Set<string>()
  const lazyLists = new Set<string>()

  function person(user: User) {
    if (!users.has(user.id)) {
      users.set(user.id, user)
      catalog.users.push(user)
    }
    return user
  }

  function song(item: Song) {
    const known = tracks.get(item.id)
    if (known) return known
    const track = { id: item.id, title: item.title, creator_id: person(item.user).id,
      duration_ms: item.duration_ms, artwork: item.artwork ?? undefined, permalink: item.permalink ?? undefined }
    tracks.set(item.id, track)
    catalog.tracks.push(track)
    return track
  }

  const ids = (items: Song[]) => [...new Set(items.map((entry) => song(entry).id))]
  function addList(list: List): Hit {
    const known = lists.get(list.id)
    if (known) return known
    if (list.lazy) lazyLists.add(list.id)
    const common = { id: list.id, title: list.title, track_ids: ids(list.tracks) }
    const owner = person(list.user).id
    let hit: Hit
    if (list.album) {
      const item = { ...common, creator_id: owner }
      catalog.albums.push(item)
      hit = { kind: 'album', item }
    } else {
      const item = { ...common, owner_id: owner }
      catalog.playlists.push(item)
      if (list.complete && owner === accountId && item.track_ids.length === list.tracks.length) writable.add(item.id)
      hit = { kind: 'playlist', item }
    }
    lists.set(list.id, hit)
    return hit
  }

  const profileId = person(library.me).id
  const likes = ids(library.likes)
  ids(library.uploads)
  library.lists.forEach(addList)
  const following = library.following.map((entry) => person(entry).id)
  const feed = ids(library.feed)
  const history = ids(library.history)
  const player = playback(catalog.tracks, (id) => request<ResolvedStream>({ op: 'stream', id }))
  const session: MusicSession = {
    source: 'official', catalog, profileId, following, feed, likes, history,
    remembered: library.remembered, imported: library.imported,
    moreLikes: library.more_likes,
    libraryAlbums: catalog.albums.map((item) => item.id),
    libraryPlaylists: catalog.playlists.map((item) => item.id),
    canReorder: (id) => writable.has(id),
    async loadCollection(id) {
      if (!lazyLists.has(id)) return
      const result = await request<List>({ op: 'collection', id })
      if (result.id !== id) throw new Error('Unexpected collection')
      const existing = lists.get(id)
      if (existing?.kind === 'playlist') {
        const item = { ...existing.item, track_ids: ids(result.tracks) }
        catalog.playlists[catalog.playlists.indexOf(existing.item)] = item
        lists.set(id, { kind: 'playlist', item })
      } else if (existing?.kind === 'album') {
        const item = { ...existing.item, track_ids: ids(result.tracks) }
        catalog.albums[catalog.albums.indexOf(existing.item)] = item
        lists.set(id, { kind: 'album', item })
      }
      lazyLists.delete(id)
    },
    async loadMoreLikes() {
      const page = await request<{ tracks: Song[]; more: boolean }>({ op: 'more_likes' })
      session.likes = [...new Set([...session.likes, ...ids(page.tracks)])]
      session.moreLikes = page.more
    },
    transport: player.transport, dispose: player.dispose,
    async search(query) {
      const result = await request<Results>({ op: 'search', query })
      return [
        ...result.tracks.map((entry): Hit => ({ kind: 'track', item: song(entry) })),
        ...result.users.map((entry): Hit => ({ kind: 'user', item: person(entry) })),
        ...result.lists.map(addList),
      ]
    },
    async like(id, liked) {
      await request({ op: 'like', id, liked })
      session.likes = session.likes.filter((entry) => entry !== id)
      if (liked) session.likes.push(id)
    },
    async clearHistory() { session.history = [] },
    async reorder(id, after) {
      const playlist = catalog.playlists.find((item) => item.id === id)
      if (!playlist || !writable.has(id)) throw 'SoundCloud — этот плейлист нельзя редактировать.'
      await request({ op: 'reorder', id, before: playlist.track_ids, after })
      playlist.track_ids = [...after]
    },
  }
  return session
}
