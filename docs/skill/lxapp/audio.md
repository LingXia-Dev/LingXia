# Audio

Playing and recording in Logic. Members, options and errors: `lingxia api lx.audio`.

## Playback

- Logic plays (`lx.audio`); a View page has no `<audio>`: it draws `player.state`
  (`follow: { audio: player.state }`) and calls play/pause actions.
- A player made in a shared module without `signal` serves every page; with
  `signal: page.signal` it ends with the page.
- Foreground only: it pauses when the lxapp hides (`onInterruption`), `play()`
  while hidden rejects `E_INVALID_STATE` (`'appHidden'`), and nothing resumes on its own.
- A command replaced by a later one rejects `E_ABORT`; ignore it.

## Voice recording

`lx.audio.record()` returns the recording at once; `state.phase` is `opening`
through the permission prompt, then `recording`, then `ended`. The host turns it
on with [`capabilities.audioRecord`](../app/project.md#capabilities); check
`lx.supports('audio.record')`.

```ts
setup(page) {
  let rec: AudioRecording | undefined

  async function send(path: string) {                  // also the "Send again" button
    try {
      const { ok } = await lx.network.upload(url, { path, field: 'audio', type: 'audio/wav' }).result
      page.set({ unsent: ok ? '' : path })
    } catch {
      page.set({ unsent: path })
    }
  }

  return {
    actions: {
      send,
      async press() {
        if (rec) return
        page.set({ denied: false, failed: false })
        const mine = rec = lx.audio.record({ signal: page.signal })   // leaving the page discards it
        mine.state.watch(({ phase, level }) => page.set({ phase, level }))
        try {
          const clip = await mine.result               // WAV in lx://temp, gone when the lxapp closes
          await send(clip.path)
        } catch (error) {
          if (isLxError(error, 'E_PERMISSION_DENIED')) page.set({ denied: true })
          else if (!isLxError(error, 'E_ABORT')) page.set({ failed: true })
        } finally {
          if (rec === mine) rec = undefined            // refused, or ended by itself
        }
      },
      release() { rec?.stop(); rec = undefined },      // `cancel()` discards
      openSettings() { return lx.device.permission.openSettings('microphone') },
    },
  }
}
```

- Once refused, the system may not prompt again: when `denied`, show a button that
  opens the settings. On Windows only `record()` itself tells whether it is denied.
- A call, hiding the app, an unplugged microphone or `maxDurationMs` (60 s by
  default) ends the recording and keeps the clip; `clip.endedBy` says which.
- Players pause while it records; only those with `resumeAfterInterruption` resume.
  One recording at a time in the app: another is refused while one is live, and waits for one that is ending.

## Live recognition

Stream the microphone over a [WebSocket](./core.md#websockets). The recording
outlives the socket, so a lost connection falls back to the finished clip.

```ts
async function listen() {
  const rec = lx.audio.record({ signal: page.signal })
  rec.result.catch(() => {})                           // handled below, once the socket is done
  stop = () => rec.stop()                              // for your Stop button
  let heard = false
  try {
    const socket = await lx.network.webSocket(asrUrl, { signal: page.signal })
    const upload = async () => {
      for await (const chunk of rec.chunks) await socket.send(chunk)   // 100 ms of 16-bit mono PCM
      await socket.send('end')                         // what your server takes as the end
    }
    void upload().catch(() => socket.close())          // the recording failed or was canceled
    for await (const message of socket.messages) page.set({ text: String(message) })
    heard = true
    rec.stop()                                         // the server may end first
  } catch {}                                           // the recording goes on without the socket
  try {
    const clip = await rec.result
    if (!heard) page.set({ text: await transcribeFile(clip.path) })
  } catch (error) {
    if (!isLxError(error, 'E_ABORT')) page.set({ failed: true })
  }
}
```

- `chunks` starts at the first sample even when read late.
- Keep a recognition service's credentials on your server.
