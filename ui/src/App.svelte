<script lang="ts">
  import { onMount } from 'svelte'
  import { SvelteMap } from 'svelte/reactivity'
  import Icon from './Icon.svelte'
  import SourcePanel from './SourcePanel.svelte'
  import {
    cancelOfficialLogin, connect, connectOfficial, disconnectOfficial, hasRegistration, initial, native,
    openSoundCloudPage, preferences, saveRegistration, testSound,
  } from './bridge'
  import soundCloudMark from './assets/soundcloud.png'
  import soundCloudCredit from './assets/powered-by-soundcloud.png'
  import { checkTransport } from './session'
  import { cancelledLogin, expiredOAuth, expiredOAuthMessage } from './oauth-error'
  import type { MusicSession } from './session'
  import type { Action, Catalog, Hit, PlayerPreferences, Repeat, StreamQuality, Track, Transport } from './bridge'
  import type { AccountRequest } from './official'
  import { readRoute, tabs } from './routes'
  import type { Route } from './routes'

  let route = $state<Route>(readRoute(location.hash))
  let session = $state.raw<MusicSession>()
  let demo = $derived(session?.source === 'demo')
  let switching = $state(false)
  let saving = $state(false)
  let model = $state.raw<Catalog>({ tracks: [], playlists: [], users: [], albums: [] })
  let status = $state({ ...initial })
  let loading = $state(true)
  let registered = $state(false)
  let connection = $state<'login' | 'resume' | 'import' | 'disconnect'>()
  let cancelPending = $state(false)
  let cancelRequest: Promise<void> | undefined
  let connectionMessage = $derived(
    cancelPending ? 'Отменяем ожидание входа…'
      : connection === 'login' ? 'Подтвердите вход в браузере. Затем здесь загрузится медиатека.'
      : connection === 'resume' ? 'Открываем вашу медиатеку…'
      : connection === 'import' ? 'Проверяем OAuth-файл. При запросе SoundCloud подтвердите вход в браузере.'
      : connection === 'disconnect' ? 'Отключаем аккаунт…' : '',
  )
  let error = $state('')
  let oauthExpired = $state(false)
  let query = $state('')
  let hits = $state<Hit[]>([])
  let searched = $state(false)
  let searching = $state(false)
  let collectionLoading = $state(false)
  let history = $state<string[]>([])
  let likes = $state<string[]>([])
  let moreLikes = $state(false)
  let libraryTrackIds = $state.raw<string[]>([])
  let following = $state.raw<string[]>([])
  const playlistOrder = new SvelteMap<string, string[]>()
  let dragged = $state<string | null>(null)
  let filter = $state<Hit['kind'] | 'all'>('all')
  let visibleHits = $derived(filter === 'all' ? hits : hits.filter((hit) => hit.kind === filter))
  let compact = $state(false)
  let sidebarPending = $state(true)
  let streamQuality = $state<StreamQuality>('standard')
  let qualityPending = $state(false)
  let queueOpen = $state(false)
  let soundPending = $state(false)
  let soundMessage = $state('')
  let pending = Promise.resolve()
  let lastPlayed: number | null = null

  const links = [
    { kind: 'home', label: 'Home', href: '#/home' },
    { kind: 'feed', label: 'Feed', href: '#/feed' },
    { kind: 'library', label: 'Library', href: '#/library/overview' },
    { kind: 'search', label: 'Поиск', href: '#/search' },
  ] as const
  const repeatLabels: Record<Repeat, string> = { off: 'Выкл.', all: 'Вся очередь', one: 'Один трек' }
  const repeatNext: Record<Repeat, Repeat> = { off: 'all', all: 'one', one: 'off' }
  const labels = {
    home: 'Главная', feed: 'Лента', library: 'Медиатека', search: 'Поиск',
    settings: 'Настройки', messages: 'Сообщения', notifications: 'Уведомления',
    missing: '', track: '', playlist: '', album: '', profile: '',
  }
  let trackIndices = $derived(new Map(model.tracks.map((track, i) => [track.id, i] as const)))
  let names = $derived(new Map(model.users.map((user) => [user.id, user.display_name] as const)))
  let profile = $derived(session && names.get(session.profileId))
  let likedIds = $derived(new Set(likes))
  let followed = $derived(new Set(following))
  let libraryTracks = $derived(collectionTracks([...new Set([...libraryTrackIds, ...likes])]))
  let libraryPlaylists = $derived.by(() => {
    if (!session?.libraryPlaylists) return model.playlists
    const ids = new Set(session.libraryPlaylists)
    return model.playlists.filter((playlist) => ids.has(playlist.id))
  })
  let libraryAlbums = $derived.by(() => {
    if (!session?.libraryAlbums) return model.albums
    const ids = new Set(session.libraryAlbums)
    return model.albums.filter((album) => ids.has(album.id))
  })
  let now = $derived(status.current === null ? undefined : model.tracks[status.current])
  let currentQuality = $derived.by(() => {
    const stream = status.audio_format
    if (!stream || status.state === 'stopped') return ''
    const format = stream.codec?.toUpperCase()
    const rate = stream.bitrate_kbps ? `${stream.bitrate_kbps} кбит/с` : undefined
    return [format, rate].filter(Boolean).join(' ') || (stream.high_quality ? 'Высокое качество' : 'Стандартное качество')
  })
  let queueIndices = $derived(status.play_order)
  let queued = $derived(new Set(queueIndices.map((index) => model.tracks[index].id)))
  let id = $derived('id' in route ? route.id : '')
  let selectedTrack = $derived(route.kind === 'track' ? model.tracks.find((track) => track.id === id) : undefined)
  let selectedPlaylist = $derived(route.kind === 'playlist' ? model.playlists.find((playlist) => playlist.id === id) : undefined)
  let selectedAlbum = $derived(route.kind === 'album' ? model.albums.find((album) => album.id === id) : undefined)
  let selectedUser = $derived(route.kind === 'profile' ? model.users.find((user) => user.id === id) : undefined)
  let heading = $derived(labels[route.kind] || selectedTrack?.title
    || selectedPlaylist?.title || selectedAlbum?.title || selectedUser?.display_name || (loading ? 'Загрузка' : 'Страница не найдена'))

  onMount(() => {
    const refresh = () => {
      route = readRoute(location.hash)
      error = ''
      document.querySelector('.content main')?.scrollTo(0, 0)
    }
    window.addEventListener('hashchange', refresh)
    void preferences().then(applyPreferences).catch(report).finally(() => { sidebarPending = false })
    void start().catch(report).finally(() => { loading = false })
    return () => {
      session?.dispose?.()
      window.removeEventListener('hashchange', refresh)
    }
  })

  function showSession(next: { session: MusicSession; status: Transport } | undefined = undefined) {
    session?.dispose?.()
    session = next?.session
    status = next?.status ?? { ...initial }
    model = session ? { ...session.catalog } : { tracks: [], users: [], playlists: [], albums: [] }
    libraryTrackIds = model.tracks.map((track) => track.id)
    following = [...(session?.following ?? [])]
    likes = [...(session?.likes ?? [])]
    moreLikes = session?.moreLikes ?? false
    history = [...(session?.history ?? [])]
    playlistOrder.clear()
    query = ''
    hits = []
    filter = 'all'
    searched = false
    dragged = null
    queueOpen = false
    lastPlayed = null
    error = ''
    oauthExpired = false
    document.title = session?.source === 'demo' ? 'SC Client — демо' : 'SC Client'
  }

  async function start() {
    if (!native) {
      showSession(await connect('demo'))
      return
    }
    registered = await hasRegistration()
    await signIn('resume')
  }

  async function signIn(op: 'login' | 'resume' = 'login') {
    if (switching || saving) return
    switching = true
    connection = op === 'resume' ? op : undefined
    error = ''
    try {
      await pending
      if (op === 'login' && !registered) {
        registered = await hasRegistration()
        if (!registered) {
          location.hash = '#/settings'
          return
        }
      }
      const request = connectOfficial({ op })
      connection = op
      const next = await request
      if (next) {
        showSession(next)
        if (op === 'login') location.hash = '#/library/overview'
      }
    } catch (reason) {
      if (reason === 'official_unavailable') {
        registered = false
        if (op === 'login') location.hash = '#/settings'
      } else if (reason !== cancelledLogin) {
        report(reason)
      }
    } finally {
      if (cancelRequest) await cancelRequest
      cancelRequest = undefined
      cancelPending = false
      connection = undefined
      switching = false
    }
  }

  function cancelLogin() {
    if (connection !== 'login' || cancelPending) return
    cancelPending = true
    cancelRequest = cancelOfficialLogin().then((cancelled) => {
      if (!cancelled) cancelPending = false
    }, (reason: unknown) => {
      cancelPending = false
      report(reason)
    })
  }

  async function configure(clientId: string, clientSecret: string) {
    await saveRegistration(clientId, clientSecret)
    registered = true
  }

  async function connectFromOAuth(action: AccountRequest) {
    if (switching || saving) return
    switching = true
    connection = 'import'
    error = ''
    try {
      await pending
      const next = await connectOfficial(action)
      if (next) {
        showSession(next)
        location.hash = '#/library/overview'
      }
    } finally {
      registered = await hasRegistration().catch(() => registered)
      connection = undefined
      switching = false
    }
  }

  async function importOAuth(file: File) {
    if (file.size > 16 * 1024) throw 'SoundCloud — размер OAuth-файла превышает 16 КБ.'
    await connectFromOAuth({ op: 'import_oauth', contents: await file.text() })
  }

  async function signOut() {
    if (switching || saving) return
    switching = true
    connection = 'disconnect'
    error = ''
    try {
      await pending
      await disconnectOfficial()
      showSession()
    } catch (reason) { report(reason) }
    finally { connection = undefined; switching = false }
  }

  $effect(() => {
    if (switching || status.state !== 'playing') return
    const timer = window.setTimeout(() => void send({ op: 'snapshot' }), 250)
    return () => window.clearTimeout(timer)
  })

  $effect(() => {
    const client = session
    if (!client || switching || route.kind !== 'search') return
    const term = query.trim()
    hits = []
    searched = false
    searching = false
    if (!term) return
    let active = true
    const timer = window.setTimeout(() => {
      searching = true
      error = ''
      void client.search(term).then((matches) => {
        if (active && session === client) {
          // A search can append new tracks without changing existing queue indices.
          model = { ...client.catalog }
          likes = [...client.likes]
          following = [...client.following]
          hits = matches
          searched = true
        }
      }).catch((reason: unknown) => { if (active && session === client) report(reason) })
        .finally(() => { if (active && session === client) searching = false })
    }, client.source === 'official' ? 350 : 110)
    return () => { active = false; window.clearTimeout(timer) }
  })

  $effect(() => {
    const client = session
    const target = route
    collectionLoading = false
    if (!client?.loadCollection || (target.kind !== 'playlist' && target.kind !== 'album')) return
    let active = true
    collectionLoading = true
    void client.loadCollection(target.id).then(() => {
      if (active && client === session) model = { ...client.catalog }
    }).catch((reason: unknown) => {
      if (active && client === session) report(reason)
    }).finally(() => {
      if (active && client === session) collectionLoading = false
    })
    return () => { active = false }
  })

  async function toggleSidebar() {
    if (sidebarPending) return
    sidebarPending = true
    try { compact = (await preferences({ op: 'sidebar', compact: !compact })).compact }
    catch (reason) { report(reason) }
    finally { sidebarPending = false }
  }
  function applyPreferences(settings: PlayerPreferences) {
    compact = settings.compact
    streamQuality = settings.stream_quality === 'high' ? 'high' : 'standard'
  }
  async function changeQuality(event: Event) {
    if (qualityPending) return
    const select = event.currentTarget as HTMLSelectElement
    const quality = select.value === 'high' ? 'high' : 'standard'
    qualityPending = true
    try { streamQuality = (await preferences({ op: 'quality', quality })).stream_quality }
    catch {
      select.value = streamQuality
      error = 'Не удалось сохранить качество звука.'
    } finally { qualityPending = false }
  }
  function report(reason: unknown) {
    if (reason === expiredOAuth) {
      oauthExpired = true
      error = ''
      return
    }
    error = typeof reason === 'string' && reason.startsWith('SoundCloud — ')
      ? reason : 'Не удалось выполнить действие. Повторите попытку.'
  }

  function send(request: Action | (() => Action | undefined)) {
    const client = session
    if (!client || switching) return pending
    pending = pending.then(async () => {
      const action = typeof request === 'function' ? request() : request
      if (!action) return
      if (action.op !== 'snapshot') error = ''
      const response = checkTransport(client, await client.transport(action))
      if (response.state === 'stopped') lastPlayed = null
      if (response.current !== null && response.state === 'playing'
        && (response.current !== lastPlayed || action.op === 'select' || action.op === 'play_collection')) {
        const track = model.tracks[response.current]
        if (track) {
          history = [track.id, ...history.filter((entry) => entry !== track.id)]
          client.history = [...history]
        }
        lastPlayed = response.current
      }
      status = response
    }).catch(async (reason: unknown) => {
      report(reason)
      // A stream that failed to start must not leave the previous song playing in the UI.
      if (client.source === 'official' && client === session) {
        try {
          status = checkTransport(client, await client.transport({ op: 'snapshot' }))
          if (status.state === 'stopped') lastPlayed = null
        } catch { /* Keep the original error visible and accept later commands. */ }
      }
    })
    return pending
  }

  function editQueue(id: string, operation: 'append' | 'remove' | 'up' | 'down') {
    // Apply each edit to the last acknowledged queue, even after rapid clicks.
    void send(() => {
      const index = trackIndices.get(id)
      if (index === undefined) return
      const indices = [...queueIndices]
      const from = indices.indexOf(index)
      if (operation === 'append') {
        if (from >= 0) return
        indices.push(index)
      } else {
        if (from < 0) return
        if (operation === 'remove') {
          if (indices.length === 1 || index === status.current) return
          indices.splice(from, 1)
        } else {
          const to = from + (operation === 'up' ? -1 : 1)
          if (to < 0 || to >= indices.length) return
          indices.splice(from, 1)
          indices.splice(to, 0, index)
        }
      }
      return { op: 'edit_queue', indices }
    })
  }

  function playTrack(track: Track) {
    const index = trackIndices.get(track.id)
    if (index !== undefined) void send({ op: 'select', index })
    else error = 'Трек отсутствует в текущей медиатеке.'
  }
  function collectionTracks(ids: string[]): Track[] {
    return collectionIndices(ids).map((index) => model.tracks[index])
  }

  function collectionIndices(ids: string[]) {
    return ids.flatMap((id) => trackIndices.get(id) ?? [])
  }

  function playCollection(ids: string[], shuffled: boolean) {
    const indices = collectionIndices(ids)
    if (indices.length) void send({ op: 'play_collection', indices, shuffled })
  }

  async function edit(apply: (client: MusicSession) => Promise<void>) {
    if (!session || saving || switching) return
    saving = true
    error = ''
    try { await apply(session) }
    catch (reason) { report(reason) }
    finally { saving = false }
  }

  function toggleLike(id: string) {
    void edit(async (client) => {
      const liked = !likes.includes(id)
      await client.like(id, liked)
      likes = liked ? [...likes, id] : likes.filter((item) => item !== id)
    })
  }

  function clearHistory() {
    void edit(async (client) => {
      await client.clearHistory()
      history = []
    })
  }

  function getMoreLikes() {
    void edit(async (client) => {
      if (!client.loadMoreLikes) return
      await client.loadMoreLikes()
      likes = [...client.likes]
      model = { ...client.catalog }
      moreLikes = client.moreLikes ?? false
    })
  }

  function moveTrack(playlistId: string, from: string, destination: number) {
    const playlist = model.playlists.find((entry) => entry.id === playlistId)
    if (!playlist) return
    const ids = [...(playlistOrder.get(playlistId) ?? playlist.track_ids)]
    const source = ids.indexOf(from)
    if (source < 0 || destination < 0 || destination >= ids.length || source === destination) return
    const [track] = ids.splice(source, 1)
    ids.splice(destination, 0, track)
    void edit(async (client) => {
      await client.reorder(playlistId, ids)
      playlistOrder.set(playlistId, ids)
    })
  }

  function artist(track: Track) {
    return names.get(track.creator_id) ?? 'Автор неизвестен'
  }
  function format(ms: number) {
    const seconds = Math.floor(ms / 1000)
    return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0')
  }
  async function runSoundTest() {
    if (!native || soundPending) return
    soundPending = true
    soundMessage = ''
    try {
      await testSound()
      soundMessage = 'Windows завершила тест сигнала'
    } catch (reason) {
      soundMessage = String(reason)
    } finally { soundPending = false }
  }
