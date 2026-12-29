<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from './Icon.svelte'
  import SourcePanel from './SourcePanel.svelte'
  import { browse, initial, native, search, sidebar, testSound, transport } from './bridge'
  import type { Action, Catalog, Hit, Repeat, Track } from './bridge'
  import { readRoute, tabs } from './routes'
  import type { Route } from './routes'

  let route = $state<Route>(readRoute(location.hash))
  let model = $state<Catalog>({ tracks: [], playlists: [], users: [], albums: [] })
  let status = $state({ ...initial })
  let loading = $state(true)
  let error = $state('')
  let query = $state('')
  let hits = $state<Hit[]>([])
  let searched = $state(false)
  let history = $state<string[]>([])
  let likes = $state<string[]>(['fixture-track-01'])
  let playlistOrder = $state<Record<string, string[]>>({})
  let dragged = $state<string | null>(null)
  let filter = $state<Hit['kind'] | 'all'>('all')
  let visibleHits = $derived(filter === 'all' ? hits : hits.filter((hit) => hit.kind === filter))
  let compact = $state(false)
  let sidebarPending = $state(true)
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
    { kind: 'profile', label: 'Профиль', href: '#/profile/fixture-user-01' },
  ] as const
  const repeatLabels: Record<Repeat, string> = { off: 'Выкл.', all: 'Вся очередь', one: 'Один трек' }
  const repeatNext: Record<Repeat, Repeat> = { off: 'all', all: 'one', one: 'off' }
  const labels = {
    home: 'Главная', feed: 'Лента', library: 'Медиатека', search: 'Поиск',
    settings: 'Настройки', messages: 'Сообщения', notifications: 'Уведомления',
    missing: '', track: '', playlist: '', album: '', profile: '',
  }
  let now = $derived(status.current === null ? undefined : model.tracks[status.current])
  let queueIndices = $derived(status.play_order.length ? status.play_order : model.tracks.map((_, index) => index))
  let id = $derived('id' in route ? route.id : '')
  let selectedTrack = $derived(model.tracks.find((track) => track.id === id))
  let selectedPlaylist = $derived(model.playlists.find((playlist) => playlist.id === id))
  let selectedAlbum = $derived(model.albums.find((album) => album.id === id))
  let selectedUser = $derived(model.users.find((user) => user.id === id))
  let heading = $derived(labels[route.kind] || selectedTrack?.title
    || selectedPlaylist?.title || selectedAlbum?.title || selectedUser?.display_name || (loading ? 'Загрузка' : 'Страница не найдена'))

  onMount(() => {
    const refresh = () => { route = readRoute(location.hash) }
    window.addEventListener('hashchange', refresh)
    void sidebar().then((stored) => { compact = stored }).catch(report).finally(() => { sidebarPending = false })
    void browse().then((response) => {
      model = response
      document.title = 'SC Client — локальный каталог'
      return send({ op: 'snapshot' })
    }).catch(report).finally(() => { loading = false })
    return () => window.removeEventListener('hashchange', refresh)
  })

  $effect(() => {
    if (status.state !== 'playing') return
    const timer = window.setTimeout(() => void send({ op: 'snapshot' }), 250)
    return () => window.clearTimeout(timer)
  })

  $effect(() => {
    if (route.kind !== 'search') return
    const term = query.trim()
    hits = []
    searched = false
    if (!term) return
    let active = true
    const timer = window.setTimeout(() => {
      void search(term).then((matches) => {
        if (active) {
          hits = matches
          searched = true
        }
      }).catch((reason: unknown) => { if (active) report(reason) })
    }, 110)
    return () => { active = false; window.clearTimeout(timer) }
  })

  async function toggleSidebar() {
    if (sidebarPending) return
    sidebarPending = true
    try { compact = await sidebar(!compact) }
    catch (reason) { report(reason) }
    finally { sidebarPending = false }
  }
  function report(reason: unknown) { error = String(reason) }

  function send(action: Action) {
    pending = pending.then(async () => {
      if (action.op !== 'snapshot') error = ''
      const response = await transport(action)
      if (response.state === 'stopped') lastPlayed = null
      if (response.current !== null && response.state === 'playing'
        && (response.current !== lastPlayed || action.op === 'select' || action.op === 'play_collection')) {
        const track = model.tracks[response.current]
        if (track) history = [track.id, ...history.filter((entry) => entry !== track.id)]
        lastPlayed = response.current
      }
      status = response
    }).catch(report)
    return pending
  }

  function playTrack(track: Track) {
    const index = model.tracks.findIndex((item) => item.id === track.id)
    if (index >= 0) void send({ op: 'select', index })
  }
  function collectionTracks(ids: string[]): Track[] {
    return ids.flatMap((entry) => model.tracks.filter((track) => track.id === entry))
  }

  function playCollection(ids: string[], shuffled: boolean) {
    const indices = collectionTracks(ids).map((track) => model.tracks.findIndex((entry) => entry.id === track.id))
    if (indices.length) void send({ op: 'play_collection', indices, shuffled })
  }

  function toggleLike(id: string) {
    likes = likes.includes(id) ? likes.filter((liked) => liked !== id) : [...likes, id]
  }

  function moveTrack(playlistId: string, from: string, destination: number) {
    const playlist = model.playlists.find((entry) => entry.id === playlistId)
    if (!playlist) return
    const ids = [...(playlistOrder[playlistId] ?? playlist.track_ids)]
    const source = ids.indexOf(from)
    if (source < 0 || destination < 0 || destination >= ids.length || source === destination) return
    const [track] = ids.splice(source, 1)
    ids.splice(destination, 0, track)
    playlistOrder[playlistId] = ids
  }

  function artist(track: Track) {
    return model.users.find((item) => item.id === track.creator_id)?.display_name ?? 'Демо-автор'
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
      <a href="#/settings" title="Настройки" aria-label="Настройки" aria-current={route.kind === 'settings' ? 'page' : undefined}>
        <Icon name="settings" /><span>Настройки</span>
      </a>
    </div>
  </aside>

  <div class="content">
    <header class="topbar">
      <button class="icon" type="button" aria-label="Назад" title="Назад" onclick={() => window.history.back()}><Icon name="back" /></button>
      <span class="offline"><i></i>{native ? 'Офлайн' : 'Браузерный макет'}</span>
    </header>
    <main>
      <h1>{heading}</h1>
      {#if error}<p class="notice" role="alert">{error}</p>{/if}
      {#if route.kind === 'home'}
        <div class="feature">
          <div class="feature-art" aria-hidden="true"><i></i><i></i><i></i></div>
          <div>
            <h2>Демонстрационные треки</h2>
            <p>Локальный каталог и беззвучный плеер. Подключение к SoundCloud отсутствует.</p>
            <a class="pill" href="#/library/overview">Открыть медиатеку</a>
          </div>
        </div>
        <h2 class="section-title">В каталоге</h2>
        {@render trackList(model.tracks)}
      {:else if route.kind === 'feed'}
        <p class="description">Записи из локального каталога.</p>
        {@render trackList([...model.tracks].reverse())}
      {:else if route.kind === 'library'}
        <nav class="tabs" aria-label="Разделы медиатеки">
          {#each tabs as tab}
            <a href={'#/library/' + tab.toLowerCase()} aria-current={route.tab === tab ? 'page' : undefined}>{tab}</a>
          {/each}
        </nav>
        {#if route.tab === 'Overview'}
          {@render trackList(model.tracks)}
        {:else if route.tab === 'Likes'}
          {@render trackList(collectionTracks(likes))}
        {:else if route.tab === 'History'}
          <button class="secondary-button" type="button" disabled={!history.length}
            onclick={() => { history = [] }}>Очистить историю</button>
          {@render trackList(collectionTracks(history))}
        {:else if route.tab === 'Playlists'}
          {@render playlistList(model.playlists)}
        {:else if route.tab === 'Albums'}
          {@render albumList(model.albums)}
        {:else if route.tab === 'Following'}
          {#each model.users as user (user.id)}
            <a class="list-card" href={'#/profile/' + user.id}><Icon name="profile" />{user.display_name}</a>
          {/each}
        {:else}
          <p class="notice">Для этого раздела пока нет синтетических данных.</p>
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
        {#if searched}
          {#each visibleHits as hit (hit.item.id)}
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
        <p class="description">Синтетические данные</p>
        {@render trackList([selectedTrack])}
      {:else if route.kind === 'playlist' && selectedPlaylist}
        {@const ids = playlistOrder[selectedPlaylist.id] ?? selectedPlaylist.track_ids}
        <p class="description">Демонстрационный плейлист. Порядок сохраняется до закрытия окна.</p>
        <div class="local-actions">
          <button class="pill" type="button" disabled={!ids.length}
            onclick={() => playCollection(ids, false)}>Воспроизвести плейлист</button>
          <button class="secondary-button" type="button" disabled={!ids.length}
            onclick={() => playCollection(ids, true)}>Перемешать плейлист</button>
        </div>
        {@render trackList(collectionTracks(ids), selectedPlaylist.id)}
      {:else if route.kind === 'album' && selectedAlbum}
        <p class="description">Демонстрационный альбом</p>
        {@render trackList(collectionTracks(selectedAlbum.track_ids))}
      {:else if route.kind === 'profile' && selectedUser}
        <p class="description">Демонстрационный профиль</p>
        {@render trackList(model.tracks.filter((track) => track.creator_id === selectedUser?.id))}
      {:else if route.kind === 'settings'}
        <SourcePanel />
        <div class="notice">
          <h2>Звук</h2>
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
        {#each queueIndices as index (index)}
          {@const track = model.tracks[index]}
          <li><button type="button" class:current={status.current === index} onclick={() => playTrack(track)}>{track.title}</button></li>
        {/each}
      </ol>
    </aside>
  {/if}

  <footer class="player" aria-label="Плеер">
    <div class="now">
      <span class="art"><Icon name="audio" /></span>
      <div>
        <strong>{now?.title ?? 'Выберите трек'}</strong>
        <span>{status.state === 'playing' ? 'Демо · воспроизведение' : status.state === 'paused' ? 'Демо · пауза' : 'Демо-режим'}</span>
      </div>
    </div>
    <div class="controls">
      <div class="transport">
        <button class="icon" type="button" aria-label="Перемешать" title="Перемешать" aria-pressed={status.shuffled}
          onclick={() => void send({ op: 'shuffle', enabled: !status.shuffled })}><Icon name="shuffle" /></button>
        <button class="icon" type="button" aria-label="Предыдущий" title="Предыдущий"
          onclick={() => void send({ op: 'prev' })}><Icon name="prev" /></button>
        <button class="icon play" type="button" aria-label={status.state === 'playing' ? 'Пауза' : 'Воспроизвести'}
          title={status.state === 'playing' ? 'Пауза' : 'Воспроизвести'}
          onclick={() => void send({ op: 'toggle' })}><Icon name={status.state === 'playing' ? 'pause' : 'play'} /></button>
        <button class="icon" type="button" aria-label="Следующий" title="Следующий"
          onclick={() => void send({ op: 'next' })}><Icon name="next" /></button>
        <button class="icon repeat" type="button" aria-label={'Повтор: ' + repeatLabels[status.repeat]}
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
      <input type="range" aria-label="Громкость демо-плеера" min="0" max="1" step="0.05" value={status.volume}
        onchange={(event) => void send({ op: 'volume', volume: event.currentTarget.valueAsNumber })} />
      <button class="icon" type="button" aria-label="Очередь" title="Очередь" aria-expanded={queueOpen}
        onclick={() => { queueOpen = !queueOpen }}><Icon name="queue" /></button>
    </div>
  </footer>
</div>

{#snippet trackList(tracks: Track[], playlistId: string | undefined = undefined)}
  {#if tracks.length}
    <ul class="tracks">
      {#each tracks as track, index (track.id)}
        <li draggable={Boolean(playlistId)}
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
          <button class="track-play" type="button" aria-label={'Воспроизвести ' + track.title}
            onclick={() => playTrack(track)}><Icon name="play" /></button>
          <div class="track-name">
            <a href={'#/track/' + track.id}>{track.title}</a>
            <a class="secondary" href={'#/profile/' + track.creator_id}>{artist(track)}</a>
          </div>
          <span class="track-duration">{format(track.duration_ms)}</span>
          <button class="icon like" type="button" aria-label={'Лайк ' + track.title}
            aria-pressed={likes.includes(track.id)} onclick={() => toggleLike(track.id)}>
            <span aria-hidden="true">{likes.includes(track.id) ? '♥' : '♡'}</span>
          </button>
          {#if playlistId}
            <button class="icon" type="button" disabled={index === 0}
              aria-label={'Поднять ' + track.title} onclick={() => moveTrack(playlistId, track.id, index - 1)}>↑</button>
            <button class="icon" type="button" disabled={index === tracks.length - 1}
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
  {/each}
{/snippet}

{#snippet albumList(albums: Catalog['albums'])}
  {#each albums as album (album.id)}
    <a class="list-card" href={'#/album/' + album.id}><Icon name="library" />{album.title}</a>
  {/each}
{/snippet}
