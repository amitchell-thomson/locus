// Answers: his margin questions from the reMarkable, answered by locus (spec A), with Understood and Still unclear.
{ const call = connector.call, json = t => { try { const x = typeof t === "string" ? JSON.parse(t) : t; return typeof x === "object" ? x : null; } catch {} }, inner = d => (d && Object.keys(d).join() === "result" ? json(d.result) : null); connector.call = async (tool, input) => { const r = await call(tool, input), d = inner(r.data) ?? json(r.text) ?? (r.text[0] === "{" ? json("[" + r.text.replace(/\}\s*\n\{/g, "},{") + "]") : null) ?? r.data; return { text: r.text, data: d?.result === null && Object.keys(d).length === 1 ? null : inner(d) ?? d }; }; }

// from parts.js, as it is
const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const system = ({ ground = { light: "#FFFFFF", dark: "#1F1F1F" }, well = { light: "#F4F4F4", dark: "#2C2C2C" }, ink = { light: "#1A1A1A", dark: "#EFEFEF" }, gray = { light: "#1A1A1AB3", dark: "#EFEFEFB3" }, accent = ink, muted = { light: "#1A1A1A9E", dark: "#EFEFEF8C" } } = {}) => {
  const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: ink, lineLimit: 1, ...o }), pill = (label, color, { icon, font = 15, ...o }) => HStack({ spacing: 6, clip: "capsule", ...o }, icon ? Icon(icon, { font: 17, weight: "semibold", color }) : null, t(label, font, "semibold", { color, padding: { trailing: icon ? 4 : 0 } }));
  return { ground, well, ink, gray, accent, muted, t, second: (s, font = 15, o = {}) => t(s, font, "regular", { color: gray, ...o }),
    main: (label, action, args, o) => Button({ action, args, hidden: o?.hidden }, pill(label, ground, { height: 40, padding: { horizontal: 16 }, background: ink, ...o, hidden: undefined })),
    quiet: (label, action, args, o) => Button({ action, args, hidden: o?.hidden }, pill(label, ink, { height: 32, padding: { horizontal: 12 }, border: { color: { color: ink, opacity: 0.2 }, width: 1 }, ...o, hidden: undefined })),
    round: (icon, label, action, args, o) => Button({ action, args, hidden: o?.hidden }, Icon(icon, { label, font: 17, color: gray, width: 32, height: 32, ...o, hidden: undefined })),
    tile: (name, o = {}) => Icon(name, { font: 20, color: accent, width: 36, height: 36, background: well, cornerRadius: 12, ...o }),
    hero: (label, value, font = 34, o = {}) => VStack({ align: "leading", spacing: 2 }, t(label, 15, "regular", { color: gray }), t(value, font, "bold", { contentTransition: "numericText", accentable: true, ...o })),
    pair: (title, line, font = 15, o = {}) => VStack({ align: "leading", spacing: font > 13 ? 6 : 4, maxWidth: "infinity", frameAlign: "leading" }, t(title, font, "semibold", o), line ? t(line, font, "regular", { color: gray, ...o }) : null),
    chip: (value, font = 15, o = {}) => t(value, font, "bold", { color: ground, background: accent, cornerRadius: 10, height: 36, padding: { horizontal: 8 }, ...o }),
    box: (o, ...kids) => VStack({ align: "leading", spacing: 6, padding: 12, background: well, cornerRadius: 16, ...o }, kids),
    root: { containerBackground: { linear: [ground, ground] }, tint: accent, color: ink, lineGap: 3, padding: 4, ...FULL } }; };
const count = (n, one, many = one + "s") => n + " " + (+n === 1 ? one : many);

const BLUE = "#89B4FA";
const { t, second, main, quiet, round, tile, muted, root } = system({ ground: "#121214", well: "#232326", ink: "#FFFFFF", gray: "#FFFFFFB3", muted: "#FFFFFF8C", accent: BLUE });
const LEFT = { maxWidth: "infinity", frameAlign: "leading" }, P = { privacy: true };
const OWN = "From Claude (not from your sources):";
const str = v => (typeof v === "string" ? v.trim() : "");

const read = async (ctx, tool, input) => { const s = ctx.state; if (s.byTap && !ctx.isTap) return null; if (s.tapUntil > ctx.now) input = s.tapInput; try { const r = await connector.call(tool, input); if (s.tapInput && !s.tapUntil) s.byTap = s.tapInput = null; s.tapUntil = 0; return s.byTap && !r.text && !r.data ? null : r; } catch (e) { if (e.confirm) { s.tapUntil = ctx.now + 20000; s.tapInput = input; } else if (!e.message.endsWith("only in an action, after a tap")) throw e; s.byTap = true; return null; } };

