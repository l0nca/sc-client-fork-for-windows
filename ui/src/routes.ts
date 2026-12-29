export const tabs = ['Overview', 'Likes', 'Playlists', 'Albums', 'Stations', 'Following', 'History'] as const
export type Tab = typeof tabs[number]
export type Route =
  | { kind: 'home' | 'feed' | 'search' | 'settings' | 'messages' | 'notifications' | 'missing' }
  | { kind: 'library'; tab: Tab }
  | { kind: 'track' | 'playlist' | 'album' | 'profile'; id: string }

export function readRoute(hash: string): Route {
  const path = hash.replace(/^#/, '')
  if (!path || path === '/home') return { kind: 'home' }
  if (path === '/library') return { kind: 'library', tab: 'Overview' }
  for (const tab of tabs) {
    if (path === '/library/' + tab.toLowerCase()) return { kind: 'library', tab }
  }

  for (const kind of ['feed', 'search', 'settings', 'messages', 'notifications'] as const) {
    if (path === '/' + kind) return { kind }
  }
  for (const kind of ['track', 'playlist', 'album', 'profile'] as const) {
    const prefix = '/' + kind + '/'
    const id = path.startsWith(prefix) ? path.slice(prefix.length) : ''
    if (/^fixture-[a-z]+-[0-9]+$/.test(id)) return { kind, id }
  }
  return { kind: 'missing' }
}
