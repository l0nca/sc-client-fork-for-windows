<script lang="ts">
  let { name }: { name: string } = $props()
  const paths: Record<string, string> = {
    home: 'M3 11l9-7 9 7v9H4v-9m5 9v-6h6v6',
    feed: 'M5 5h14v14H5zM8 10h8m-8 4h6',
    library: 'M4 5v14m5-14v14m4-13 5-2 5 14-5 2z',
    search: 'M15.5 15.5l5 5M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Z',
    profile: 'M4 21c0-7 16-7 16 0M12 12a4 4 0 1 1 0-8 4 4 0 0 1 0 8Z',
    menu: 'M4 5h16v14H4zm6 0v14',
    back: 'm14 6-6 6 6 6',
    play: 'm9 5 11 7-11 7z',
    pause: 'M9 5v14m6-14v14',
    next: 'm6 6 9 6-9 6zm12 0v12',
    prev: 'm18 6-9 6 9 6zM6 6v12',
    shuffle: 'M3 6h3l12 12h3m-4-4 4 4-4 4M3 18h3l4-4m4-4 4-4h3m-4-4 4 4-4 4',
    repeat: 'M17 3l4 4-4 4M3 11V9c0-1 1-2 2-2h16M7 21l-4-4 4-4m14 0v2c0 1-1 2-2 2H3',
    volume: 'M4 9v6h4l5 4V5L8 9H4m12 0a4 4 0 0 1 0 6m2-9a8 8 0 0 1 0 12',
    queue: 'M4 6h16M4 12h16M4 18h10',
    settings: 'M4 7h16m-16 10h16M9 4v6m6 4v6',
    audio: 'M4 12h2m2-6v12m4-15v18m4-15v12m2-6h2',
  }
</script>

<svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor"
  stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name] ?? paths.audio} />
</svg>
