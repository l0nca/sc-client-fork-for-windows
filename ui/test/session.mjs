import assert from 'node:assert/strict'
import { test } from 'node:test'
import { build } from 'vite'

async function load(name) {
  const result = await build({
    configFile: false, envFile: false, publicDir: false, logLevel: 'silent',
    build: {
      write: false, minify: false,
      rollupOptions: {
        input: 'src/' + name + '.ts',
        preserveEntrySignatures: 'strict',
        output: { inlineDynamicImports: true },
      },
    },
  })
  const { code } = result.output.find((file) => file.isEntry)
  return import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'))
}
const { prepareSession, checkTransport } = await load('session')
const { readRoute } = await load('routes')

function fixture(source, id) {
  const log = []
  const track = { id, title: 'Synthetic', duration_ms: 100, creator_id: 'p-2' }
  return {
    source, log, catalog: {
      tracks: [track], users: [{ id: 'p-2', display_name: 'Synthetic' }], albums: [], playlists: [],
    },
    profileId: 'p-2', following: [], likes: [id], history: [], feed: [id],
    async search() { return [{ kind: 'track', item: track }] },
    async transport(action) {
      log.push(action.op)
      return { current: 0, play_order: [0], state: 'paused', duration_ms: 100,
        position_ms: 0, volume: 0.2, repeat: 'off', shuffled: false }
    },
    async like(trackId, liked) { log.push([trackId, liked]) },
    async clearHistory() { log.push('clear') },
    async reorder(playlistId, ids) { log.push([playlistId, ids]) },
  }
}

test('two synthetic sessions never share commands or track indices', async () => {
  const demo = fixture('demo', 'demo-1')
  const other = fixture('official', '402')
  const sources = { demo: async () => demo, official: async () => other }
  const first = await prepareSession(sources, 'demo')
  const { session, status } = await prepareSession(sources, 'official')
  assert.equal(first.session.catalog.tracks[0].id, 'demo-1')
  assert.equal(session.catalog.tracks[status.current].id, '402')
  assert.equal((await session.search('Synthetic'))[0].item.id, '402')
  await session.like('402', false)
  await session.transport({ op: 'toggle' })
  await session.clearHistory()
  await session.reorder('list', ['402'])
  assert.deepEqual(other.log, ['snapshot', ['402', false], 'toggle', 'clear', ['list', ['402']]])
  assert.deepEqual(demo.log, ['snapshot'])
})

test('missing source, wrong catalog, stale references and invalid queue are rejected', async () => {
  const demo = fixture('demo', 'demo-1')
  await assert.rejects(prepareSession({}, 'official'), (err) => err === 'official_unavailable')
  await assert.rejects(prepareSession({ official: async () => demo }, 'official'), /Source mismatch/)
  const invalid = { ...fixture('official', '402'), likes: ['demo-1'] }
  await assert.rejects(prepareSession({ official: async () => invalid }, 'official'), /Inconsistent/)
  assert.throws(() => checkTransport(demo, { current: null, play_order: [1] }), /index/)
  assert.throws(() => checkTransport(demo, { current: -1, play_order: [] }), /index/)
  assert.deepEqual(demo.log, [])
})

test('entity routes accept opaque local IDs and refuse URL fragments and paths', () => {
  for (const id of ['fixture-track-01', '402', 'p-2', 'A_b']) {
    assert.deepEqual(readRoute('#/track/' + id), { kind: 'track', id })
  }
  for (const id of ['', '../settings', 'x/y', 'x?y', '#x', 'x%2Fy', 'a'.repeat(129)]) {
    assert.equal(readRoute('#/profile/' + id).kind, 'missing')
  }
})

test('application bridge keeps playback, likes and playlists on the working provider', async () => {
  const { connect } = await load('bridge')
  const { session } = await connect('demo')
  const [first, second] = session.catalog.tracks
  assert.ok((await session.search(second.title)).some((hit) => hit.item.id === second.id))
  await session.like(second.id, true)
  assert.ok(session.likes.includes(second.id))
  const list = session.catalog.playlists[0]
  await session.reorder(list.id, [first.id, second.id])
  assert.deepEqual(list.track_ids, [first.id, second.id])
  await assert.rejects(session.reorder(list.id, [first.id, first.id]), /Invalid playlist/)
  assert.deepEqual(list.track_ids, [first.id, second.id])
  const playing = await session.transport({ op: 'play_collection', indices: [1, 0], shuffled: false })
  assert.equal(playing.current, 1)
  await assert.rejects(connect('official'), (err) => err === 'official_unavailable')
  assert.equal((await session.transport({ op: 'next' })).current, 0)
  assert.equal((await session.transport({ op: 'toggle' })).state, 'paused')
  assert.equal(session.source, 'demo')
})
