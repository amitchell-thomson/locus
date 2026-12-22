// Review cards: how many are left today in a ring that fills as they are done, and the next card to turn over and grade.
{ const call = connector.call, json = t => { try { const x = typeof t === "string" ? JSON.parse(t) : t; return typeof x === "object" ? x : null; } catch {} }, inner = d => (d && Object.keys(d).join() === "result" ? json(d.result) : null); connector.call = async (tool, input) => { const r = await call(tool, input), d = inner(r.data) ?? json(r.text) ?? (r.text[0] === "{" ? json("[" + r.text.replace(/\}\s*\n\{/g, "},{") + "]") : null) ?? r.data; return { text: r.text, data: d?.result === null && Object.keys(d).length === 1 ? null : inner(d) ?? d }; }; }

const P = (light, dark) => ({ light, dark });
const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const LEFT = { maxWidth: "infinity", frameAlign: "leading" };
const GROUND = "#121214", WELL = "#232326", INK = "#FFFFFF", GRAY = "#FFFFFFB3", MUTED = "#FFFFFF8C", BLUE = "#89B4FA";
const KEEP = 6, GAP = 4;   // cards held in the widget; a failed card comes back after GAP others

const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: INK, lineLimit: 1, ...o });
const second = (s, font = 15, o = {}) => t(s, font, "regular", { color: GRAY, ...o });
const root = { containerBackground: { linear: [GROUND, GROUND] }, tint: BLUE, color: INK, lineGap: 3, padding: 4, ...FULL };
const count = (n, one, many = one + "s") => n + " " + (+n === 1 ? one : many);
const num = v => (typeof v === "number" && isFinite(v) ? v : 0);
const seven = v => (Array.isArray(v) ? v.slice(-7).map(num) : [0, 0, 0, 0, 0, 0, 0]);

// The main read goes through this, so the widget still works if the iPhone runs it only at a tap.
const read = async (ctx, tool, input) => { const s = ctx.state; if (s.byTap && !ctx.isTap) return null; if (s.tapUntil > ctx.now) input = s.tapInput; try { const r = await connector.call(tool, input); if (s.tapInput && !s.tapUntil) s.byTap = s.tapInput = null; s.tapUntil = 0; return s.byTap && !r.text && !r.data ? null : r; } catch (e) { if (e.confirm) { s.tapUntil = ctx.now + 20000; s.tapInput = input; } else if (!e.message.endsWith("only in an action, after a tap")) throw e; s.byTap = true; return null; } };

const card = c => ({ id: num(c.id), p: String(c.prompt ?? ""), a: String(c.answer ?? ""), tr: String(c.track ?? ""), ch: String(c.changed ?? ""), n: !!c.is_new });
const left = s => num(s.d?.left), done = s => num(s.d?.done);
// The cards after the one on show wait in the widget's own cache, not in its state.
const rest = () => { const q = storage.get("q", []); return Array.isArray(q) ? q : []; };
const takeNext = s => { const q = rest(); s.c = q.shift() ?? null; storage.set("q", q); s.shown = false; };

// The ring: done of done + left today. Empty but whole before the first card.
function ring(s, size, font) {
  const d = s.d, all = left(s) + done(s), part = all ? done(s) / all : 0, w = Math.max(8, Math.round(size / 7));
  return ZStack({ width: size, height: size },
    Circle({ fill: WELL, padding: w / 2 }),
    Circle({ stroke: { color: BLUE, opacity: 0.25 }, lineWidth: w }),
    Circle({ stroke: BLUE, lineWidth: w, lineCap: "round", trim: [0, Math.max(part, 0.001)], rotation: -90, hidden: part === 0, accentable: true }),
    d && left(s) === 0 ? Icon("check", { font: Math.round(size / 2.6), weight: "bold", color: BLUE, label: "All done" })
      : t(d ? String(left(s)) : "–", font, "bold", { color: d ? INK : GRAY, contentTransition: "numericText", minScale: 0.7, accentable: true }));
}
const verdict = s => (!s.d ? "Cards to review" : left(s) === 0 ? (done(s) ? "All done today" : "Nothing due") : "Cards left today");

