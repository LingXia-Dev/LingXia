// A rebuilt presenter can pass the next interaction after a device loss.
// Keep the incident on its original case, without copying device logs into summaries.
export function deviceHealth(report) {
  const incidents = [];
  function record(id, event) {
    if (event.expected || event.opted_out || event.late) return;
    let kind = event.kind;
    if (kind === 'error_log' && event.source === 'Native') {
      if (/^VIEW_GPU_LOST:|^Device with .+ label lost at |Device is lost\b/.test(event.message)) kind = 'gpu_lost';
      else if (/^RUST PANIC/.test(event.message)) kind = 'native_panic';
    }
    incidents.push({ id, kind, runMs: event.run_ms, gapMs: event.gap_ms });
  }
  for (const item of report.cases ?? []) {
    const health = item.page_health;
    if (health?.dropped) incidents.push({ id: item.id, kind: 'events_dropped', count: health.dropped });
    for (const event of health?.events ?? []) record(item.id, event);
  }
  for (const { after, event } of report.page_health?.outside ?? []) record(after ? 'after ' + after : 'before tests', event);
  return incidents;
}
