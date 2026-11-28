function effectiveScript(tag) {
  const parts = String(tag ?? "").toLowerCase().split(/[-_]/);
  const lang = parts[0];
  let script = null;
  let region = null;
  for (let i = 1; i < parts.length; i++) {
    const p = parts[i];
    if (!script && !region && /^[a-z]{4}$/.test(p)) script = p;
    else if (!region && (/^[a-z]{2}$/.test(p) || /^\d{3}$/.test(p))) region = p;
  }
  if (script) return script;
  if (lang === "zh") {
    if (region === "tw" || region === "hk" || region === "mo") return "hant";
    if (region === "cn" || region === "sg" || region === "my") return "hans";
  }
  return null;
}

// A component library's word in Logic, as `packageText` in a View reads it: the lxapp's override in
// that language's catalogue (looked up natively), else the package's language, else its source.
export function packageText(words, key, args, language) {
  if (typeof language !== "string" || !language) throw new TypeError(`packageText('${key}'): pass the caller's language`);
  const own = globalThis.__lingxiaAppText?.(key, language, JSON.stringify(args ?? {}));
  if (typeof own === "string") return own;
  const lower = language.toLowerCase();
  const tags = Object.keys(words.languages);
  let tag = tags.find(t => t.toLowerCase() === lower);
  if (!tag) {
    const primary = lower.split(/[-_]/)[0];
    const wantScript = effectiveScript(lower);
    let bestScore = -1;
    for (const cand of tags) {
      const candLower = cand.toLowerCase();
      if (candLower.split(/[-_]/)[0] !== primary) continue;
      const candScript = effectiveScript(candLower);
      if (wantScript && candScript && wantScript !== candScript) continue;
      const score = wantScript && candScript && wantScript === candScript ? 2 : 1;
      if (score > bestScore) { bestScore = score; tag = cand; }
    }
  }
  tag ??= words.source;
  const message = words.languages[tag]?.[key] ?? words.languages[words.source]?.[key];
  if (!message) throw new Error(`packageText: no package word '${key}'`);
  const text = message(args ?? {}, words.formatter(tag));
  return Array.isArray(text) ? text.join("") : String(text);
}