// Due and new: 2 bars on one scale, each with its number.
const NEWC = { color: INK, opacity: 0.7 }, TRACK = { color: INK, opacity: 0.16 };
const bar = (label, v, top, w, fill) => HStack({ spacing: 6, align: "center", height: 16 },
  t(label, 13, "regular", { color: GRAY, width: 28, frameAlign: "leading" }),
  ZStack({ align: "leading", width: w, height: 8 }, Capsule({ fill: TRACK, width: w, height: 8 }), Capsule({ fill, width: Math.max(8, (num(v) / top) * w), height: 8, hidden: !num(v) })),
  t(v ?? "–", 13, "semibold", { width: 22, frameAlign: "trailing", monospacedDigit: true, minScale: 0.7 }));
const dueNew = (s, w) => { const top = Math.max(1, num(s.d?.due), num(s.d?.new)); return VStack({ align: "leading", spacing: 2 }, bar("Due", s.d?.due, top, w, BLUE), bar("New", s.d?.new, top, w, NEWC)); };
// The same 2 as shares of one bar, for the narrow column in medium.
const shares = (s, w) => {
  const d = num(s.d?.due), n = num(s.d?.new), a = d && n ? Math.min(w - 10, Math.max(8, Math.round((w - 2) * d / (d + n)))) : d ? w : 0;
  return VStack({ align: "leading", spacing: 4 },
    ZStack({ align: "leading", width: w, height: 8 }, Capsule({ fill: TRACK, width: w, height: 8, hidden: d + n > 0 }), HStack({ spacing: 2 }, d ? Capsule({ fill: BLUE, width: a, height: 8 }) : null, n ? Capsule({ fill: NEWC, width: d ? w - 2 - a : w, height: 8 }) : null)),
    VStack({ align: "leading", spacing: 0 }, t((s.d ? d : "–") + " due", 13, "semibold", { color: BLUE }), t((s.d ? n : "–") + " new", 13, "semibold", { color: GRAY })));
};
const streakBox = s => { const n = num(s.d?.streak); return VStack({ spacing: 2, width: 56, height: 56, background: WELL, cornerRadius: 12, label: "Streak in days" },
  HStack({ spacing: 3, align: "center" }, Icon("fire", { font: 17, style: "fill", color: n ? BLUE : MUTED, label: "Streak" }), t(s.d ? n : "–", 17, "bold", { minScale: 0.7 })), t("streak", 13, "regular", { color: GRAY })); };

// The largest type at which a text is whole in w x h: words are laid into lines as iOS does, a little on the safe side.
const SIZES = [15, 14, 13, 12, 11], lh = f => f * 1.2 + 1;
const linesOf = (text, f, w, k) => { const max = w / (f * k); let n = 1, x = 0; for (const word of text.split(/\s+/)) { const l = word.length; if (x && x + 1 + l > max) { n++; x = l; } else x += (x ? 1 : 0) + l; while (x > max) { n++; x -= max; } } return n; };
const SEMI = 0.57, REG = 0.54;
const fits = (text, w, h, k) => SIZES.find(f => linesOf(text, f, w, k) * lh(f) <= h);
const cap = (f, h) => Math.max(1, Math.floor(h / lh(f)));
const words = (text, f, lines, weight) => t(text, f, weight, { lineLimit: lines, lineGap: 1, ...LEFT });
const streakLine = s => (num(s.d?.streak) ? count(num(s.d.streak), "day") + " in a row" : "No streak yet");
const tomorrow = s => (s.d ? count(num(s.d.next?.[0]), "card") + " due tomorrow" : "");

// Buttons.
const pill = (label, color, bg, o) => HStack({ spacing: 6, maxWidth: "infinity", clip: "capsule", background: bg, padding: { horizontal: 12 }, ...o }, t(label, 15, "semibold", { color, minScale: 0.8 }));
const main = (label, action, args, h, o = {}) => Button({ action, args, maxWidth: "infinity", ...o }, pill(label, GROUND, BLUE, { height: h }));
const grade = (s, g, h) => {
  const armed = s.armed && s.armed.g === g && s.armed.id === s.c?.id;
  const [word, color] = [["Again", "#FF8A80"], ["Hard", INK], ["Good", BLUE]][g - 1];
  return Button({ action: "grade", args: { g }, maxWidth: "infinity" }, pill(armed ? "Again?" : word, color, WELL, { height: h, padding: { horizontal: 8 } }));
};
const icon = (name, label, action, hidden) => Button({ action, hidden }, Icon(name, { label, font: 17, color: GRAY, width: 32, height: 32 }));
const undo = s => icon("arrow-bend-up-left", "Undo the last change", "undo", !s.last);
const skip = s => icon("caret-right", "Skip this card", "skip", !s.c);
// Send back to reword: unhelpful or confusing, not wrong. Lit while it waits for its second tap.
const reword = s => { const armed = s.armed && s.armed.g === "rw" && s.armed.id === s.c?.id;
  return Button({ action: "reword" }, Icon("pencil-simple-line", { label: armed ? "Tap again to send back to reword" : "Send back to reword", font: 17, style: armed ? "fill" : undefined, color: armed ? BLUE : GRAY, width: 32, height: 32 })); };