// The answer as pages that fit the family: the sourced part first, then Claude's own, each page one kind.
const CAP = { small: 0, medium: 56, large: 160, extraLarge: 420, extraWide: 330 };
function pages(x, f) {
  const cap = CAP[f] ?? 230, out = [];
  const pack = (text, own) => { let cur = ""; for (const s of text.split(/(?<=[.?!])\s+/)) { if (cur && (cur + " " + s).length > cap) { out.push({ own, text: cur }); cur = s; } else cur = cur ? cur + " " + s : s; } if (cur) out.push({ own, text: cur }); };
  if (x.ans) pack(x.ans, false);
  if (x.own) pack(x.own, true);
  return out.length ? out : [{ own: false, text: "" }];
}
const cur = s => s.items[Math.min(s.i, s.items.length - 1)] ?? null;
const pageOf = (ctx, x) => { const p = pages(x, ctx.family); return { list: p, n: Math.min(ctx.state.part?.[ctx.family] ?? 0, p.length - 1) }; };
const armedOn = (s, now, act) => s.armed && s.armed.until > now && s.armed.act === act;

async function mark(ctx, act) {
  const s = ctx.state, x = ctx.family === "small" ? cur(s) : s.items.find(y => y.id === s.open?.[ctx.family]);
  if (!x) return;
  let r;
  try { r = await connector.call("answer_mark", { answer_id: x.id, action: act }); } catch (e) { if (!e.confirm) throw e; s.armed = { act, until: ctx.now + 20000 }; return; }
  if (/^Refused/.test(r.text || "")) throw new Error(r.text.slice(0, 200));
  s.armed = null; s.last = { act, item: x }; s.items = s.items.filter(y => y.id !== x.id); s.part = {}; s.open = {};
  s.counts.open = Math.max(0, (s.counts.open || 1) - 1); if (act === "unclear") s.counts.unclear = (s.counts.unclear || 0) + 1;
  if (s.i >= s.items.length) s.i = 0;
}

