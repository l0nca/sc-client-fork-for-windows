import type { Action, ResolvedStream, Track, Transport } from './bridge'
import { expiredOAuth } from './oauth-error'

const failed = 'SoundCloud — не удалось воспроизвести трек. Выберите другой или повторите попытку.'

// The renderer only receives a short-lived CDN URL. No API credentials, downloads or media cache.
function audioOutput() {
  const audio = new Audio()
  let release: (() => void) | undefined
  let broken = false
  audio.onerror = () => { broken = true }
  function stop() {
    audio.pause()
    release?.()
    release = undefined
    audio.removeAttribute('src')
    audio.load()
    broken = false
  }
  return {
    audio, stop, failed: () => broken || Boolean(audio.error),
    async start(url: string) {
      const { default: Hls } = await import('hls.js/light')
      if (!Hls.isSupported()) {
        if (!audio.canPlayType('application/vnd.apple.mpegurl')) throw failed
        audio.src = url
        await audio.play()
        return
      }
      const hls = new Hls({ enableWorker: false, maxBufferLength: 25, backBufferLength: 10 })
      release = () => hls.destroy()
      await new Promise<void>((resolve, reject) => {
        const timeout = window.setTimeout(() => reject(failed), 20000)
        hls.on(Hls.Events.ERROR, (_, event) => {
          if (event.fatal) {
            broken = true
            clearTimeout(timeout)
            reject(failed)
          }
        })
        hls.once(Hls.Events.MANIFEST_PARSED, () => {
          void audio.play().then(resolve, () => reject(failed)).finally(() => clearTimeout(timeout))
        })
        hls.attachMedia(audio)
        hls.loadSource(url)
      })
    },
  }
}

export function playback(tracks: Track[], stream: (id: string) => Promise<ResolvedStream>, output = audioOutput()) {
  const audio = output.audio
  audio.volume = 0.2
  let base: number[] = []
  const status: Transport = {
    current: null, state: 'stopped', repeat: 'off', shuffled: false, play_order: [],
    position_ms: 0, duration_ms: 0, volume: audio.volume,
  }

  function order(shuffle: boolean, keep = false) {
    status.shuffled = shuffle
    const list = [...base]
    if (shuffle) {
      for (let n = list.length - 1; n > 0; n--) {
        const swap = Math.floor(Math.random() * (n + 1))
        ;[list[n], list[swap]] = [list[swap], list[n]]
      }
      if (keep && status.current !== null) {
        const index = list.indexOf(status.current)
        if (index >= 0) [list[0], list[index]] = [list[index], list[0]]
      }
    }
    status.play_order = list
  }

  function neighbor(delta: number) {
    const list = status.play_order
    if (status.current === null) return list[0]
    const next = list.indexOf(status.current) + delta
    return list[next] ?? (status.repeat === 'all' ? list[(next + list.length) % list.length] : undefined)
  }

  async function play(index: number) {
    if (!tracks[index]) throw failed
    output.stop()
    status.current = index
    status.duration_ms = tracks[index].duration_ms
    status.position_ms = 0
    status.state = 'stopped'
    status.audio_format = undefined
    try {
      const { url, format } = await stream(tracks[index].id)
      await output.start(url)
      status.audio_format = format
      status.state = 'playing'
    } catch (reason) {
      output.stop()
      throw typeof reason === 'string' && (reason === expiredOAuth || reason.startsWith('SoundCloud — ')) ? reason : failed
    }
  }

  async function resume() {
    try {
      await audio.play()
      status.state = 'playing'
    } catch {
      output.stop()
      status.state = 'stopped'
      throw failed
    }
  }

  async function transport(action: Action): Promise<Transport> {
    switch (action.op) {
      case 'snapshot':
        if (status.state === 'playing') {
          if (output.failed()) {
            output.stop()
            status.state = 'stopped'
            throw failed
          }
          if (audio.ended) {
            const next = status.repeat === 'one' ? status.current : neighbor(1)
            if (next == null) status.state = 'stopped'
            else await play(next)
          } else if (audio.paused) status.state = 'paused'
        }
        break
      case 'select':
        if (!tracks[action.index]) throw failed
        if (!base.includes(action.index)) {
          base = tracks.map((_, index) => index)
          order(status.shuffled)
        }
        await play(action.index)
        break
      case 'edit_queue':
      case 'play_collection':
        if (!action.indices.length || action.indices.some((i) => !tracks[i])
          || new Set(action.indices).size !== action.indices.length
          || (action.op === 'edit_queue' && status.current !== null && !action.indices.includes(status.current))) throw failed
        base = [...action.indices]
        order(action.op === 'play_collection' && action.shuffled)
        if (action.op === 'play_collection') await play(status.play_order[0])
        break
      case 'toggle':
        if (status.state === 'playing') {
          audio.pause()
          status.state = 'paused'
        } else if (status.state === 'paused') {
          await resume()
        } else {
          if (!base.length) { base = tracks.map((_, index) => index); order(status.shuffled) }
          const index = status.current ?? status.play_order[0]
          if (index !== undefined) await play(index)
        }
        break
      case 'next':
      case 'prev': {
        const index = neighbor(action.op === 'next' ? 1 : -1)
        if (index !== undefined) await play(index)
        break
      }
      case 'volume': audio.volume = Math.min(1, Math.max(0, action.volume)); break
      case 'repeat': status.repeat = action.mode; break
      case 'shuffle': order(action.enabled, true); break
      case 'seek':
        if (status.current !== null) audio.currentTime = Math.max(0, Math.min(action.position_ms, status.duration_ms)) / 1000
        break
    }
    if (Number.isFinite(audio.duration)) status.duration_ms = Math.round(audio.duration * 1000)
    status.position_ms = Math.round(audio.currentTime * 1000)
    status.volume = audio.volume
    return { ...status, play_order: [...status.play_order] }
  }
  return { transport, dispose: output.stop }
}