</script>

<div class="workspace" class:compact>
  <aside class="sidebar" aria-label="Боковая панель">
    <div class="brand">
      <span class="brand-icon"><Icon name="audio" /></span><strong>SC Client</strong>
      <button class="icon collapse" type="button" aria-label={compact ? 'Развернуть панель' : 'Свернуть панель'}
        title={compact ? 'Развернуть панель' : 'Свернуть панель'} aria-expanded={!compact}
        disabled={sidebarPending} onclick={toggleSidebar}><Icon name="menu" /></button>
    </div>
    <nav aria-label="Основная навигация">
      {#each links as link}
        <a href={link.href} title={link.label} aria-label={link.label} aria-current={route.kind === link.kind ? 'page' : undefined}>
          <Icon name={link.kind} /><span>{link.label}</span>
        </a>
      {/each}
    </nav>
    <div class="sidebar-end">
      <a href={session ? '#/profile/' + session.profileId : '#/home'} title={profile ?? 'Профиль'}
        aria-label="Профиль" aria-current={route.kind === 'profile' && id === session?.profileId ? 'page' : undefined}>
        <Icon name="profile" /><span>{!demo && profile ? profile : 'Профиль'}</span>
      </a>
      <a href="#/settings" title="Настройки" aria-label="Настройки" aria-current={route.kind === 'settings' ? 'page' : undefined}>
        <Icon name="settings" /><span>Настройки</span>
      </a>
    </div>
  </aside>

  <div class="content">
    <header class="topbar">
      <button class="icon" type="button" aria-label="Назад" title="Назад" onclick={() => window.history.back()}><Icon name="back" /></button>
      {#if session?.source === 'official'}
        <button type="button" class="soundcloud-credit" aria-label="Открыть сайт SoundCloud"
          onclick={() => void openSoundCloudPage('https://soundcloud.com/').catch(report)}>
          <img src={soundCloudCredit} alt="Powered by SoundCloud" />
        </button>
      {:else}
        <span class="offline" class:disconnected={!session}><i></i>{session ? 'Демо' : 'Аккаунт не подключён'}</span>
      {/if}
    </header>
    <main>
      <h1>{heading}</h1>
      {#if oauthExpired && route.kind !== 'settings'}
        <div class="notice" role="alert">
          <p>{expiredOAuthMessage}</p>
          <div class="local-actions"><a class="secondary-button" href="#/settings">Обновить OAuth</a></div>
        </div>
      {/if}
      {#if error}<p class="notice" role="alert">{error}</p>{/if}
      {#if connectionMessage}
        <div class="notice">
          <p role="status">{connectionMessage}</p>
          {#if connection === 'login'}
            <div class="local-actions">
              <button class="secondary-button" type="button" disabled={cancelPending} onclick={cancelLogin}>
                Отменить вход
              </button>
            </div>
          {/if}
        </div>
      {/if}
      {#if native && !session && route.kind !== 'settings'}
        <section class="feature" aria-labelledby="connect-title">
          <div class="feature-art" aria-hidden="true"><i></i><i></i><i></i></div>
          <div>
            <h2 id="connect-title">Подключите SoundCloud</h2>
            <p>Ваши лайки и плейлисты появятся здесь. Выбирайте треки из списка и управляйте музыкой в нижней панели.</p>
            <div class="local-actions">
              <button type="button" class="pill" disabled={loading || switching}
                onclick={() => void signIn()}>Войти в SoundCloud</button>
              <a class="secondary-button" href="#/settings">Вход из файла</a>
            </div>
          </div>
        </section>
      {:else if route.kind === 'home'}
        {#if demo}
          <div class="feature">
            <div class="feature-art" aria-hidden="true"><i></i><i></i><i></i></div>
            <div>
              <h2>Демонстрационные треки</h2>
              <p>Локальный каталог и беззвучный плеер. Подключение к SoundCloud отсутствует.</p>
              <a class="pill" href="#/library/overview">Открыть медиатеку</a>
            </div>
          </div>
        {/if}
        <h2 class="section-title">В каталоге</h2>
        {@render trackList(libraryTracks)}
        {@render moreLikesButton()}
      {:else if route.kind === 'feed'}
        {@render trackList(collectionTracks(session?.feed ?? []))}
      {:else if route.kind === 'library'}
        <nav class="tabs" aria-label="Разделы медиатеки">
          {#each tabs as tab}
            <a href={'#/library/' + tab.toLowerCase()} aria-current={route.tab === tab ? 'page' : undefined}>{tab}</a>
          {/each}
        </nav>
        {#if route.tab === 'Overview'}
          {#if session?.source === 'official'}
            <div class="library-hero">
              <div>
                <h2>{profile}</h2>
                <p>Лайки · {likes.length} &nbsp; Плейлисты · {libraryPlaylists.length} &nbsp; Альбомы · {libraryAlbums.length}</p>
                {#if libraryTracks.length}
                  {@render collectionButtons(libraryTracks.map((track) => track.id), 'медиатеку')}
                {:else}
                  <a class="pill" href="#/search">Найти треки</a>
                {/if}
              </div>
              <div class="covers" aria-hidden="true">
                {#each libraryTracks.filter((track) => track.artwork).slice(0, 3) as track (track.id)}
                  <span class="art"><Icon name="audio" />{@render artwork(track)}</span>
                {/each}
              </div>
            </div>
          {/if}
          {@render trackList(libraryTracks)}
          {@render moreLikesButton()}
        {:else if route.tab === 'Likes'}
          {#if likes.length}{@render collectionButtons(likes, 'лайки')}{/if}
          {@render trackList(collectionTracks(likes))}
          {@render moreLikesButton()}
        {:else if route.tab === 'History'}
          {#if !demo}<p class="secondary">Очистка действует только в этом окне. История SoundCloud сохранится.</p>{/if}
          <button class="secondary-button" type="button" disabled={!history.length || saving || switching}
            onclick={clearHistory}>Очистить историю</button>
          {@render trackList(collectionTracks(history))}
        {:else if route.tab === 'Playlists'}
          {@render playlistList(libraryPlaylists)}
        {:else if route.tab === 'Albums'}
          {@render albumList(libraryAlbums)}
        {:else if route.tab === 'Following'}
          {#each model.users.filter((user) => followed.has(user.id)) as user (user.id)}
            <a class="list-card" href={'#/profile/' + user.id}><Icon name="profile" />{user.display_name}</a>
          {:else}
            <p class="notice">Здесь пока нет записей.</p>
          {/each}
        {:else}
          <p class="notice">Здесь пока нет записей.</p>
        {/if}
      {:else if route.kind === 'search'}
        <label class="search-field">
          <Icon name="search" />
          <input type="search" aria-label="Поиск по каталогу" placeholder="Трек, автор или плейлист"
            maxlength="120" bind:value={query} />
        </label>
        <label class="type-filter">Тип результата
          <select bind:value={filter}>
            <option value="all">Все</option>
            <option value="track">Треки</option>
            <option value="user">Люди</option>
            <option value="playlist">Плейлисты</option>
            <option value="album">Альбомы</option>
          </select>
        </label>
        {#if searching}
          <p class="description" role="status">Ищем в каталоге…</p>
        {:else if searched}
          {#each visibleHits as hit (hit.kind + ':' + hit.item.id)}
            {#if hit.kind === 'track'}
              {@render trackList([hit.item])}
            {:else if hit.kind === 'playlist'}
              {@render playlistList([hit.item])}
            {:else if hit.kind === 'album'}
              {@render albumList([hit.item])}
            {:else}
              <a class="list-card" href={'#/profile/' + hit.item.id}><Icon name="profile" />{hit.item.display_name}</a>
            {/if}
          {:else}
            <p class="notice">Совпадений нет.</p>
          {/each}
        {/if}
      {:else if route.kind === 'track' && selectedTrack}
        {#if demo}<p class="description">Синтетические данные</p>{/if}
        {@render trackList([selectedTrack])}
        {#if selectedTrack.permalink}{@render soundCloudLink(selectedTrack.permalink)}{/if}
      {:else if route.kind === 'playlist' && selectedPlaylist}
        {@const ids = playlistOrder.get(selectedPlaylist.id) ?? selectedPlaylist.track_ids}
        {@const owner = selectedPlaylist.owner_id === session?.profileId}
        {@const editable = demo || (owner && session?.canReorder?.(selectedPlaylist.id))}
        {#if demo}<p class="description">Демонстрационный плейлист. Порядок сохраняется до закрытия окна.</p>{/if}
        {#if !editable}
          <p class="description">{owner ? 'Порядок треков в этом плейлисте изменить нельзя.' : 'Только владелец плейлиста может менять порядок треков.'}</p>
        {/if}
        {@render collectionButtons(ids, 'плейлист')}
        {#if collectionLoading}<p class="description" role="status">Загружаем треки…</p>
        {:else}{@render trackList(collectionTracks(ids), editable ? selectedPlaylist.id : undefined)}{/if}
      {:else if route.kind === 'album' && selectedAlbum}
        {#if demo}<p class="description">Демонстрационный альбом</p>{/if}
        {@render collectionButtons(selectedAlbum.track_ids, 'альбом')}
        {#if collectionLoading}<p class="description" role="status">Загружаем треки…</p>
        {:else}{@render trackList(collectionTracks(selectedAlbum.track_ids))}{/if}
      {:else if route.kind === 'profile' && selectedUser}
        {#if demo}<p class="description">Демонстрационный профиль</p>{/if}
        {@render trackList(model.tracks.filter((track) => track.creator_id === selectedUser?.id))}
      {:else if route.kind === 'settings'}
        <SourcePanel {profile} {registered} {oauthExpired} remembered={session?.remembered} imported={session?.imported}
          busy={switching || loading} login={() => signIn()} disconnect={signOut} save={configure}
          importFile={importOAuth} useToken={(token) => connectFromOAuth({ op: 'use_oauth', token })} />
        <div class="notice">
          <h2>Звук</h2>
          <label class="type-filter quality-setting">
            Качество звука
            <select value={streamQuality} onchange={changeQuality} disabled={qualityPending || sidebarPending}>
              <option value="standard">Стандартное</option>
              <option value="high">Высокое, если доступно</option>
            </select>
          </label>
          <p>Настройка применяется при запуске трека. SC Client выбирает поток, доступный вашему аккаунту.</p>
          {#if currentQuality}<p>Текущий поток · {currentQuality}</p>{/if}
          <p>Проверка устройства выводит короткий тихий искусственный шум.</p>
          <button class="pill" type="button" disabled={!native || soundPending} onclick={runSoundTest}>Воспроизвести тестовый сигнал</button>
          {#if !native}<p>Проверка устройства доступна в приложении Windows.</p>{/if}
          <p role="status">{soundMessage}</p>
        </div>
        <div class="setting-links"><a href="#/messages">Сообщения</a><a href="#/notifications">Уведомления</a></div>
        <p class="description">Язык, тема, автозапуск, трей и горячие клавиши пока не настраиваются.</p>
      {:else if route.kind === 'messages' || route.kind === 'notifications'}
        <p class="notice">Функция пока недоступна без официального подключения.</p>
      {:else if !loading}
        <a class="pill" href="#/home">На главную</a>
      {/if}
    </main>
  </div>

  {#if queueOpen}
    <aside class="queue" aria-label="Очередь">
      <header><h2>Очередь</h2><button type="button" class="icon" aria-label="Закрыть очередь" onclick={() => { queueOpen = false }}>×</button></header>
      <ol>
        {#each queueIndices as index, position (index)}
          {@const track = model.tracks[index]}
          <li>
            <div class="queue-row">
              <button type="button" class="queue-title" title={track.title} aria-current={status.current === index ? 'true' : undefined}
                disabled={switching} onclick={() => playTrack(track)}>{track.title}</button>
              <button type="button" class="icon" aria-label={'Выше в очереди ' + track.title} title="Выше в очереди"
                disabled={switching || position === 0} onclick={() => editQueue(track.id, 'up')}>↑</button>
              <button type="button" class="icon" aria-label={'Ниже в очереди ' + track.title} title="Ниже в очереди"
                disabled={switching || position === queueIndices.length - 1} onclick={() => editQueue(track.id, 'down')}>↓</button>
              <button type="button" class="icon" aria-label={'Убрать из очереди ' + track.title} title="Убрать из очереди"
                disabled={switching || status.current === index || queueIndices.length === 1}
                onclick={() => editQueue(track.id, 'remove')}>×</button>
            </div>
          </li>
        {:else}
          <li class="description">Очередь пуста.</li>
        {/each}
      </ol>
    </aside>
  {/if}

  <footer class="player" aria-label="Плеер">
    <div class="now">
      <span class="art"><Icon name="audio" />{#if now}{@render artwork(now)}{/if}</span>
      <div>
        {#if now}
          <strong><a href={'#/track/' + now.id} title={now.title}>{now.title}</a></strong>
          {#if !demo}<a class="now-artist" href={'#/profile/' + now.creator_id}>{artist(now)}</a>{/if}
        {:else}
          <strong>Выберите трек</strong>
        {/if}
        <span>{!session ? 'Войдите в SoundCloud' : (demo ? 'Демо · ' : '') +
          (status.state === 'playing' ? 'воспроизведение' : status.state === 'paused' ? 'пауза' : 'остановлено')}</span>
        {#if currentQuality}<span class="current-quality" title={currentQuality}>{currentQuality}</span>{/if}
      </div>
      {#if now?.permalink}{@render soundCloudLink(now.permalink)}{/if}
    </div>
    <div class="controls">
      <div class="transport">
        <button class="icon" type="button" aria-label="Перемешать" title="Перемешать" aria-pressed={status.shuffled}
          disabled={!session || switching}
          onclick={() => void send({ op: 'shuffle', enabled: !status.shuffled })}><Icon name="shuffle" /></button>
        <button class="icon" type="button" aria-label="Предыдущий" title="Предыдущий"
          disabled={!session || switching}
          onclick={() => void send({ op: 'prev' })}><Icon name="prev" /></button>
        <button class="icon play" type="button" aria-label={status.state === 'playing' ? 'Пауза' : 'Воспроизвести'}
          disabled={!session || switching || !model.tracks.length}
          title={status.state === 'playing' ? 'Пауза' : 'Воспроизвести'}
          onclick={() => void send({ op: 'toggle' })}><Icon name={status.state === 'playing' ? 'pause' : 'play'} /></button>
        <button class="icon" type="button" aria-label="Следующий" title="Следующий"
          disabled={!session || switching}
          onclick={() => void send({ op: 'next' })}><Icon name="next" /></button>
        <button class="icon repeat" type="button" aria-label={'Повтор: ' + repeatLabels[status.repeat]}
          disabled={!session || switching}
          title={'Повтор: ' + repeatLabels[status.repeat]} aria-pressed={status.repeat !== 'off'}
          onclick={() => void send({ op: 'repeat', mode: repeatNext[status.repeat] })}>
          <Icon name="repeat" />{#if status.repeat === 'one'}<small>1</small>{/if}
        </button>
      </div>
      <div class="progress">
        <span>{format(status.position_ms)}</span>
        <input type="range" aria-label="Позиция" min="0" max={status.duration_ms || 1} step="250"
          value={status.position_ms} disabled={!now}
          onchange={(event) => void send({ op: 'seek', position_ms: event.currentTarget.valueAsNumber })} />
        <span>{format(status.duration_ms)}</span>
      </div>
    </div>
    <div class="volume">
      <Icon name="volume" />
      <input type="range" aria-label={demo ? 'Громкость демо-плеера' : 'Громкость плеера'} min="0" max="1" step="0.05" value={status.volume}
        disabled={!session || switching}
        onchange={(event) => void send({ op: 'volume', volume: event.currentTarget.valueAsNumber })} />
      <button class="icon" type="button" aria-label="Очередь" title="Очередь" aria-expanded={queueOpen}
        disabled={!session}
        onclick={() => { queueOpen = !queueOpen }}><Icon name="queue" /></button>
    </div>
  </footer>
</div>

{#snippet artwork(track: Track)}
  {#if track.artwork}
    {#key track.artwork}
      <img class="artwork" loading="lazy" decoding="async" draggable="false" alt="" referrerpolicy="no-referrer"
        src={track.artwork} onerror={(event) => event.currentTarget.setAttribute('hidden', '')} />
    {/key}
  {/if}
{/snippet}

{#snippet moreLikesButton()}
  {#if moreLikes}
    <button class="secondary-button" type="button" disabled={saving || switching}
      onclick={getMoreLikes}>Загрузить ещё лайки</button>
  {/if}
{/snippet}

{#snippet soundCloudLink(url: string)}
  <button type="button" class="soundcloud-credit source-link" aria-label="Открыть трек на SoundCloud"
    title="Открыть в браузере" onclick={() => void openSoundCloudPage(url).catch(report)}>
    <img src={soundCloudMark} alt="SoundCloud" />
  </button>
{/snippet}

{#snippet collectionButtons(ids: string[], label: string)}
  <div class="local-actions">
    <button class="pill" type="button" disabled={switching || !ids.length}
      onclick={() => playCollection(ids, false)}>Воспроизвести {label}</button>
    <button class="secondary-button" type="button" disabled={switching || !ids.length}
      onclick={() => playCollection(ids, true)}>Перемешать {label}</button>
  </div>
{/snippet}

{#snippet trackList(tracks: Track[], playlistId: string | undefined = undefined)}
  {#if tracks.length}
    <ul class="tracks">
      {#each tracks as track, index (track.id)}
        <li class:current={now?.id === track.id} draggable={Boolean(playlistId) && !saving && !switching}
          ondragstart={(event) => {
            if (!playlistId) return
            dragged = track.id
            event.dataTransfer?.setData('text/plain', track.id)
          }}
          ondragend={() => { dragged = null }}
          ondragover={(event) => { if (playlistId && dragged) event.preventDefault() }}
          ondrop={(event) => {
            if (playlistId && dragged) {
              event.preventDefault()
              moveTrack(playlistId, dragged, index)
              dragged = null
            }
          }}>
          <button class="track-play" type="button" aria-label={'Воспроизвести ' + track.title} disabled={switching}
            onclick={() => playTrack(track)}><Icon name="play" />{@render artwork(track)}</button>
          <div class="track-name">
            <a href={'#/track/' + track.id}>{track.title}</a>
            <a class="secondary" href={'#/profile/' + track.creator_id}>{artist(track)}</a>
          </div>
          <span class="track-duration">{format(track.duration_ms)}</span>
          <button class="icon queue-add" type="button" disabled={switching || queued.has(track.id)}
            title={queued.has(track.id) ? 'Уже в очереди' : 'Добавить в очередь'}
            aria-label={(queued.has(track.id) ? 'Уже в очереди ' : 'Добавить в очередь ') + track.title}
            onclick={() => editQueue(track.id, 'append')}>{queued.has(track.id) ? '✓' : '+'}</button>
          <button class="icon like" type="button" aria-label={'Лайк ' + track.title}
            disabled={saving || switching} aria-pressed={likedIds.has(track.id)} onclick={() => toggleLike(track.id)}>
            <span aria-hidden="true">{likedIds.has(track.id) ? '♥' : '♡'}</span>
          </button>
          {#if playlistId}
            <button class="icon" type="button" disabled={index === 0 || switching || saving}
              aria-label={'Поднять ' + track.title} onclick={() => moveTrack(playlistId, track.id, index - 1)}>↑</button>
            <button class="icon" type="button" disabled={index === tracks.length - 1 || switching || saving}
              aria-label={'Опустить ' + track.title} onclick={() => moveTrack(playlistId, track.id, index + 1)}>↓</button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if !loading}
    <p class="notice">Здесь пока нет записей.</p>
  {/if}
{/snippet}

{#snippet playlistList(playlists: Catalog['playlists'])}
  {#each playlists as playlist (playlist.id)}
    <a class="list-card" href={'#/playlist/' + playlist.id}><Icon name="library" />{playlist.title}</a>
  {:else}
    {#if !loading}<p class="notice">Здесь пока нет записей.</p>{/if}
  {/each}
{/snippet}

{#snippet albumList(albums: Catalog['albums'])}
  {#each albums as album (album.id)}
    <a class="list-card" href={'#/album/' + album.id}><Icon name="library" />{album.title}</a>
  {:else}
    {#if !loading}<p class="notice">Здесь пока нет записей.</p>{/if}
  {/each}
{/snippet}
