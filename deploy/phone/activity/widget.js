// Locus activity: one square a day, shaded by how much he did across all of locus (learning, chats, code, mail sent, notes).
{ const call = connector.call, json = t => { try { const x = typeof t === "string" ? JSON.parse(t) : t; return typeof x === "object" ? x : null; } catch {} }, inner = d => (d && Object.keys(d).join() === "result" ? json(d.result) : null); connector.call = async (tool, input) => { const r = await call(tool, input), d = inner(r.data) ?? json(r.text) ?? (r.text[0] === "{" ? json("[" + r.text.replace(/\}\s*\n\{/g, "},{") + "]") : null) ?? r.data; return { text: r.text, data: d?.result === null && Object.keys(d).length === 1 ? null : inner(d) ?? d }; }; }

const FULL = { maxWidth: "infinity", maxHeight: "infinity" };
const LEFT = { maxWidth: "infinity", frameAlign: "leading" };
const GROUND = "#121214", INK = "#FFFFFF", GRAY = "#FFFFFFB3", MUTED = "#FFFFFF8C", BLUE = "#89B4FA";
const SPAN = 182, WEEKS = 26;   // days loaded; weeks in the charts of each kind
const KINDS = [["learn", "graduation-cap", "Learning", "Learning, each week"], ["chat", "chat-circle", "Chats", "Chats, each week"], ["code", "code", "Code", "Commits, each week"], ["mail", "envelope-simple", "Mail sent", "Mail sent, each week"], ["notes", "note-pencil", "Notes", "Notes, each week"]];
// Medium's numbers: this week (Monday on) in the unit each icon names.
const UNITS = [["cards", "graduation-cap", "Cards reviewed this week"], ["chats", "chat-circle", "Chats this week"], ["commits", "code", "Commits this week"], ["mails", "envelope-simple", "Mails sent this week"], ["notes", "note-pencil", "Notes this week"]];
const SHADE = [0, 0.3, 0.55, 0.8, 1];

