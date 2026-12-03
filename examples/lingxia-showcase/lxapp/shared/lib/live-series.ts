/** A bounded random walk in 0..1, one sample every 100 ms, for the View lab's live trace. */
export async function* liveSeries(): AsyncGenerator<number, void> {
  let value = 0.5;
  for (let i = 0; i < 3000; i++) {
    await new Promise<void>(resolve => setTimeout(resolve, 100));
    value = Math.min(1, Math.max(0, value + (Math.random() - 0.5) * 0.12));
    yield Math.round(value * 1000) / 1000;
  }
}