const refresh = (s, now) => (s.tapUntil > now ? Button({ action: "refresh" }, pill("Tap again", INK, WELL, { height: 32, width: 104, maxWidth: undefined })) : icon("arrow-clockwise", "Refresh", "refresh", false));
const loadBtn = (s, now) => main(s.tapUntil > now ? "Tap again" : "Load", "refresh", undefined, 36);

function controls(ctx, h, narrow) {
  const s = ctx.state;
  if (!s.d && s.byTap) return HStack({ spacing: 8 }, loadBtn(s, ctx.now));
  const tight = (narrow || (s.c && s.shown)) && s.tapUntil > ctx.now;   // "Tap again" is wide: it takes the room of skip and undo for its 20 s
  if (!s.c) return HStack({ spacing: 8, align: "center" }, second(tight ? "" : left(s) ? "Refresh for more" : tomorrow(s), 15, { ...LEFT, minScale: 0.8, padding: { leading: 4 } }), tight ? null : undo(s), refresh(s, ctx.now));
  if (s.shown) return HStack({ spacing: 8, align: "center" }, grade(s, 1, h), grade(s, 2, h), grade(s, 3, h), reword(s), tight || narrow ? null : undo(s), tight ? refresh(s, ctx.now) : null);
  return HStack({ spacing: 8, align: "center" }, main(narrow ? "Answer" : "Show answer", "reveal", undefined, h), tight ? null : skip(s), tight ? null : undo(s), refresh(s, ctx.now));
}

// All done: weeks as columns from Monday, days reviewed in blue, then 4 weeks of cards due in white.
const AHEAD = 4, HEAT = 26 * 7;
const finished = s => !!s.d && !s.c && left(s) === 0 && Array.isArray(s.d.heat);
function grid(s, w, h) {
  const cols = Math.min(26, Math.max(14, Math.round(w / ((h - 24) / 7)))), side = Math.min(w / cols, (h - 24) / 7);
  const heat = s.d.heat, due = s.d.fore || [], day = (new Date(s.d.day + "T12:00:00Z").getUTCDay() + 6) % 7, now = (cols - AHEAD - 1) * 7 + day;
  const at = i => (i === 0 ? done(s) : num(heat[heat.length - 1 + i]));
  const top = Math.max(20, ...heat, ...due, done(s)), level = v => 0.35 + 0.65 * Math.min(1, v / top);
  const data = Array.from({ length: cols * 7 }, (_, k) => {
    const i = k - now;
    if (i <= 0) return at(i) ? level(at(i)) : 0;
    if (i >= due.length) return null;
    return "#FFFFFF" + Math.round(255 * (num(due[i]) ? level(num(due[i])) : 0.05)).toString(16).padStart(2, "0").toUpperCase();
  });
  const key = (fill, word) => HStack({ spacing: 5, align: "center" }, RoundedRectangle({ radius: 3, fill, width: 10, height: 10 }), t(word, 13, "regular", { color: GRAY }));
  return VStack({ align: "leading", spacing: 8, ...FULL, frameAlign: "topLeading" },
    HStack({ spacing: 12, align: "center", height: 16 }, key(BLUE, "Reviewed"), key(INK, "Due"), Spacer({ minLength: 0 }), second(num(s.d.total) + " total", 13)),
    Dots({ data, rows: 7, gap: 0.25, shape: "rounded", color: BLUE, today: now, width: Math.floor(side * cols), height: Math.floor(side * 7), label: "Cards reviewed each day, and cards due" }));
}