// from start.js, as they are
const DAY = 86400000;
const FORMATS = new Map(), formatOf = (locale, options) => { const key = locale + JSON.stringify(options); if (!FORMATS.has(key)) FORMATS.set(key, new Intl.DateTimeFormat(locale, options)); return FORMATS.get(key); };
const dayAt = (year, month, day) => Date.UTC(year, month - 1, day) / DAY;
const dayOf = (when, zone) => {   // NaN when there is no date: null, "", a text that is no date. Guard it, and show a dash
  if (typeof when === "string" && /^\d{4}-\d{2}-\d{2}([T ][\d:.]+)?$/.test(when)) return dayAt(+when.slice(0, 4), +when.slice(5, 7), +when.slice(8, 10));
  if (typeof when === "number" && Math.abs(when) < 1e7) return when;   // a day already
  const date = new Date(typeof when === "number" && when >= 1e9 && when < 4e9 ? when * 1000 : when ?? NaN), p = {};   // 1e9 to 4e9 are the seconds of 2001 to 2096. As ms they would be 5 weeks of 1970
  if (isNaN(date)) return NaN;
  for (const { type, value } of formatOf("en-US", { timeZone: zone, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(date)) p[type] = +value;
  return dayAt(p.year, p.month, p.day);
};
const partsOf = day => { const d = new Date(day * DAY); return { year: d.getUTCFullYear(), month: d.getUTCMonth() + 1, n: d.getUTCDate(), weekday: d.getUTCDay() }; };
const count = (n, one, many = one + "s") => n + " " + (+n === 1 ? one : many);
const midnights = (now, n = 3) => Array.from({ length: n }, (_, i) => { const d = new Date(now); return { at: new Date(d.getFullYear(), d.getMonth(), d.getDate() + i + 1).getTime() + 1000, state: {} }; });

const num = v => (typeof v === "number" && isFinite(v) ? v : 0);
const short = n => (n >= 10000 ? Math.round(n / 1000) + "K" : n >= 1000 ? (n / 1000).toFixed(1) + "K" : String(n));
const t = (s, font, weight, o = {}) => Text(String(s), { font, weight, color: INK, lineLimit: 1, ...o });
const second = (s, font = 13, o = {}) => t(s, font, "regular", { color: GRAY, ...o });
const root = { containerBackground: GROUND, tint: BLUE, color: INK, padding: 4, design: "rounded", ...FULL };

const read = async (ctx, tool, input) => { const s = ctx.state; if (s.byTap && !ctx.isTap) return null; if (s.tapUntil > ctx.now) input = s.tapInput; try { const r = await connector.call(tool, input); if (s.tapInput && !s.tapUntil) s.byTap = s.tapInput = null; s.tapUntil = 0; return s.byTap && !r.text && !r.data ? null : r; } catch (e) { if (e.confirm) { s.tapUntil = ctx.now + 20000; s.tapInput = input; } else if (!e.message.endsWith("only in an action, after a tap")) throw e; s.byTap = true; return null; } };

// What the grid and the words need, by today as the iPhone sees it (a new day starts empty).
function view(ctx) {
  const d = ctx.state.d, today = dayOf(ctx.now, ctx.timeZone);
  if (!d) return { today, level: () => 0, a30: null, week: null, tw: null };
  const last = dayOf(d.today), first = last - d.lv.length + 1, gone = today - last;
  return { today, level: day => (day >= first && day <= last ? num(d.lv[day - first]) : 0),
    a30: d.lv.slice(-30 + Math.max(0, gone)).filter(x => x > 0).length, week: today - (partsOf(today).weekday + 6) % 7 === last - (partsOf(last).weekday + 6) % 7 ? d.dw : null,
    tw: today - (partsOf(today).weekday + 6) % 7 === last - (partsOf(last).weekday + 6) % 7 ? d.tw ?? null : null };
}

// Weeks as columns from Monday, today's column last, days to come left blank.
function grid(ctx, v, cols, cell) {
  const wd = (partsOf(v.today).weekday + 6) % 7, from = v.today - wd - (cols - 1) * 7;
  const data = Array.from({ length: cols * 7 }, (_, k) => (from + k > v.today ? null : SHADE[v.level(from + k)]));
  return Dots({ data, rows: 7, gap: 0.22, shape: "rounded", color: BLUE, empty: { color: INK, opacity: 0.1 }, today: (cols - 1) * 7 + wd,
    width: Math.floor(cell * cols), height: Math.floor(cell * 7), label: "Activity each day across locus" });
}

const refresh = (s, now) => (s.tapUntil > now ? Button({ action: "refresh" }, Text("Tap again", { font: 13, weight: "semibold", color: INK, padding: { horizontal: 10 }, height: 32, background: "#232326", clip: "capsule" }))
  : Button({ action: "refresh" }, Icon("arrow-clockwise", { font: 17, color: GRAY, width: 32, height: 32, label: "Refresh" })));
const loadBtn = (s, now) => Button({ action: "refresh", maxWidth: "infinity" }, Text(s.tapUntil > now ? "Tap again" : "Load", { font: 15, weight: "semibold", color: GROUND, maxWidth: "infinity", height: 36, background: BLUE, clip: "capsule" }));
const needLoad = s => !s.d && s.byTap;

// This week by kind: each icon with its count in its own unit, lit where there was some.
const legend = v => HStack({ spacing: 10, align: "center" }, UNITS.map(([k, icon, about]) => HStack({ spacing: 3, align: "center", label: about },
  Icon(icon, { font: 17, color: v.tw && num(v.tw[k]) ? BLUE : MUTED }), t(v.tw ? short(num(v.tw[k])) : "–", 13, "semibold", { monospacedDigit: true, minScale: 0.7 }))));
// No streak here: the Review widget has one (his word, 22 Dec). The count is of active days.
const headline = v => (v.a30 == null ? "Activity" : count(v.a30, "active day"));
const subline = v => (v.a30 == null ? "Across all of locus" : "Of the last 30, across locus");

// One kind: its weekly totals over WEEKS weeks, and this week's count.
function kindRow(ctx, k, icon, name, about, h, tall) {
  const w = ctx.state.d?.kd?.[k] ?? [], n = ctx.state.d && view(ctx).week ? num(view(ctx).week[k]) : null;
  const weeks = tall ? WEEKS : 12, vals = Array.from({ length: weeks }, (_, i) => num(w[w.length - weeks + i]));
  const chart = Chart({ type: "bar", data: vals.map((y, i) => ({ x: "w" + i, y })), color: BLUE, xAxis: false, yAxis: false, barRadius: 2, barWidth: 0.7, domain: [0, 7], height: tall ? 28 : h - 8, ...LEFT, label: about });
  const label = HStack({ spacing: 6, align: "center", width: tall ? undefined : 104 }, Icon(icon, { font: 17, color: BLUE }), t(name, 15, "regular", tall ? LEFT : { ...LEFT }));
  const val = t(n == null ? "–" : count(n, "day"), 15, "semibold", { width: 60, frameAlign: "trailing", monospacedDigit: true });
  return tall ? VStack({ align: "leading", spacing: 4, height: h }, HStack({ spacing: 8, align: "center" }, label, val), chart)
    : HStack({ spacing: 8, align: "center", height: h }, label, chart, val);
}
const kinds = (ctx, h, tall, corner) => VStack({ spacing: 0, align: "leading" },
  HStack({ height: corner ? 32 : 16, spacing: 8, align: "center" }, second(tall ? "Days active each week, last " + WEEKS : "Days active each week, last 12", 13, LEFT), second("This week", 13), corner || null),
  Spacer({ minLength: 4 }), KINDS.map(([k, icon, name, about]) => kindRow(ctx, k, icon, name, about, h, tall)));
const head = (ctx, v, corner = true) => HStack({ spacing: 8, align: "top", height: 40 }, VStack({ align: "leading", spacing: 0, lineGap: 0, ...LEFT },
  t(headline(v), 17, "semibold", { minScale: 0.8 }), second(subline(v), 15)), corner && !needLoad(ctx.state) ? HStack({ margin: { top: -6, trailing: -6 } }, refresh(ctx.state, ctx.now)) : null);

widget = {
  layout: 2,
  initialState: { d: null, at: 0, byTap: null, tapUntil: 0, tapInput: null },
  refreshMinutes: 60,
  async load(ctx) {
    const r = await read(ctx, "activity", { days: SPAN });
    if (!r) return;
    const a = r.data;
    if (!a || typeof a !== "object" || !Array.isArray(a.level) || !/^\d{4}-\d\d-\d\d$/.test(String(a.today))) throw new Error("locus sent no activity");
    const last = dayOf(a.today), wd = (partsOf(last).weekday + 6) % 7, n = a.level.length;
    const kw = {};   // days active per kind in each Monday week, this week last (a count of days is one unit for every kind)
    for (const [k] of KINDS) {
      const arr = Array.isArray(a[k]) ? a[k] : [];
      kw[k] = Array.from({ length: WEEKS }, (_, i) => { let days = 0; const end = n - 1 - wd - (WEEKS - 1 - i) * 7; for (let j = end; j < end + 7 && j < n; j++) if (j >= 0 && num(arr[j]) > 0) days++; return days; });
    }
    const dw = {};   // this week, from Monday: the last bar of each kind's chart
    for (const [k] of KINDS) dw[k] = kw[k][WEEKS - 1];
    ctx.state.d = { today: a.today, lv: a.level.map(x => Math.max(0, Math.min(4, Math.round(num(x))))), dw, kd: kw, tw: Object.fromEntries(UNITS.map(([k]) => [k, num(a.this_week?.[k])])) };
    ctx.state.at = ctx.now;
  },
  timeline(ctx) { const out = midnights(ctx.now); if (ctx.state.tapUntil > ctx.now) out.push({ at: ctx.state.tapUntil, state: { tapUntil: 0 } }); return out.sort((a, b) => a.at - b.at); },
  actions: { refresh(ctx) { ctx.isTap = true; return widget.load(ctx); } },
  render(ctx) {
    const s = ctx.state, f = ctx.family, v = view(ctx);
    if (f === "small") {
      return VStack({ ...root, spacing: 8 },
        HStack({ spacing: 4, align: "top", height: 28 }, t("Activity", 17, "semibold", LEFT),
          needLoad(s) || s.tapUntil > ctx.now ? null : HStack({ margin: { top: -4, trailing: -4 } }, refresh(s, ctx.now))),
        needLoad(s) || s.tapUntil > ctx.now ? VStack({ ...FULL }, Spacer(), loadBtn(s, ctx.now)) : VStack({ ...FULL, frameAlign: "bottomLeading" }, grid(ctx, v, 10, 11)));
    }
    if (f === "medium") {
      const cell = 82 / 7, cols = Math.floor((ctx.width - 40) / cell);
      return VStack({ ...root, spacing: 8 }, grid(ctx, v, cols, cell),
        HStack({ spacing: 8, align: "center", height: 32 }, needLoad(s) ? loadBtn(s, ctx.now) : [legend(v), Spacer({ minLength: 8 }), HStack({ margin: { trailing: -6 } }, refresh(s, ctx.now))]));
    }
    if (f === "extraWide") {
      const colW = (ctx.width - 40 - 32) / 2, cell = 24, cols = Math.floor(colW / cell);
      return HStack({ ...root, spacing: 32, align: "top" },
        VStack({ spacing: 0, ...FULL }, head(ctx, v, false), Spacer({ minLength: 12 }), needLoad(s) ? loadBtn(s, ctx.now) : grid(ctx, v, cols, cell), Spacer({ minLength: 12 }), HStack({ height: 20, ...LEFT }, legend(v))),
        VStack({ spacing: 0, ...FULL }, kinds(ctx, 54, true, needLoad(s) ? null : HStack({ margin: { top: -6, trailing: -6 } }, refresh(s, ctx.now)))));
    }
    const xl = f === "extraLarge", cell = 14, cols = Math.floor((ctx.width - 40) / cell);
    return VStack({ ...root, spacing: 0 }, head(ctx, v), Spacer({ minLength: 12 }),
      needLoad(s) ? loadBtn(s, ctx.now) : grid(ctx, v, cols, cell), Spacer({ minLength: xl ? 20 : 12 }), kinds(ctx, xl ? 64 : 26, xl));
  },
  extraWide: ctx => widget.render(ctx),
  lockScreen: {
    circular: ctx => { const v = view(ctx); return Gauge({ value: v.a30 ?? 0, min: 0, max: 30, valueLabel: v.a30 == null ? "–" : String(v.a30), label: "Days", style: "circularCapacity" }); },
    rectangular: ctx => { const v = view(ctx); return VStack({ align: "leading", spacing: 0, maxWidth: "infinity", frameAlign: "leading" },
      Text("Activity", { font: 15, weight: "semibold", lineLimit: 1 }),
      Text(v.a30 == null ? "Across all of locus" : count(v.a30, "active day"), { font: 15, lineLimit: 1, minScale: 0.6 }),
      Text(v.a30 == null ? "" : "of the last 30", { font: 15, lineLimit: 1, minScale: 0.6, color: "secondary" })); },
    inline: ctx => { const v = view(ctx); return Text(v.a30 == null ? "Locus activity" : v.a30 + " of 30 days active"); },
  },
};
