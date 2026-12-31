import type { Action, Catalog, Hit, Transport } from './bridge'

export type Source = 'demo' | 'official'

// Indices in transport responses refer only to this session's catalog.
export interface MusicSession {
  source: Source
  catalog: Catalog
  profileId: string
  feed: string[]
  following: string[]
  remembered?: boolean
  imported?: boolean
  libraryPlaylists?: string[]
  libraryAlbums?: string[]
  dispose?(): void
  canReorder?(id: string): boolean
  loadCollection?(id: string): Promise<void>
  moreLikes?: boolean
  loadMoreLikes?(): Promise<void>
  likes: string[]
  history: string[]
  search(query: string): Promise<Hit[]>
  transport(action: Action): Promise<Transport>
  like(id: string, liked: boolean): Promise<void>
  clearHistory(): Promise<void>
  reorder(playlistId: string, trackIds: string[]): Promise<void>
}

type Providers = Partial<Record<Source, () => Promise<MusicSession>>>

export function checkTransport(session: MusicSession, status: Transport) {
  const valid = (index: number) => Number.isSafeInteger(index)
    && index >= 0 && index < session.catalog.tracks.length
  if ((status.current !== null && !valid(status.current)) || !status.play_order.every(valid)
    || new Set(status.play_order).size !== status.play_order.length) {
    throw new Error('Invalid playback index')
  }
  return status
}

// A successful sign-in alone must never re-label the current catalog.
export async function prepareSession(providers: Providers, source: Source) {
  const open = providers[source]
  if (!open) throw 'official_unavailable'
  const session = await open()
  if (session.source !== source) throw new Error('Source mismatch')
  const { tracks, users, playlists, albums } = session.catalog
  const ids = new Set(tracks.map((track) => track.id))
  const people = new Set(users.map((user) => user.id))
  const known = (id: string) => ids.has(id)
  if (ids.size !== tracks.length || people.size !== users.length
    || !people.has(session.profileId) || !session.following.every((id) => people.has(id))
    || !session.likes.every(known) || !session.history.every(known) || !session.feed.every(known)
    || ![...playlists, ...albums].every((item) => item.track_ids.every(known))) {
    throw new Error('Inconsistent library')
  }
  const status = checkTransport(session, await session.transport({ op: 'snapshot' }))
  return { session, status }
}
