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

function readScopeLanguage() {
  const lx = typeof __lx_scope__ !== "undefined" ? __lx_scope__ : globalThis.lx;
  try {
    return lx?.app?.language?.get?.();
  } catch (error) {
    if (error && typeof error === "object" && error.code === "E_NOT_SUPPORTED") return undefined;
    throw error;
  }
}

// A component library's word in Logic, as `packageText` in a View reads it: the lxapp's override in
// that language's catalogue (looked up natively), else the package's language, else its source.
export function packageText(words, key, args, language) {
  const resolved = language === undefined ? readScopeLanguage() : language;
  if (typeof resolved !== "string" || !resolved) {
    throw new TypeError(`packageText('${key}'): pass the caller's language or configure lx.app.language`);
  }
  const own = globalThis.__lingxiaAppText?.(key, resolved, JSON.stringify(args ?? {}));
  if (typeof own === "string") return own;
  const lower = resolved.toLowerCase();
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
