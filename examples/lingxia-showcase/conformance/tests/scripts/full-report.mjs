// Both device coverage checks require a complete run, including its run-level outcome.
export const platforms = ['android', 'ios', 'harmony', 'macos', 'windows'];

export function fullReportProblem(report) {
  if (report.partial !== false) return 'a partial report';
  if (report.filtered !== false) return 'a filtered selection run';
  if (!Array.isArray(report.cases) || !report.cases.length || report.total !== report.cases.length
    || report.error || report.run_errors?.length || (report.state && report.state !== 'passed')
    || ['failed', 'timeout', 'xpass'].some(key => report[key] > 0)
    || report.cases.some(c => !['passed', 'skipped', 'xfail'].includes(c.status))
    || !report.cases.some(c => c.status === 'passed')) return 'an empty or failing run';
  if (report.cases.some(c => c.flaky || c.attempts?.length > 1)) return 'a flaky run';
  if (!platforms.includes(String(report.meta?.platform).toLowerCase())) return 'an unknown platform';
}