widget = {
  layout: 2,
  initialState: { items: [], i: 0, open: {}, part: {}, counts: {}, last: null, armed: null, at: 0, byTap: null, tapUntil: 0, tapInput: null },
  refreshMinutes: 30,
  async load(ctx) {
    const r = await read(ctx, "answers", { state: "open", limit: 20 });
    if (!r) return;
    const d = r.data, s = ctx.state;
    if (!d || typeof d !== "object" || !Array.isArray(d.answers) || typeof d.counts !== "object") throw new Error("locus sent no answers");
    const was = cur(s)?.id;
    s.items = d.answers.filter(a => a && a.id != null && str(a.answer)).slice(0, 20).map(a => {
      const full = str(a.answer), k = full.indexOf(OWN), own = str(a.own) || (k >= 0 ? full.slice(k + OWN.length).trim() : "");
      return { id: a.id, q: str(a.question) || "Your question", line: str(a.line).slice(0, 240), doc: str(a.doc) || "Your reading", page: a.page ?? null,
        ans: (k >= 0 ? full.slice(0, k) : own ? "" : full).trim().slice(0, 1400), own: own.slice(0, 1400),
        src: (Array.isArray(a.sources) ? a.sources : []).map(x => str(x?.title)).filter(Boolean).slice(0, 3) };
    });
    s.counts = { open: +d.counts.open || 0, pending: +d.counts.pending || 0, unclear: +d.counts.unclear || 0 };
    const k = s.items.findIndex(x => x.id === was);
    s.i = k >= 0 ? k : 0; if (k < 0) s.part = {};
    s.at = ctx.now;
  },
  timeline(ctx) { const s = ctx.state; return [s.armed?.until, s.tapUntil].filter(x => x > ctx.now).sort((a, b) => a - b).map(at => ({ at, state: at === s.tapUntil ? { tapUntil: 0 } : { armed: null } })); },
  actions: {
    refresh(ctx) { ctx.isTap = true; return widget.load(ctx); },
    understood(ctx) { return mark(ctx, "understood"); },
    unclear(ctx) { return mark(ctx, "unclear"); },
    next(ctx) { const s = ctx.state; if (s.items.length) { s.i = (s.i + 1) % s.items.length; s.part = {}; } },
    open(ctx, a) { const s = ctx.state; if (s.items.some(y => y.id === a.id)) { s.open = { ...s.open, [ctx.family]: a.id }; s.part = {}; } },
    close(ctx) { ctx.state.open = { ...ctx.state.open, [ctx.family]: null }; },
    more(ctx) { const s = ctx.state, x = ctx.family === "small" ? cur(s) : s.items.find(y => y.id === s.open?.[ctx.family]); if (!x) return; const n = pages(x, ctx.family).length; s.part = { ...s.part, [ctx.family]: ((s.part?.[ctx.family] ?? 0) + 1) % n }; },
    async undo(ctx) { const s = ctx.state, l = s.last;
      if (!l) return;
      try { await connector.call("answer_mark", { answer_id: l.item.id, action: "reopen" }); } catch (e) { if (!e.confirm) throw e; s.armed = { act: "undo", until: ctx.now + 20000 }; return; }
      s.armed = null; s.items = [l.item, ...s.items.filter(y => y.id !== l.item.id)]; s.i = 0; s.part = {}; s.last = null;
      s.counts.open = (s.counts.open || 0) + 1; if (l.act === "unclear") s.counts.unclear = Math.max(0, (s.counts.unclear || 1) - 1); },
  },
  leftOut: { small: ["unclear", "more", "refresh", "open", "close"], medium: ["next"], large: ["next"], extraLarge: ["next"] },
  render(ctx) {
    const s = ctx.state, f = ctx.family, now = ctx.now, small = f === "small", n = s.items.length;
    const undo = o => round("arrow-bend-up-left", armedOn(s, now, "undo") ? "Tap again to undo" : "Undo", "undo", {}, { hidden: !s.last, color: armedOn(s, now, "undo") ? BLUE : undefined, ...o });
    const again = o => s.tapUntil > now ? Button({ action: "refresh" }, t("Tap again", 13, "semibold", { padding: { horizontal: 10 }, height: 32, background: "#232326", clip: "capsule" }))
      : round("arrow-clockwise", "Refresh", "refresh", {}, o);
    const ok = (font, h, w, word = "Understood") => (armedOn(s, now, "understood") ? quiet : main)(armedOn(s, now, "understood") ? "Tap again" : word, "understood", {}, { height: h, font, width: w, padding: 0 });
    const no = (font, h, w, word = "Still unclear") => quiet(armedOn(s, now, "unclear") ? "Tap again" : word, "unclear", {}, { height: h, font, width: w, padding: 0 });
    const where = y => y.doc + (y.page ? ", p. " + y.page : "");

    // Before the first load, or while it waits for its second tap: one button.
    if ((!s.at && s.byTap) || s.tapUntil > now)
      return VStack({ ...root, spacing: 8, align: "leading" }, t("Answers", 17, "semibold", LEFT), second(small ? "Margin questions" : "Your margin questions, answered", 13, { lineLimit: 2, ...LEFT }), Spacer(),
        Button({ action: "refresh", maxWidth: "infinity" }, t(s.tapUntil > now ? "Tap again" : "Load", 15, "semibold", { color: "#121214", maxWidth: "infinity", height: 36, background: BLUE, clip: "capsule" })));

    if (!n) {
      const note = s.counts.pending ? count(s.counts.pending, "question") + " being answered" : "Write a question in a margin";
      return VStack({ ...root, spacing: 4, align: "leading" }, HStack({ align: "top", spacing: 8, maxWidth: "infinity" }, tile("check-circle", { style: "duotone", fill: { color: BLUE, opacity: 0.35 } }), Spacer(), undo(), small && !s.byTap ? null : again({ frameAlign: "trailing" })),
        Spacer(), t(s.at ? "All answered" : "Answers", small ? 17 : 28, "bold", { color: BLUE, accentable: true, ...LEFT }), second(note, 13, { lineLimit: 2, ...LEFT }));
    }

    const x = small ? cur(s) : s.items.find(y => y.id === s.open?.[f]);
    const q = (y, font, lines, o) => t(y.q, font, "semibold", { ...P, lineLimit: lines, ...LEFT, ...o });
    if (small)
      return VStack({ ...root, spacing: 4, align: "leading" },
        HStack({ align: "top", spacing: 0, maxWidth: "infinity" }, t(count(n, "answer"), 15, "bold", { color: BLUE, accentable: true, ...LEFT }), s.byTap ? again() : undo()),
        q(x, 13, 3), Spacer({ minLength: 0 }), HStack({ spacing: 0, margin: { bottom: -4, horizontal: -4 } }, ok(13, 36, 94, "Got it"), Spacer({ minLength: 0 }), round("caret-right", "Next answer", "next", {}, { hidden: n < 2 })));

    // The list: one row per question, a blue question mark at its start like a mark in a margin; a tap opens its answer.
    if (!x) {
      const big = f === "extraLarge" || f === "extraWide", rows = f === "medium" ? 2 : f === "large" ? 5 : f === "extraWide" ? 5 : 8, H = 40, h = Math.floor((ctx.height - 40 - H) / rows);
      const row = y => Button({ action: "open", args: { id: y.id }, maxWidth: "infinity" }, HStack({ spacing: 10, height: h, ...LEFT },
        Icon("question", { font: 17, style: "fill", color: BLUE, label: "Question" }),
        VStack({ align: "leading", spacing: 2, ...LEFT }, q(y, 13, 2, { textAlign: "leading" }), f === "medium" ? null : second(where(y), 13, { ...P, ...LEFT }))));
      return ZStack({ align: "topTrailing", ...root },
        List({ id: "answers", spacing: 0 }, Header({ height: H, align: "center", padding: { trailing: 72 } }, t(count(n, "answer"), 17, "semibold", { color: BLUE, accentable: true, contentTransition: "numericText", minScale: 0.8, ...LEFT })), s.items.map(row)),
        HStack({ spacing: 8, height: H }, undo(), again({ frameAlign: "trailing" })));
    }

    // One answer, opened from the list.
    const pg = pageOf(ctx, x), page = pg.list[pg.n];
    const back = round("caret-left", "Back to the questions", "close", {}, { frameAlign: "leading" });
    const more = round("caret-down", "More of the answer", "more", {}, { hidden: pg.list.length < 2 });
    const body = (font, lines) => VStack({ align: "leading", spacing: 2, ...LEFT },
      page.own ? t("From Claude, not from your sources", 13, "semibold", { color: muted, ...LEFT }) : null,
      t(page.text || "No text in this answer", font, "regular", { ...P, lineLimit: page.own ? lines - 1 : lines, ...LEFT }));
    if (f === "medium")
      return VStack({ ...root, spacing: 6, align: "leading" },
        HStack({ spacing: 4, align: "top", margin: { top: -4, leading: -4 } }, back, q(x, 13, 2, { color: BLUE })), body(13, 2), Spacer({ minLength: 0 }),
        HStack({ spacing: 8, margin: { bottom: -4, horizontal: -4 } }, ok(13, 36, 104), no(13, 36, 88, "Unclear"), Spacer({ minLength: 0 }), more));
    const asked = lines => VStack({ align: "leading", spacing: 6, ...LEFT }, q(x, 15, lines, { color: BLUE, accentable: true }), second(where(x), 13, { ...P, ...LEFT }),
      x.line ? t("\u201C" + x.line + "\u201D", 13, "regular", { ...P, color: muted, lineLimit: 2, ...LEFT }) : null);
    const top = HStack({ spacing: 8, height: 32, margin: { top: -4, leading: -4 } }, back, second(count(n, "answer") + " waiting", 15, LEFT));
    const buttons = HStack({ spacing: 8, margin: { bottom: -4, horizontal: -4 } }, ok(15, 40, 122), no(15, 32, 132), Spacer({ minLength: 0 }), more);
    const sources = k => x.src.length && !page.own ? VStack({ align: "leading", spacing: 2, ...LEFT }, t("Sources", 13, "semibold", { color: muted }), x.src.slice(0, k).map(y => second(y, 13, { ...P, ...LEFT }))) : null;
    if (f === "extraWide")
      return HStack({ ...root, spacing: 32, align: "top" },
        VStack({ spacing: 12, ...FULL, frameAlign: "topLeading" }, top, asked(5), Spacer({ minLength: 0 }), buttons),
        VStack({ spacing: 12, ...FULL, frameAlign: "topLeading" }, body(15, 12), Spacer({ minLength: 0 }), sources(2)));
    if (f === "extraLarge")
      return VStack({ ...root, spacing: 14, align: "leading" }, top, asked(4), body(15, 12), Spacer({ minLength: 0 }), sources(3), buttons);
    return VStack({ ...root, spacing: 12, align: "leading" }, top, asked(3), body(15, 5), Spacer({ minLength: 0 }), buttons);
  },
  extraWide: ctx => widget.render(ctx),
};