// The card: its track, then the prompt, and the answer once turned over.
function face(ctx, w, h, both, wide) {   // w x h: the room of the words and their tag
  const s = ctx.state, c = s.c;
  if (finished(s)) return both ? VStack({ ...FULL, padding: 12, background: WELL, cornerRadius: wide ? "concentric" : 16 }, grid(s, w, h)) : grid(s, w, h);
  if (!c) return VStack({ align: "leading", spacing: 8, ...FULL, frameAlign: "topLeading" }, t(verdict(s), 17, "semibold"), second(s.d ? (left(s) ? count(left(s), "card") + " still due" : streakLine(s)) : "Refresh to load", 15));
  const top = HStack({ spacing: 6 }, t(c.n ? "new" : "review", 13, "semibold", { color: BLUE }), second(c.tr, 13, LEFT));
  if (both) {
    const room = h - 41 - (s.shown ? 0 : 18);   // less the tag, the rule and the gaps
    const f = (s.shown ? SIZES.find(f => (linesOf(c.p, f, w, SEMI) + linesOf(c.a, f, w, REG)) * lh(f) <= room) : fits(c.p, w, room, SEMI)) ?? 11;
    const all = cap(f, room), a = s.shown ? Math.min(linesOf(c.a, f, w, REG), all - 2) : 0;
    return VStack({ align: "leading", spacing: 8, ...FULL, frameAlign: "topLeading", padding: 12, background: WELL, cornerRadius: wide ? "concentric" : 16 }, top,
      words(c.p, f, all - a, "semibold"),
      Rectangle({ fill: { color: INK, opacity: 0.2 }, height: 1 }),
      s.shown ? words(c.a, f, a, "regular") : second("Answer hidden", 15, LEFT));
  }
  const text = s.shown ? c.a : c.p, k = s.shown ? REG : SEMI, tagged = fits(text, w, h - 20, k);
  const f = tagged ?? fits(text, w, h, k) ?? 11;   // a long text takes the line of the tag too
  return VStack({ align: "leading", spacing: 4, ...FULL, frameAlign: "topLeading" }, tagged ? top : null,
    words(text, f, cap(f, tagged ? h - 20 : h), s.shown ? "regular" : "semibold"));
}

function bars(vals, labels, h, color) {
  const top = Math.max(1, ...vals);
  return HStack({ spacing: 0, align: "bottom" }, vals.map((v, i) => [i ? Spacer({ minLength: 0 }) : null,
    VStack({ spacing: 6, width: 30 },
      ZStack({ align: "bottom", width: 14, height: h }, Capsule({ fill: v > 0 ? color : { color: INK, opacity: 0.25 }, width: 14, height: Math.max(14, (v / top) * h) })),
      t(labels[i], 13, "regular", { color: GRAY }))]));
}
const letters = (ctx, back) => Array.from({ length: 7 }, (_, i) => new Intl.DateTimeFormat(ctx.locale, { weekday: "narrow" }).format(new Date(ctx.now + (back ? i - 6 : i + 1) * 86400000)));
const head = (ctx, size, font) => HStack({ spacing: 14, align: "center" }, ring(ctx.state, size, font),
  VStack({ align: "leading", spacing: 6, ...LEFT }, t(verdict(ctx.state), 17, "semibold", { minScale: 0.8 }), dueNew(ctx.state, ctx.family === "extraWide" ? 104 : 88)), streakBox(ctx.state));

widget = {
  layout: 2,
  initialState: { d: null, c: null, shown: false, last: null, armed: null, at: 0, byTap: null, tapUntil: 0, tapInput: null },
  refreshMinutes: 30,
  async load(ctx) {
    const s = ctx.state;
    const r = await read(ctx, "learning_queue", { limit: KEEP, stats: true });
    if (!r) return;
    const q = r.data;
    if (!q || typeof q !== "object" || !Array.isArray(q.cards)) throw new Error("locus sent no queue");
    const cards = q.cards.slice(0, KEEP).map(card);
    const keep = s.c && s.shown && cards[0]?.id === s.c.id;
    s.c = cards.shift() ?? null;
    storage.set("q", cards);
    if (!keep) s.shown = false;
    const sum = q.summary || {};
    s.d = { ...(s.d || {}), due: num(sum.due_left), new: num(sum.new_left), left: num(q.total), done: num(sum.done) };
    const st = q.stats;
    if (st && Array.isArray(st.heat) && /^\d{4}-\d\d-\d\d$/.test(q.today)) Object.assign(s.d, { day: q.today, heat: st.heat.slice(-HEAT).map(num), fore: Array.isArray(st.forecast) ? st.forecast.slice(0, 35).map(num) : [], total: num(st.total_reviews) });
    if (!s.byTap) {
      try { const g = (await connector.call("learning_due", {})).data; if (g && typeof g === "object") Object.assign(s.d, { streak: num(g.streak), week: seven(g.week), next: seven(g.next_days) }); } catch {}
    }
    s.at = ctx.now;
  },
  timeline(ctx) { const s = ctx.state, out = []; if (s.tapUntil > ctx.now) out.push({ at: s.tapUntil, state: { tapUntil: 0 } }); if (s.armed?.until > ctx.now) out.push({ at: s.armed.until, state: { armed: null } }); return out; },
  actions: {
    refresh(ctx) { ctx.isTap = true; return widget.load(ctx); },
    reveal(ctx) { if (ctx.state.c) ctx.state.shown = true; },
    skip(ctx) { const s = ctx.state; if (!s.c) return; const q = rest(); q.push(s.c); storage.set("q", q); takeNext(s); },
    async grade(ctx, args) {
      const s = ctx.state, c = s.c, g = num(args?.g);
      if (!c || !s.shown || ![1, 2, 3].includes(g)) return;
      let r;
      try { r = await connector.call("learning_review", { card: c.id, action: String(g), seen: c.ch }); }
      catch (e) { if (e.confirm) { s.armed = { id: c.id, g, until: ctx.now + 20000 }; return; } throw e; }
      s.armed = null;
      const res = r.data || {};
      if (res.ok === false && !String(res.said || "").includes("already graded")) throw new Error(String(res.said || "locus said no"));
      takeNext(s);
      if (res.ok !== false) {
        s.last = { id: c.id };
        if (g === 1) { const q = rest(); if (s.c) q.splice(Math.min(GAP - 1, q.length), 0, { ...c, ch: String(res.changed ?? c.ch), n: false }); else s.c = { ...c, ch: String(res.changed ?? c.ch), n: false }; storage.set("q", q); }
        else if (s.d) { s.d.left = Math.max(0, left(s) - 1); s.d.done = done(s) + 1; if (c.n) s.d.new = Math.max(0, num(s.d.new) - 1); else s.d.due = Math.max(0, num(s.d.due) - 1); }
      }
      if (!s.c && !s.byTap) try { await widget.load(ctx); } catch {}   // the grade is saved: a failed reload must not lose it
    },
    async reword(ctx) {
      const s = ctx.state, c = s.c;
      if (!c || !s.shown) return;
      let r;
      try { r = await connector.call("learning_review", { card: c.id, action: "rework", seen: c.ch }); }
      catch (e) { if (e.confirm) { s.armed = { id: c.id, g: "rw", until: ctx.now + 20000 }; return; } throw e; }
      s.armed = null;
      const res = r.data || {};
      if (res.ok === false && !String(res.said || "").includes("already graded")) throw new Error(String(res.said || "locus said no"));
      takeNext(s);
      if (res.ok !== false) { s.last = { id: c.id }; if (s.d) { s.d.left = Math.max(0, left(s) - 1); if (c.n) s.d.new = Math.max(0, num(s.d.new) - 1); else s.d.due = Math.max(0, num(s.d.due) - 1); } }
      if (!s.c && !s.byTap) try { await widget.load(ctx); } catch {}
    },
    async undo(ctx) {
      const s = ctx.state;
      if (!s.last) return;
      try { await connector.call("learning_review", { card: s.last.id, action: "undo" }); }
      catch (e) { if (e.confirm) return; throw e; }
      s.last = null; s.shown = false;
      if (!s.byTap) await widget.load(ctx);
    },
  },
  leftOut: { small: ["reveal", "grade", "undo", "skip", "reword"] },
  render(ctx) {
    const s = ctx.state, f = ctx.family;
    const age = s.at && ctx.now - s.at > 60 * 60000 ? Text({ date: s.at, style: "relative", font: 13, color: MUTED, lineLimit: 1 }) : null;
    if (f === "small") {
      const title = !s.d ? "Review cards" : left(s) ? "Cards left" : "All done";
      return VStack({ ...root, spacing: 0, design: "rounded" },
        HStack({ align: "top" }, ring(s, 60, 28), Spacer({ minLength: 4 }), (!s.d && s.byTap) || s.tapUntil > ctx.now ? null : HStack({ margin: { top: -4, trailing: -4 } }, refresh(s, ctx.now))),
        Spacer({ minLength: 4 }),
        (!s.d && s.byTap) || s.tapUntil > ctx.now ? HStack({ margin: { horizontal: -4, bottom: -4 } }, loadBtn(s, ctx.now))
          : VStack({ align: "leading", spacing: 4, ...LEFT }, t(title, 15, "semibold"), dueNew(s, 60)));
    }
    if (f === "medium") {
      const full = s.c && s.shown;   // an answer gets the whole width
      return HStack({ ...root, spacing: 14, align: "top", design: "rounded" }, full ? null : VStack({ align: "leading", spacing: 10, width: 64 }, ring(s, 64, 28), shares(s, 64)),
        VStack({ spacing: 0, ...FULL }, face(ctx, ctx.width - (full ? 40 : 118), ctx.height - 80, false), Spacer({ minLength: 8 }), HStack({ margin: { trailing: -4, bottom: -4 } }, controls(ctx, 36, true))));
    }
    const xl = f === "extraLarge" || f === "extraWide";
    const top = VStack({ align: "leading", spacing: 4 }, head(ctx, 64, 28), age);
    const wide = f === "extraWide", taken = wide ? 48 : (xl ? 336 : 124) + (age ? 20 : 0);   // what stands over and under the card
    const cardBox = VStack({ ...FULL, margin: wide ? undefined : { horizontal: -4 } }, face(ctx, wide ? (ctx.width - 72) / 2 - 24 : ctx.width - 56, ctx.height - 40 - taken - 24, true, wide));
    const next = VStack({ align: "leading", spacing: 8 }, t("Due, next 7 days", 15, "semibold"), bars(s.d?.next || seven(), letters(ctx, false), 40, INK));
    const foot = HStack({ margin: { horizontal: -4, bottom: -4 } }, controls(ctx, 40));
    const week = VStack({ align: "leading", spacing: 8 }, t("Reviewed, last 7 days", 15, "semibold"), bars(s.d?.week || seven(), letters(ctx, true), 40, BLUE));
    if (f === "extraWide") {
      return HStack({ ...root, spacing: 32, align: "top", design: "rounded" },
        VStack({ spacing: 0, ...FULL }, top, Spacer({ minLength: 16 }), week, Spacer({ minLength: 16 }), next),
        VStack({ spacing: 0, ...FULL }, cardBox, Spacer({ minLength: 12 }), foot));
    }
    return VStack({ ...root, spacing: 0, design: "rounded" },
      top, Spacer({ minLength: 12 }), cardBox, Spacer({ minLength: 12 }), xl ? week : null, xl ? Spacer({ minLength: 16 }) : null, xl ? next : null, xl ? Spacer({ minLength: 16 }) : null, foot);
  },
  extraWide: ctx => widget.render(ctx),
  lockScreen: {
    circular: ctx => { const s = ctx.state; return Gauge({ value: done(s), min: 0, max: Math.max(1, left(s) + done(s)), valueLabel: s.d ? String(left(s)) : "–", label: "Cards", style: "circularCapacity" }); },
    rectangular: ctx => { const s = ctx.state; return VStack({ align: "leading", spacing: 0, maxWidth: "infinity", frameAlign: "leading" },
      Text("Review", { font: 15, weight: "semibold", lineLimit: 1 }),
      Text(s.d ? (left(s) ? count(left(s), "card") + " left" : "All done today") : "Cards to review", { font: 15, lineLimit: 1, minScale: 0.6 }),
      Progress({ value: done(s), total: Math.max(1, left(s) + done(s)) })); },
    inline: ctx => { const s = ctx.state; return Text(s.d ? (left(s) ? count(left(s), "card") + " to review" : "Cards done") : "Review cards"); },
  },
};
