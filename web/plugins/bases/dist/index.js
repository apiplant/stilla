import { For as e, Show as t, createMemo as n, createSignal as r, onCleanup as i } from "solid-js";
import { addEvent as a, className as o, createComponent as s, delegateEvents as c, effect as l, insert as u, memo as d, readShallow as f, setAttribute as p, setProperty as m, template as h } from "@solidjs/web";
// ../shared/live.ts
function g(e, t, n, a, o) {
	let [s, c] = r(), [l, u] = r(""), [d, f] = r(!1), p = "", m = 0, h = (e) => `/p/${t}/${e}?path=${encodeURIComponent(a())}`, g = (e) => {
		p = String(e.etag ?? ""), c(() => e[n]), o?.(e);
	}, _ = () => {
		let e = document.activeElement;
		return !!e && (e instanceof HTMLTextAreaElement || e instanceof HTMLInputElement && /^(text|search|)$/.test(e.type));
	}, v = !1, y = () => {
		v && !_() && (v = !1, x());
	}, b = () => setTimeout(y, 0);
	document.addEventListener("focusout", b);
	let x = async (t = !1) => {
		if (t && _()) v = !0;
		else try {
			let t = await e.fetch(h(n)), r = await t.json();
			if (!t.ok) throw Error(r?.error ?? t.statusText);
			m === 0 && (r.etag === p ? o?.(r) : g(r)), u("");
		} catch (e) {
			u(e instanceof Error ? e.message : String(e));
		}
	}, S = async (t) => {
		m++, f(!0);
		try {
			let n = await e.fetch(h("op"), {
				method: "POST",
				headers: { "content-type": "application/json" },
				body: JSON.stringify(Array.isArray(t) ? { ops: t } : t)
			}), r = await n.json();
			if (!n.ok) throw Error(r?.error ?? n.statusText);
			return g(r), r.outcomes ?? [];
		} catch (e) {
			throw x(), e;
		} finally {
			m--, f(m > 0);
		}
	}, C = (e) => {
		let t = s();
		if (t === void 0) return;
		let n = structuredClone(t);
		e(n), c(() => n);
	};
	x();
	let w, T = e.client.events(() => {
		clearTimeout(w), w = setTimeout(() => void x(!0), 60);
	}, {
		path: a(),
		onReset: () => void x(!0)
	});
	return i(() => {
		document.removeEventListener("focusout", b), T(), clearTimeout(w);
	}), {
		data: s,
		error: l,
		saving: d,
		op: S,
		guess: C,
		reload: x
	};
}
function _(e, t) {
	if (document.getElementById(e)) return;
	let n = document.createElement("style");
	n.id = e, n.textContent = t, document.head.append(n);
}
// ../../ui/src/icons.tsx
var v = /* @__PURE__ */ h("<svg viewBox=\"0 0 24 24\"fill=none stroke=currentColor stroke-width=1.75 stroke-linecap=round stroke-linejoin=round aria-hidden=true><path>"), y = {
	folder: "M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
	file: "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2Z M14 2v6h6",
	text: "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2Z M14 2v6h6 M16 13H8 M16 17H8 M10 9H8",
	image: "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z M8.5 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3Z M21 15l-5-5L5 21",
	video: "m22 8-6 4 6 4V8Z M4 6h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z",
	book: "M12 6v14M3 5c4-1 6-1 9 1 3-2 5-2 9-1v14c-4-1-6-1-9 1-3-2-5-2-9-1z",
	gamepad: "M6 8h12a4 4 0 0 1 3.8 5.3l-1.1 3.5a2 2 0 0 1-3.4.8l-2.1-2.1H8.8l-2.1 2.1a2 2 0 0 1-3.4-.8l-1.1-3.5A4 4 0 0 1 6 8Z M7 10v4 M5 12h4 M16 11h.01M18 13h.01",
	music: "M9 18V5l12-2v13 M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M18 19a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
	git: "M6 3v12 M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M18 9a9 9 0 0 1-9 9",
	code: "m8 8-4 4 4 4 M16 8l4 4-4 4 M14 4l-4 16",
	chart: "M3 3v18h18 M9 17V9 M14 17V5 M19 17v-7",
	upload: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M17 8l-5-5-5 5 M12 3v12",
	download: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10l5 5 5-5 M12 15V3",
	plus: "M12 5v14 M5 12h14",
	folderPlus: "M12 10v6 M9 13h6 M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
	trash: "M3 6h18 M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6 M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
	pencil: "M17 3a2.85 2.85 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z",
	copy: "M8 8h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2Z M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2",
	history: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5 M12 7v5l4 2",
	more: "M12 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z M19 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z M5 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z",
	menu: "M4 6h16 M4 12h16 M4 18h16",
	chevron: "m9 18 6-6-6-6",
	chevronDown: "m6 9 6 6 6-6",
	home: "m3 9 9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M9 22V12h6v10",
	logout: "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4 M16 17l5-5-5-5 M21 12H9",
	settings: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z",
	x: "M18 6 6 18 M6 6l12 12",
	check: "M20 6 9 17l-5-5",
	arrowLeft: "m12 19-7-7 7-7 M19 12H5",
	restore: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5",
	star: "M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01Z",
	search: "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16Z M21 21l-4.35-4.35",
	clock: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z M12 6v6l4 2",
	list: "M8 6h13 M8 12h13 M8 18h13 M3 6h.01 M3 12h.01 M3 18h.01",
	grid: "M3 3h7v7H3Z M14 3h7v7h-7Z M14 14h7v7h-7Z M3 14h7v7H3Z",
	columns: "M3 3h18v18H3Z M9 3v18 M15 3v18",
	info: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z M12 16v-4 M12 8h.01",
	pin: "M12 17v5 M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1Z",
	tag: "M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42Z M7.5 8a.5.5 0 1 0 0-1 .5.5 0 0 0 0 1Z",
	compare: "M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z M13 6h3a2 2 0 0 1 2 2v7 M11 18H8a2 2 0 0 1-2-2V9",
	move: "M5 9l-3 3 3 3 M9 5l3-3 3 3 M15 19l-3 3-3-3 M19 9l3 3-3 3 M2 12h20 M12 2v20",
	users: "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z M22 21v-2a4 4 0 0 0-3-3.87 M16 3.13a4 4 0 0 1 0 7.75",
	lock: "M5 11h14v10H5Z M8 11V7a4 4 0 0 1 8 0v4",
	cloud: "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z",
	plug: "M12 22v-5 M9 8V2 M15 8V2 M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z",
	refresh: "M3 12a9 9 0 0 1 15-6.7L21 8 M21 3v5h-5 M21 12a9 9 0 0 1-15 6.7L3 16 M3 21v-5h5",
	sparkle: "M12 3l1.9 5.8L20 10.7l-5.6 3.3L16 21l-4-3.5L8 21l1.6-7L4 10.7l6.1-1.9Z"
};
function b(e) {
	var t = v(), n = t.firstChild;
	return l(() => ({
		e: f(e.class),
		t: e.size ?? 16,
		a: e.size ?? 16,
		o: y[e.name]
	}), ({ e, t: r, a: i, o: a }, s) => {
		o(t, e, s?.e), r !== s?.t && p(t, "width", r), i !== s?.a && p(t, "height", i), a !== s?.o && p(n, "d", a);
	}), t;
}
// ../../ui/src/components.tsx
var x = /* @__PURE__ */ h("<button><!><!>");
function S(e) {
	var n = x(), r = n.firstChild, i = r.nextSibling;
	return n._$$click = (t) => e.onClick?.(t), u(n, s(t, {
		get when() {
			return e.icon;
		},
		children: (e) => s(b, { get name() {
			return e();
		} })
	}), r), u(n, () => e.children, i), l(() => ({
		e: e.type ?? "button",
		t: f([
			"ui-button",
			e.variant,
			e.class,
			{ icon: !e.children }
		]),
		a: e.title,
		o: e.title,
		i: e.disabled
	}), ({ e, t, a: r, o: i, i: a }, s) => {
		e !== s?.e && p(n, "type", e), o(n, t, s?.t), r !== s?.a && p(n, "title", r), i !== s?.o && p(n, "aria-label", i), a !== s?.i && p(n, "disabled", a);
	}), n;
}
var [C, w] = r([]);
c([
	"click",
	"mousedown",
	"input"
]);
// src/types.ts
var T = [
	{
		id: "text",
		name: "Text",
		detail: "Short text"
	},
	{
		id: "long_text",
		name: "Long text",
		detail: "Notes and descriptions"
	},
	{
		id: "select",
		name: "Select",
		detail: "A single choice"
	},
	{
		id: "date",
		name: "Date",
		detail: "A calendar date"
	},
	{
		id: "number",
		name: "Number",
		detail: "A numeric value"
	},
	{
		id: "checkbox",
		name: "Checkbox",
		detail: "A yes or no value"
	},
	{
		id: "person",
		name: "Person",
		detail: "A workspace handle or email"
	},
	{
		id: "url",
		name: "URL",
		detail: "A web address"
	}
], E = (e) => typeof e == "string" ? e : typeof e == "number" ? new Intl.NumberFormat().format(e) : typeof e == "boolean" ? e ? "Yes" : "No" : "", D = () => (/* @__PURE__ */ new Date()).toISOString().slice(0, 10), O = /* @__PURE__ */ h("<main class=bs-app>"), k = /* @__PURE__ */ h("<div class=bs-loading><span class=bs-loader></span> Opening your base…"), A = /* @__PURE__ */ h("<header class=bs-header><div class=bs-brand><span class=bs-brand-icon></span><span>BASE</span></div><div class=bs-header-main><input class=bs-title aria-label=\"Base name\"><input class=bs-description aria-label=\"Base description\"placeholder=\"Add a short description…\"></div><div class=bs-header-actions><span><span class=bs-save-dot>"), ee = /* @__PURE__ */ h("<div class=bs-error role=alert><!><!>"), te = /* @__PURE__ */ h("<section class=bs-form-page><div class=bs-form-cover><div class=bs-form-mark>＋</div><span>NEW ENTRY</span></div><div class=bs-form-page-body><div><p class=bs-eyebrow>CREATE A RECORD</p><h2></h2><p class=bs-form-description>"), ne = /* @__PURE__ */ h("<div class=bs-workspace><aside class=bs-sidebar aria-label=\"Base views\"><div class=bs-sidebar-label>VIEWS <span></span></div><nav class=bs-view-list></nav><div class=bs-add-view><span class=bs-sidebar-label>CREATE A VIEW</span><button><span>▦</span>Table</button><button><span>▤</span>Kanban board</button><button><span>▣</span>Calendar</button><button><span>＋</span>Form</button></div><div class=bs-sidebar-foot><span class=bs-live-mark></span>Your data lives in this workspace</div></aside><section class=bs-content><div class=bs-view-head><div class=bs-view-heading><span></span><div><h1></h1><p></p></div></div><div class=bs-view-toolbar><label class=bs-search><input placeholder=\"Find a record\"aria-label=\"Search records\"></label><!><!></div></div><!><!><!><!><!>"), re = /* @__PURE__ */ h("<button><span></span><span></span><span class=bs-view-count>"), j = /* @__PURE__ */ h("<p class=bs-dialog-error role=alert>"), ie = /* @__PURE__ */ h("<div class=bs-overlay role=presentation><section class=bs-dialog role=dialog aria-modal=true aria-labelledby=bs-dialog-title><header class=bs-dialog-head><div><span class=bs-eyebrow></span><h2 id=bs-dialog-title></h2></div><button class=bs-close aria-label=Close>×</button></header><!><!><!>"), M = /* @__PURE__ */ h("<button class=bs-delete-record>Delete this record"), ae = /* @__PURE__ */ h("<tr><td><div class=bs-empty><span>▦</span><strong>No records yet</strong><p>Add your first record to start shaping this base.</p><button class=\"bs-button primary\">＋ Add first record"), N = /* @__PURE__ */ h("<button>Load 100 more"), P = /* @__PURE__ */ h("<div class=bs-table-wrap><table class=bs-table><thead><tr><th class=bs-row-number>#</th><th class=bs-add-column><button aria-label=\"Add field\">＋</button></th></tr></thead><tbody><!><tr class=bs-table-add><td class=bs-row-number>＋</td><td><button>Add a record</button></td></tr></tbody></table><div class=bs-table-footer><span>Showing <!> of <!> records"), F = /* @__PURE__ */ h("<th><button><span></span><span class=bs-col-settings title=\"Field settings\">···"), I = /* @__PURE__ */ h("<span>"), L = /* @__PURE__ */ h("<tr tabindex=0><td class=bs-row-number></td><td>"), R = /* @__PURE__ */ h("<td>"), z = /* @__PURE__ */ h("<span class=bs-select-pill>"), B = /* @__PURE__ */ h("<span class=bs-date-cell>"), V = /* @__PURE__ */ h("<span class=bs-person-cell><i>"), H = /* @__PURE__ */ h("<button class=bs-board-new-column>＋ Add a select field to create groups"), U = /* @__PURE__ */ h("<div class=bs-board-wrap><div class=bs-board-meta><span class=bs-board-legend><i></i> Drag records to update <b></b></span><label class=bs-group-picker>Group by <select></select></label><span> groups</span></div><div class=bs-board><!><!>"), W = /* @__PURE__ */ h("<option>"), G = /* @__PURE__ */ h("<button class=bs-show-more>Show <!> more"), K = /* @__PURE__ */ h("<section class=bs-board-column><header><span></span><strong></strong><span></span><button>＋</button></header><div class=bs-board-cards><!><button class=bs-board-add>＋ Add record"), q = /* @__PURE__ */ h("<article class=bs-record-card draggable=true><div class=bs-record-card-top><span class=bs-record-id></span><span class=bs-card-menu>···</span></div><h3></h3><div class=bs-card-footer><span class=bs-card-updated>Updated </span><span class=bs-card-arrow>↗"), J = /* @__PURE__ */ h("<div class=bs-card-property><span>"), Y = /* @__PURE__ */ h("<div class=bs-calendar-grid><div class=bs-calendar-weekdays></div><div class=bs-calendar-days>"), X = /* @__PURE__ */ h("<div class=bs-calendar-wrap><div class=bs-calendar-toolbar><div class=bs-calendar-nav><button aria-label=\"Previous month\">‹</button><button class=bs-today>Today</button><button aria-label=\"Next month\">›</button><h2>"), Z = /* @__PURE__ */ h("<label class=bs-calendar-field>Date field <select>"), Q = /* @__PURE__ */ h("<div class=bs-calendar-empty><span>▣</span><h3>Calendar needs a date field</h3><p>Add one to place your records on the calendar."), $ = /* @__PURE__ */ h("<span class=bs-more-events>+<!> more"), oe = /* @__PURE__ */ h("<div><div class=bs-day-head><span class=bs-day-number></span><button>＋</button></div><div class=bs-day-events><!><!>"), se = /* @__PURE__ */ h("<button class=bs-day-event><span>"), ce = /* @__PURE__ */ h("<form class=bs-record-form><div class=bs-form-fields></div><div class=bs-form-actions><span>Saved with version history"), le = /* @__PURE__ */ h("<label><span><!><!>"), ue = /* @__PURE__ */ h("<b>*"), de = /* @__PURE__ */ h("<select><option value>Choose…"), fe = /* @__PURE__ */ h("<span class=bs-checkbox-control><input type=checkbox>"), pe = /* @__PURE__ */ h("<textarea rows=4 placeholder=\"Add details…\">"), me = /* @__PURE__ */ h("<input>"), he = /* @__PURE__ */ h("<label class=bs-field-control><span>Field type</span><select>"), ge = /* @__PURE__ */ h("<label class=bs-field-control><span>Options <small>One per line</small></span><textarea rows=4>"), _e = /* @__PURE__ */ h("<button type=button class=bs-danger-text>Delete field"), ve = /* @__PURE__ */ h("<form class=bs-field-form><label class=bs-field-control><span>Field name</span><input required maxlength=80 placeholder=\"e.g. Project owner\"></label><!><label class=bs-required-toggle><input type=checkbox><span><strong>Require a value</strong><small>New and edited records must fill this field.</small></span></label><div class=bs-form-actions><span class=bs-grow></span><!>"), ye = /* @__PURE__ */ h("<option> — <!>"), be = (e) => e.name || "Untitled field", xe = (e, t) => {
	let n = e.fields.find((e) => e.required && ["text", "long_text"].includes(e.type)) ?? e.fields[0];
	return n && E(t.values[n.id]) || "Untitled record";
}, Se = (e) => e.toLocaleDateString(void 0, {
	month: "long",
	year: "numeric"
}), Ce = (e) => `${e.getFullYear()}-${String(e.getMonth() + 1).padStart(2, "0")}-${String(e.getDate()).padStart(2, "0")}`;
function we(i) {
	let a = g(i.sdk, "bases", "base", () => i.path), [c, f] = r(""), [p, m] = r(""), [h, _] = r(), [v, y] = r(), [x, C] = r(), [w, T] = r(), [D, ae] = r(new Date((/* @__PURE__ */ new Date()).getFullYear(), (/* @__PURE__ */ new Date()).getMonth(), 1)), [N, P] = r(!1), [F, I] = r(""), L = () => a.data(), R = () => L()?.views ?? [], z = n(() => R().find((e) => e.id === c()) ?? R()[0]), B = () => z()?.type ?? "table", V = () => {
		let e = v();
		return e?.kind === "record" ? e : void 0;
	}, H = () => {
		let e = v();
		return e?.kind === "field" ? e : void 0;
	}, U = () => L()?.fields ?? [], W = n(() => {
		let e = L();
		if (!e) return [];
		let t = p().trim().toLocaleLowerCase(), n = e.records.filter((n) => !t || e.fields.some((e) => E(n.values[e.id]).toLocaleLowerCase().includes(t))), r = h();
		if (!r) return n;
		let i = e.fields.find((e) => e.id === r.field);
		return i ? [...n].sort((e, t) => {
			let n = e.values[i.id], a = t.values[i.id];
			return (i.type === "number" ? Number(n ?? 0) - Number(a ?? 0) : E(n).localeCompare(E(a), void 0, {
				numeric: !0,
				sensitivity: "base"
			})) * r.direction;
		}) : n;
	}), G = async (e) => {
		P(!0), I("");
		try {
			return await a.op(e), !0;
		} catch (e) {
			return I(e instanceof Error ? e.message : String(e)), !1;
		} finally {
			P(!1);
		}
	}, K = async (e, t) => {
		let n = await G(e ? {
			op: "update_record",
			id: e.id,
			values: t
		} : {
			op: "create_record",
			values: t
		});
		return n && y(void 0), n;
	}, q = async (e) => {
		await G({
			op: "add_field",
			field: e
		}) && y(void 0);
	}, J = async (e, t) => {
		await G({
			op: "update_field",
			id: e.id,
			...t
		}) && y(void 0);
	}, Y = async (e) => window.confirm(`Delete “${e.name}” and its values from every record?`) ? G({
		op: "delete_field",
		id: e.id
	}) : !1, X = async (e) => {
		if (!await G({
			op: "add_view",
			view: {
				name: {
					table: "New table",
					kanban: "New board",
					calendar: "New calendar",
					form: "New form"
				}[e],
				type: e
			}
		})) return;
		let t = a.data()?.views.at(-1);
		t && f(t.id);
	}, Z = (e) => y({
		kind: "record",
		initial: e
	}), Q = () => {
		let e = L();
		if (!e) return;
		let t = (e) => `"${E(e).replaceAll("\"", "\"\"")}"`, n = [e.fields.map((e) => t(e.name)).join(","), ...e.records.map((n) => e.fields.map((e) => t(n.values[e.id])).join(","))], r = new Blob(["﻿" + n.join("\r\n")], { type: "text/csv;charset=utf-8" }), i = URL.createObjectURL(r), a = document.createElement("a");
		a.href = i, a.download = `${e.title || "base"}.csv`, a.click(), setTimeout(() => URL.revokeObjectURL(i), 1e3);
	};
	var $ = O();
	return u($, s(t, {
		get when() {
			return L();
		},
		get fallback() {
			return k();
		},
		children: (n) => [
			(() => {
				var e = A(), t = e.firstChild, r = t.firstChild, i = t.nextSibling, c = i.firstChild, d = c.nextSibling, f = i.nextSibling, p = f.firstChild;
				return p.firstChild, u(r, s(b, { name: "grid" })), c.addEventListener("blur", async (e) => {
					let t = e.currentTarget.value;
					t !== n().title && await G({
						op: "update_base",
						title: t
					}) && C(void 0);
				}), c._$$input = (e) => C(e.currentTarget.value), d.addEventListener("blur", async (e) => {
					let t = e.currentTarget.value;
					t !== n().description && await G({
						op: "update_base",
						description: t
					}) && T(void 0);
				}), d._$$input = (e) => T(e.currentTarget.value), u(p, () => a.saving() ? "Saving" : "Saved", null), u(f, s(S, {
					icon: "download",
					onClick: Q,
					children: "Export CSV"
				}), null), l(() => ({
					e: x() ?? n().title,
					t: w() ?? n().description,
					a: `bs-saved ${a.saving() ? "saving" : ""}`
				}), ({ e, t, a: n }, r) => {
					c.value = e ?? "", d.value = t ?? "", o(p, n, r?.a);
				}), e;
			})(),
			(() => {
				var r = ne(), i = r.firstChild, c = i.firstChild, g = c.firstChild.nextSibling, v = c.nextSibling, x = v.nextSibling.firstChild.nextSibling, C = x.nextSibling, w = C.nextSibling, T = w.nextSibling, E = i.nextSibling, O = E.firstChild, k = O.firstChild, A = k.firstChild, j = A.nextSibling.firstChild, ie = j.nextSibling, M = k.nextSibling, P = M.firstChild, I = P.firstChild, L = P.nextSibling, V = L.nextSibling, H = O.nextSibling, q = H.nextSibling, J = q.nextSibling, Y = J.nextSibling, Q = Y.nextSibling;
				return u(g, () => R().length), u(v, s(e, {
					get each() {
						return R();
					},
					children: (e) => (() => {
						var t = re(), n = t.firstChild, r = n.nextSibling, i = r.nextSibling;
						return t._$$click = () => f(e.id), u(n, (() => {
							var t = d(() => e.type === "table");
							return () => t() ? "▦" : d(() => e.type === "kanban")() ? "▤" : e.type === "calendar" ? "▣" : "＋";
						})()), u(r, () => e.name), u(i, (() => {
							var t = d(() => e.type === "form");
							return () => t() ? "↗" : W().length;
						})()), l(() => ({
							e: `bs-view ${z()?.id === e.id ? "active" : ""}`,
							t: `bs-view-icon ${e.type}`
						}), ({ e, t: r }, i) => {
							o(t, e, i?.e), o(n, r, i?.t);
						}), t;
					})()
				})), x._$$click = () => void X("table"), C._$$click = () => void X("kanban"), w._$$click = () => void X("calendar"), T._$$click = () => void X("form"), u(A, (() => {
					var e = d(() => B() === "table");
					return () => e() ? "▦" : d(() => B() === "kanban")() ? "▤" : B() === "calendar" ? "▣" : "＋";
				})()), u(j, () => z()?.name ?? "All records"), u(ie, (() => {
					var e = d(() => B() === "form");
					return () => e() ? "A focused form for adding records" : `${W().length} ${W().length === 1 ? "record" : "records"} in this view`;
				})()), u(P, s(b, { name: "search" }), I), I._$$input = (e) => m(e.currentTarget.value), u(M, s(t, {
					get when() {
						return p();
					},
					get children() {
						return s(S, {
							onClick: () => m(""),
							children: "Clear"
						});
					}
				}), L), u(M, s(t, {
					get when() {
						return B() !== "form";
					},
					get children() {
						return s(S, {
							icon: "plus",
							variant: "primary",
							onClick: () => Z(),
							children: "New record"
						});
					}
				}), V), u(E, s(t, {
					get when() {
						return F() || a.error();
					},
					get children() {
						var e = ee(), t = e.firstChild, n = t.nextSibling;
						return u(e, s(b, { name: "info" }), t), u(e, () => F() || a.error(), n), e;
					}
				}), H), u(E, s(t, {
					get when() {
						return B() === "table";
					},
					get children() {
						return s(Te, {
							get base() {
								return n();
							},
							get records() {
								return W();
							},
							get sort() {
								return h();
							},
							onSort: (e) => _((t) => t?.field === e ? {
								field: e,
								direction: t.direction === 1 ? -1 : 1
							} : {
								field: e,
								direction: 1
							}),
							onOpen: (e) => y({
								kind: "record",
								record: e
							}),
							onCreate: () => Z(),
							onAddField: () => y({ kind: "field" }),
							onEditField: (e) => y({
								kind: "field",
								field: e
							})
						});
					}
				}), q), u(E, s(t, {
					get when() {
						return B() === "kanban";
					},
					get children() {
						return s(Oe, {
							get base() {
								return n();
							},
							get view() {
								return z();
							},
							get records() {
								return W();
							},
							onOpen: (e) => y({
								kind: "record",
								record: e
							}),
							onCreate: (e) => Z(e),
							onMove: (e, t, n) => void G({
								op: "update_record",
								id: e.id,
								values: { [t.id]: n }
							}),
							onGroupChange: (e) => {
								let t = z();
								t && G({
									op: "update_view",
									id: t.id,
									group_by: e.id,
									date_field: t.date_field ?? null
								});
							},
							onAddField: () => y({ kind: "field" })
						});
					}
				}), J), u(E, s(t, {
					get when() {
						return B() === "calendar";
					},
					get children() {
						return s(ke, {
							get base() {
								return n();
							},
							get view() {
								return z();
							},
							get records() {
								return W();
							},
							get month() {
								return D();
							},
							onMonth: ae,
							onOpen: (e) => y({
								kind: "record",
								record: e
							}),
							onCreate: (e) => {
								let t = n().fields.find((e) => e.id === z()?.date_field) ?? n().fields.find((e) => e.type === "date");
								Z(e && t ? { [t.id]: e } : void 0);
							},
							onDateChange: (e) => {
								let t = z();
								t && G({
									op: "update_view",
									id: t.id,
									group_by: t.group_by ?? null,
									date_field: e.id
								});
							},
							onAddField: () => y({ kind: "field" })
						});
					}
				}), Y), u(E, s(t, {
					get when() {
						return B() === "form";
					},
					get children() {
						var e = te(), t = e.firstChild.nextSibling, r = t.firstChild.firstChild.nextSibling, i = r.nextSibling;
						return u(r, () => n().title), u(i, () => n().description || "Add a record to this collection. Your changes are saved to the workspace."), u(t, s(Ae, {
							get fields() {
								return U();
							},
							initial: {},
							onSubmit: (e) => K(void 0, e),
							get busy() {
								return N();
							},
							submitLabel: "Create record"
						}), null), e;
					}
				}), Q), l(() => ({
					e: `bs-view-icon large ${B()}`,
					t: p()
				}), ({ e, t }, n) => {
					o(A, e, n?.e), I.value = t ?? "";
				}), r;
			})(),
			s(t, {
				get when() {
					return v();
				},
				children: (e) => (() => {
					var e = ie(), r = e.firstChild, i = r.firstChild, a = i.firstChild, o = a.firstChild, c = o.nextSibling, l = a.nextSibling, f = i.nextSibling, p = f.nextSibling, m = p.nextSibling;
					return e._$$mousedown = (e) => {
						e.target === e.currentTarget && y(void 0);
					}, u(o, (() => {
						var e = d(() => !!V());
						return () => e() ? V().record ? "RECORD" : "NEW ENTRY" : H()?.field ? "FIELD SETTINGS" : "SCHEMA";
					})()), u(c, (() => {
						var e = d(() => !!V());
						return () => e() ? d(() => !!V().record)() ? xe(n(), V().record) : "Create a record" : d(() => !!H()?.field)() ? `Edit ${H().field.name}` : "Add a field";
					})()), l._$$click = () => y(void 0), u(r, s(t, {
						get when() {
							return F();
						},
						get children() {
							var e = j();
							return u(e, F), e;
						}
					}), f), u(r, s(t, {
						get when() {
							return V();
						},
						children: (e) => [s(Ae, {
							get fields() {
								return U();
							},
							get initial() {
								return e().record?.values ?? e().initial ?? {};
							},
							onSubmit: (t) => void K(e().record, t),
							get busy() {
								return N();
							},
							get submitLabel() {
								return e().record ? "Save changes" : "Create record";
							}
						}), s(t, {
							get when() {
								return e().record;
							},
							children: (e) => (() => {
								var t = M();
								return t._$$click = async () => {
									window.confirm("Delete this record?") && await G({
										op: "delete_record",
										id: e().id
									}) && y(void 0);
								}, t;
							})()
						})]
					}), p), u(r, s(t, {
						get when() {
							return H();
						},
						children: (e) => s(je, {
							get field() {
								return e().field;
							},
							get busy() {
								return N();
							},
							onAdd: q,
							onSave: (t) => {
								let n = e().field;
								n && J(n, t);
							},
							onDelete: async () => {
								let t = e().field;
								t && await Y(t) && y(void 0);
							}
						})
					}), m), e;
				})()
			})
		]
	})), $;
}
function Te(n) {
	let [i, c] = r(100), f = () => n.records.slice(0, i());
	var m = P(), h = m.firstChild, g = h.firstChild, _ = g.firstChild, v = _.firstChild.nextSibling, y = v.firstChild, b = g.nextSibling, x = b.firstChild, S = x.nextSibling, C = S.firstChild.nextSibling, w = C.firstChild, T = h.nextSibling, E = T.firstChild, D = E.firstChild.nextSibling, O = D.nextSibling.nextSibling;
	return O.nextSibling, u(_, s(e, {
		get each() {
			return n.base.fields;
		},
		children: (e) => (() => {
			var t = F(), r = t.firstChild, i = r.firstChild, a = i.nextSibling;
			return r._$$click = () => n.onSort(e.id), u(r, s(Ee, { field: e }), i), u(i, () => be(e)), u(r, (() => {
				var t = d(() => n.sort?.field === e.id);
				return () => t() && (() => {
					var e = I();
					return u(e, () => n.sort.direction === 1 ? "↑" : "↓"), e;
				})();
			})(), a), a._$$click = (t) => {
				t.stopPropagation(), n.onEditField(e);
			}, l(() => `bs-th ${n.sort?.field === e.id ? "sorted" : ""}`, (e, t) => {
				o(r, e, t);
			}), t;
		})()
	}), v), a(y, "click", n.onAddField, !0), u(b, s(e, {
		get each() {
			return f();
		},
		children: (t, r) => (() => {
			var i = L(), a = i.firstChild, o = a.nextSibling;
			return i._$$keydown = (e) => {
				(e.key === "Enter" || e.key === " ") && (e.preventDefault(), n.onOpen(t));
			}, i._$$click = () => n.onOpen(t), u(a, () => String(r() + 1).padStart(2, "0")), u(i, s(e, {
				get each() {
					return n.base.fields;
				},
				children: (e) => (() => {
					var n = R();
					return u(n, s(De, {
						field: e,
						get value() {
							return t.values[e.id];
						}
					})), n;
				})()
			}), o), i;
		})()
	}), x), u(b, s(t, {
		get when() {
			return !n.records.length;
		},
		get children() {
			var e = ae(), t = e.firstChild, r = t.firstChild.firstChild.nextSibling.nextSibling.nextSibling;
			return r._$$click = (e) => {
				e.stopPropagation(), n.onCreate();
			}, l(() => n.base.fields.length + 2, (e) => {
				p(t, "colspan", e);
			}), e;
		}
	}), S), w._$$click = () => n.onCreate(), u(E, () => f().length, D), u(E, () => n.records.length, O), u(T, s(t, {
		get when() {
			return f().length < n.records.length;
		},
		get children() {
			var e = N();
			return e._$$click = () => c((e) => e + 100), e;
		}
	}), null), l(() => n.base.fields.length + 1, (e) => {
		p(C, "colspan", e);
	}), m;
}
function Ee(e) {
	let t = {
		text: "Aa",
		long_text: "¶",
		number: "#",
		date: "▦",
		checkbox: "□",
		select: "●",
		person: "◉",
		url: "↗"
	};
	var n = I();
	return u(n, () => t[e.field.type]), l(() => `bs-field-glyph ${e.field.type}`, (e, t) => {
		o(n, e, t);
	}), n;
}
function De(e) {
	if (e.field.type === "checkbox") return (() => {
		var t = I();
		return u(t, () => e.value ? "✓" : ""), l(() => `bs-check-cell ${e.value ? "checked" : ""}`, (e, n) => {
			o(t, e, n);
		}), t;
	})();
	if (e.field.type === "select" && e.value) return (() => {
		var t = z();
		return u(t, () => E(e.value)), t;
	})();
	if (e.field.type === "date" && e.value) return (() => {
		var t = B();
		return u(t, () => (/* @__PURE__ */ new Date(`${e.value}T00:00:00`)).toLocaleDateString(void 0, {
			month: "short",
			day: "numeric",
			year: "numeric"
		})), t;
	})();
	if (e.field.type === "person" && e.value) return (() => {
		var t = V(), n = t.firstChild;
		return u(n, () => E(e.value).slice(0, 1).toUpperCase()), u(t, () => E(e.value), null), t;
	})();
	var t = I();
	return u(t, () => E(e.value) || "—"), l(() => `bs-cell-text ${e.value ? "" : "empty"}`, (e, n) => {
		o(t, e, n);
	}), t;
}
function Oe(n) {
	let i = () => n.base.fields.find((e) => e.id === n.view?.group_by) ?? n.base.fields.find((e) => e.type === "select"), c = () => i() ?? n.base.fields[0], f = () => c().type === "select" ? c().options : [...new Set(n.records.map((e) => E(e.values[c().id])).filter(Boolean))], h = () => [...f(), "No value"], [g, _] = r(""), [v, y] = r(/* @__PURE__ */ new Set());
	var b = U(), x = b.firstChild, S = x.firstChild, C = S.firstChild.nextSibling.nextSibling, w = S.nextSibling, T = w.firstChild.nextSibling, D = w.nextSibling, O = D.firstChild, k = x.nextSibling, A = k.firstChild, ee = A.nextSibling;
	return u(C, () => c().name), T.addEventListener("change", (e) => {
		let t = n.base.fields.find((t) => t.id === e.currentTarget.value);
		t && n.onGroupChange(t);
	}), u(T, s(e, {
		get each() {
			return n.base.fields.filter((e) => e.type === "select");
		},
		children: (e) => (() => {
			var t = W();
			return u(t, () => e.name), l(() => e.id, (e) => {
				t.value = e;
			}), t;
		})()
	})), u(D, () => h().length, O), k.addEventListener("dragover", (e) => e.preventDefault()), u(k, s(e, {
		get each() {
			return h();
		},
		children: (r) => {
			let i = r === "No value" ? "" : r, a = () => n.records.filter((e) => E(e.values[c().id]) === i);
			var m = K(), h = m.firstChild, b = h.firstChild, x = b.nextSibling, S = x.nextSibling, C = S.nextSibling, w = h.nextSibling, T = w.firstChild, D = T.nextSibling;
			return m.addEventListener("drop", (e) => {
				e.preventDefault();
				let t = n.records.find((t) => t.id === e.dataTransfer?.getData("text/plain"));
				t && n.onMove(t, c(), i || null), _("");
			}), m.addEventListener("dragleave", () => _("")), m.addEventListener("dragenter", () => _(i)), u(x, r), u(S, () => a().length), C._$$click = () => n.onCreate(i ? { [c().id]: i } : void 0), p(C, "aria-label", `Add record to ${r}`), u(w, s(e, {
				get each() {
					return d(() => !!v().has(r))() ? a() : a().slice(0, 100);
				},
				children: (t) => (() => {
					var r = q(), i = r.firstChild, a = i.firstChild, o = i.nextSibling, l = o.nextSibling, f = l.firstChild;
					return f.firstChild, r._$$click = () => n.onOpen(t), r.addEventListener("dragstart", (e) => {
						e.dataTransfer?.setData("text/plain", t.id), e.dataTransfer && (e.dataTransfer.effectAllowed = "move");
					}), u(a, () => t.id.slice(0, 6).toUpperCase()), u(o, () => xe(n.base, t)), u(r, s(e, {
						get each() {
							return n.base.fields.filter((e) => e.id !== c().id && t.values[e.id] != null).slice(0, 3);
						},
						children: (e) => (() => {
							var n = J(), r = n.firstChild;
							return u(n, s(Ee, { field: e }), r), u(r, () => E(t.values[e.id])), n;
						})()
					}), l), u(f, (() => {
						var e = d(() => !!t.updated);
						return () => e() ? new Date(t.updated).toLocaleDateString(void 0, {
							month: "short",
							day: "numeric"
						}) : "just now";
					})(), null), r;
				})()
			}), T), u(w, s(t, {
				get when() {
					return d(() => !v().has(r))() && a().length > 100;
				},
				get children() {
					var e = G(), t = e.firstChild.nextSibling;
					return t.nextSibling, e._$$click = () => y((e) => /* @__PURE__ */ new Set([...e, r])), u(e, () => a().length - 100, t), e;
				}
			}), D), D._$$click = () => n.onCreate(i ? { [c().id]: i } : void 0), l(() => ({
				e: `bs-board-column-head ${g() === i ? "dropping" : ""}`,
				t: `bs-column-dot color-${Math.max(0, f().indexOf(r)) % 6}`
			}), ({ e, t }, n) => {
				o(h, e, n?.e), o(b, t, n?.t);
			}), m;
		}
	}), A), u(k, s(t, {
		get when() {
			return !n.base.fields.some((e) => e.type === "select");
		},
		get children() {
			var e = H();
			return a(e, "click", n.onAddField, !0), e;
		}
	}), ee), l(() => c().id, (e) => {
		m(T, "value", e);
	}), b;
}
function ke(n) {
	let r = () => n.base.fields.find((e) => e.id === n.view?.date_field && e.type === "date") ?? n.base.fields.find((e) => e.type === "date"), i = () => new Date(n.month.getFullYear(), n.month.getMonth(), 1), a = () => {
		let e = new Date(i());
		return e.setDate(1 - (e.getDay() + 6) % 7), Array.from({ length: 42 }, (t, n) => {
			let r = new Date(e);
			return r.setDate(e.getDate() + n), r;
		});
	}, c = (e) => n.records.filter((t) => t.values[r()?.id ?? ""] === Ce(e)), d = (e) => n.onMonth(new Date(n.month.getFullYear(), n.month.getMonth() + e, 1));
	var f = X(), h = f.firstChild, g = h.firstChild.firstChild, _ = g.nextSibling, v = _.nextSibling, y = v.nextSibling;
	return g._$$click = () => d(-1), _._$$click = () => n.onMonth(new Date((/* @__PURE__ */ new Date()).getFullYear(), (/* @__PURE__ */ new Date()).getMonth(), 1)), v._$$click = () => d(1), u(y, () => Se(n.month)), u(h, s(t, {
		get when() {
			return r();
		},
		children: (t) => (() => {
			var r = Z(), i = r.firstChild.nextSibling;
			return i.addEventListener("change", (e) => {
				let t = n.base.fields.find((t) => t.id === e.currentTarget.value);
				t && n.onDateChange(t);
			}), u(i, s(e, {
				get each() {
					return n.base.fields.filter((e) => e.type === "date");
				},
				children: (e) => (() => {
					var t = W();
					return u(t, () => e.name), l(() => e.id, (e) => {
						t.value = e;
					}), t;
				})()
			})), l(() => t().id, (e) => {
				m(i, "value", e);
			}), r;
		})()
	}), null), u(f, s(t, {
		get when() {
			return r();
		},
		get fallback() {
			var e = Q();
			return e.firstChild.nextSibling.nextSibling, u(e, s(S, {
				icon: "plus",
				variant: "primary",
				get onClick() {
					return n.onAddField;
				},
				children: "Add a field"
			}), null), e;
		},
		get children() {
			var r = Y(), i = r.firstChild, d = i.nextSibling;
			return u(i, () => [
				"Mon",
				"Tue",
				"Wed",
				"Thu",
				"Fri",
				"Sat",
				"Sun"
			].map((e) => (() => {
				var t = I();
				return u(t, e), t;
			})())), u(d, s(e, {
				get each() {
					return a();
				},
				children: (r) => {
					let i = r.getMonth() === n.month.getMonth(), a = Ce(r) === D();
					var d = oe(), f = d.firstChild, m = f.firstChild, h = m.nextSibling, g = f.nextSibling, _ = g.firstChild, v = _.nextSibling;
					return u(m, () => r.getDate()), h._$$click = () => n.onCreate(Ce(r)), u(g, s(e, {
						get each() {
							return c(r).slice(0, 3);
						},
						children: (e) => (() => {
							var t = se();
							return t.firstChild, t._$$click = () => n.onOpen(e), u(t, () => xe(n.base, e), null), t;
						})()
					}), _), u(g, s(t, {
						get when() {
							return c(r).length > 3;
						},
						get children() {
							var e = $(), t = e.firstChild.nextSibling;
							return t.nextSibling, u(e, () => c(r).length - 3, t), e;
						}
					}), v), l(() => ({
						e: `bs-day ${i ? "" : "outside"} ${a ? "today" : ""}`,
						t: `Add record on ${r.toLocaleDateString()}`
					}), ({ e, t }, n) => {
						o(d, e, n?.e), t !== n?.t && p(h, "aria-label", t);
					}), d;
				}
			})), r;
		}
	}), null), f;
}
function Ae(t) {
	let [n, i] = r({ ...t.initial }), a = (e, t) => i((n) => ({
		...n,
		[e.id]: t
	})), c = (e) => {
		e.preventDefault();
		let r = {};
		for (let e of t.fields) {
			let t = n()[e.id];
			if (e.type === "checkbox") typeof t == "boolean" && (r[e.id] = t);
			else if (t === void 0 || t === "") r[e.id] = null;
			else if (e.type === "number") {
				let n = Number(t);
				if (!Number.isFinite(n)) continue;
				r[e.id] = n;
			} else r[e.id] = t;
		}
		Promise.resolve(t.onSubmit(r)).then((e) => {
			e !== !1 && i({ ...t.initial });
		});
	};
	var f = ce(), h = f.firstChild, g = h.nextSibling;
	return g.firstChild, f.addEventListener("submit", c), u(h, s(e, {
		get each() {
			return t.fields;
		},
		children: (t) => (() => {
			var r = le(), i = r.firstChild, c = i.firstChild, f = c.nextSibling;
			return u(i, () => t.name, c), u(i, (() => {
				var e = d(() => !!t.required);
				return () => e() ? ue() : t.required;
			})(), f), u(r, (() => {
				var r = d(() => t.type === "select");
				return () => r() ? (() => {
					var r = de();
					return r.firstChild, r.addEventListener("change", (e) => a(t, e.currentTarget.value)), u(r, s(e, {
						get each() {
							return t.options;
						},
						children: (e) => (() => {
							var t = W();
							return t.value = e, u(t, e), t;
						})()
					}), null), l(() => ({
						e: t.required,
						t: E(n()[t.id])
					}), ({ e, t }, n) => {
						e !== n?.e && p(r, "required", e), m(r, "value", t);
					}), r;
				})() : d(() => t.type === "checkbox")() ? (() => {
					var e = fe(), r = e.firstChild;
					return r.addEventListener("change", (e) => a(t, e.currentTarget.checked)), u(e, () => n()[t.id] ? "Yes" : "No", null), l(() => !!n()[t.id], (e) => {
						r.checked = e;
					}), e;
				})() : d(() => t.type === "long_text")() ? (() => {
					var e = pe();
					return e._$$input = (e) => a(t, e.currentTarget.value), l(() => ({
						e: t.required,
						t: E(n()[t.id])
					}), ({ e: t, t: n }, r) => {
						t !== r?.e && p(e, "required", t), e.value = n ?? "";
					}), e;
				})() : (() => {
					var e = me();
					return e._$$input = (e) => a(t, e.currentTarget.value), l(() => ({
						e: t.required,
						t: t.type === "number" ? "number" : t.type === "date" ? "date" : t.type === "url" ? "url" : "text",
						a: t.type === "number" ? "any" : void 0,
						o: E(n()[t.id]),
						i: t.type === "person" ? "Name or email" : "Enter a value"
					}), ({ e: t, t: n, a: r, o: i, i: a }, o) => {
						t !== o?.e && p(e, "required", t), n !== o?.t && p(e, "type", n), r !== o?.a && p(e, "step", r), m(e, "value", i), a !== o?.i && p(e, "placeholder", a);
					}), e;
				})();
			})(), null), l(() => `bs-field-control ${t.type === "long_text" ? "wide" : ""}`, (e, t) => {
				o(r, e, t);
			}), r;
		})()
	})), u(g, s(S, {
		type: "submit",
		variant: "primary",
		get disabled() {
			return t.busy;
		},
		get children() {
			return d(() => !!t.busy)() ? "Saving…" : t.submitLabel;
		}
	}), null), f;
}
function je(n) {
	let [i, o] = r(n.field?.name ?? ""), [c, f] = r(n.field?.type ?? "text"), [p, h] = r(n.field?.required ?? !1), [g, _] = r(n.field?.options.join("\n") ?? "Option 1\nOption 2"), v = () => g().split(/[\n,]/).map((e) => e.trim()).filter(Boolean), y = (e) => {
		e.preventDefault(), n.field ? n.onSave({
			name: i().trim(),
			required: p(),
			options: v()
		}) : n.onAdd({
			name: i().trim(),
			type: c(),
			required: p(),
			options: v()
		});
	};
	var b = ve(), x = b.firstChild, C = x.firstChild.nextSibling, w = x.nextSibling, E = w.nextSibling, D = E.firstChild, O = E.nextSibling, k = O.firstChild, A = k.nextSibling;
	return b.addEventListener("submit", y), C._$$input = (e) => o(e.currentTarget.value), u(b, s(t, {
		get when() {
			return !n.field;
		},
		get children() {
			var t = he(), n = t.firstChild.nextSibling;
			return n.addEventListener("change", (e) => f(e.currentTarget.value)), u(n, s(e, {
				each: T,
				children: (e) => (() => {
					var t = ye(), n = t.firstChild, r = n.nextSibling;
					return u(t, () => e.name, n), u(t, () => e.detail, r), l(() => e.id, (e) => {
						t.value = e;
					}), t;
				})()
			})), l(() => c(), (e) => {
				m(n, "value", e);
			}), t;
		}
	}), w), u(b, s(t, {
		get when() {
			return c() === "select";
		},
		get children() {
			var e = ge(), t = e.firstChild.nextSibling;
			return t._$$input = (e) => _(e.currentTarget.value), l(() => g(), (e) => {
				t.value = e ?? "";
			}), e;
		}
	}), E), D.addEventListener("change", (e) => h(e.currentTarget.checked)), u(O, s(t, {
		get when() {
			return n.field;
		},
		get children() {
			var e = _e();
			return a(e, "click", n.onDelete, !0), e;
		}
	}), k), u(O, s(S, {
		type: "submit",
		variant: "primary",
		get disabled() {
			return n.busy;
		},
		get children() {
			return d(() => !!n.busy)() ? "Saving…" : n.field ? "Save field" : "Add field";
		}
	}), A), l(() => ({
		e: i(),
		t: p()
	}), ({ e, t }, n) => {
		C.value = e ?? "", D.checked = t;
	}), b;
}
// src/index.tsx
c([
	"input",
	"click",
	"mousedown",
	"keydown"
]), _("stilla-bases-css", ".bs-app{--bs-ink:var(--fg,#24262b);--bs-muted:var(--fg-muted,#717781);--bs-faint:var(--fg-faint,#a2a7af);--bs-line:var(--border,#e5e7eb);--bs-panel:var(--bg,#fff);--bs-wash:var(--bg-sidebar,#f7f8fa);--bs-accent:var(--accent,#7458d8);height:100%;min-height:0;color:var(--bs-ink);background:var(--bs-panel);font:14px/1.45 var(--font,Inter, ui-sans-serif, system-ui, sans-serif);flex-direction:column;display:flex}.bs-app *{box-sizing:border-box}.bs-header{border-bottom:1px solid var(--bs-line);background:var(--bs-panel);align-items:center;gap:18px;min-height:78px;padding:13px 24px;display:flex}.bs-brand{color:var(--bs-muted);letter-spacing:.13em;flex:none;align-items:center;gap:8px;font-size:10px;font-weight:800;display:flex}.bs-brand-icon{color:#fff;background:linear-gradient(145deg,#8b72eb,#6244c8);border-radius:10px;place-items:center;width:34px;height:34px;display:grid;box-shadow:0 4px 12px #5b42bb3d}.bs-header-main{flex-direction:column;flex:1;align-items:flex-start;gap:0;min-width:150px;display:flex}.bs-title{width:min(100%,520px);color:var(--bs-ink);letter-spacing:-.025em;background:0 0;border:0;outline:0;padding:0 2px;font-family:inherit;font-size:19px;font-weight:650;line-height:1.3}.bs-title:focus{box-shadow:0 1px var(--bs-accent)}.bs-description{width:min(100%,600px);color:var(--bs-muted);background:0 0;border:0;outline:0;padding:2px;font-family:inherit;font-size:12px;line-height:1.4}.bs-description:focus{box-shadow:0 1px var(--bs-line)}.bs-header-actions{align-items:center;gap:14px;display:flex}.bs-saved{white-space:nowrap;color:var(--bs-muted);align-items:center;gap:7px;font-size:11px;display:inline-flex}.bs-save-dot{background:#4d9b76;border-radius:50%;width:7px;height:7px;box-shadow:0 0 0 3px #4d9b761f}.bs-saved.saving .bs-save-dot{background:#cf8f31;box-shadow:0 0 0 3px #cf8f311f}.bs-workspace{flex:1;min-height:0;display:flex}.bs-sidebar{border-right:1px solid var(--bs-line);background:var(--bs-wash);flex-direction:column;flex:none;gap:12px;width:224px;padding:21px 12px 13px;display:flex}.bs-sidebar-label{color:var(--bs-faint);letter-spacing:.11em;justify-content:space-between;align-items:center;padding:0 10px;font-size:9px;font-weight:800;display:flex}.bs-sidebar-label span{font:600 10px var(--font,system-ui);letter-spacing:0}.bs-view-list{flex-direction:column;gap:3px;display:flex}.bs-view{min-height:36px;color:var(--bs-muted);text-align:left;cursor:pointer;font:500 12px var(--font,system-ui);background:0 0;border:0;border-radius:7px;align-items:center;gap:9px;padding:5px 10px;transition:background .14s,color .14s;display:flex}.bs-view:hover{color:var(--bs-ink);background:color-mix(in srgb, var(--bs-accent) 6%, transparent)}.bs-view.active{color:var(--bs-accent);background:color-mix(in srgb, var(--bs-accent) 11%, transparent);font-weight:700}.bs-view>span:nth-child(2){text-overflow:ellipsis;white-space:nowrap;flex:1;overflow:hidden}.bs-view-icon{color:#6f62a5;background:#7762be14;border-radius:6px;flex:none;place-items:center;width:22px;height:22px;font-size:14px;display:inline-grid}.bs-view-icon.kanban{color:#468b80;background:#468b801a}.bs-view-icon.calendar{color:#be7652;background:#be76521a}.bs-view-icon.form{color:#6282a8;background:#6282a81a}.bs-view-icon.large{border-radius:11px;width:40px;height:40px;font-size:21px}.bs-view-count{color:var(--bs-faint);font:10px var(--mono,ui-monospace)}.bs-add-view{flex-direction:column;gap:3px;margin-top:7px;display:flex}.bs-add-view .bs-sidebar-label{margin:0 0 4px}.bs-add-view button{color:var(--bs-muted);text-align:left;cursor:pointer;font:11px var(--font,system-ui);background:0 0;border:0;border-radius:6px;align-items:center;gap:10px;padding:5px 10px;display:flex}.bs-add-view button span{text-align:center;width:19px;color:var(--bs-faint);font-size:14px}.bs-add-view button:hover{color:var(--bs-ink);background:var(--bs-panel)}.bs-sidebar-foot{border-top:1px solid var(--bs-line);color:var(--bs-faint);align-items:center;gap:8px;margin-top:auto;padding:12px 9px 0;font-size:10px;line-height:1.35;display:flex}.bs-live-mark{background:#5caa80;border-radius:50%;width:7px;height:7px;box-shadow:0 0 0 3px #5caa801f}.bs-content{flex-direction:column;flex:1;min-width:0;min-height:0;display:flex;overflow:hidden}.bs-view-head{justify-content:space-between;align-items:center;gap:18px;padding:22px 28px 16px;display:flex}.bs-view-heading{align-items:center;gap:12px;min-width:0;display:flex}.bs-view-heading>div{min-width:0}.bs-view-heading h1{color:var(--bs-ink);letter-spacing:-.025em;text-overflow:ellipsis;white-space:nowrap;margin:0;font-size:18px;font-weight:700;overflow:hidden}.bs-view-heading p{color:var(--bs-muted);margin:3px 0 0;font-size:11px}.bs-view-toolbar{flex-wrap:wrap;justify-content:flex-end;align-items:center;gap:8px;display:flex}.bs-search{border:1px solid var(--bs-line);min-width:180px;height:34px;color:var(--bs-faint);background:var(--bs-panel);border-radius:7px;align-items:center;gap:8px;padding:0 9px;display:flex}.bs-search:focus-within{border-color:color-mix(in srgb, var(--bs-accent) 65%, var(--bs-line));box-shadow:0 0 0 3px color-mix(in srgb, var(--bs-accent) 11%, transparent)}.bs-search svg{flex:none;width:14px;height:14px}.bs-search input{width:120px;min-width:70px;color:var(--bs-ink);font:11px var(--font,system-ui);background:0 0;border:0;outline:0;flex:1}.bs-search kbd{border:1px solid var(--bs-line);color:var(--bs-faint);background:var(--bs-wash);font:9px var(--mono,ui-monospace);border-radius:4px;padding:1px 4px}.bs-app button:not(.bs-view):not(.bs-add-view button):not(.bs-th):not(.bs-board-column-head button):not(.bs-board-add):not(.bs-record-card):not(.bs-day-event):not(.bs-add-column button):not(.bs-table-add button):not(.bs-close):not(.bs-delete-record):not(.bs-danger-text):not(.bs-day-head button):not(.bs-calendar-nav button){cursor:pointer}.bs-app button:focus-visible,.bs-app input:focus-visible,.bs-app select:focus-visible,.bs-app textarea:focus-visible{outline:2px solid color-mix(in srgb, var(--bs-accent) 75%, transparent);outline-offset:2px}.bs-error{border:1px solid color-mix(in srgb, #c74743 26%, var(--bs-line));color:#a03d37;background:color-mix(in srgb, #c74743 7%, var(--bs-panel));border-radius:8px;align-items:center;gap:8px;margin:0 28px 10px;padding:9px 12px;font-size:12px;display:flex}.bs-error svg{flex:none;width:14px;height:14px}.bs-table-wrap{flex:1;padding:4px 28px 34px;overflow:auto}.bs-table{border-collapse:separate;border-spacing:0;width:100%;min-width:620px;font-size:12px}.bs-table th{z-index:2;border-bottom:1px solid var(--bs-line);height:38px;color:var(--bs-muted);background:var(--bs-panel);text-align:left;white-space:nowrap;padding:0;position:sticky;top:0}.bs-table th:first-child,.bs-table td:first-child{z-index:1;background:var(--bs-panel);position:sticky;left:0}.bs-table th:first-child{z-index:3}.bs-table td{border-bottom:1px solid color-mix(in srgb, var(--bs-line) 75%, transparent);height:40px;color:var(--bs-ink);padding:4px 10px}.bs-table tbody tr:not(.bs-table-add):hover td{background:color-mix(in srgb, var(--bs-accent) 4%, var(--bs-panel))}.bs-table tbody tr{cursor:pointer}.bs-table tbody tr:focus-visible td{background:color-mix(in srgb, var(--bs-accent) 7%, var(--bs-panel))}.bs-row-number{width:43px;min-width:43px;font:10px var(--mono,ui-monospace);color:var(--bs-faint)!important;text-align:right!important;padding:0 9px!important}.bs-th{width:100%;height:37px;color:inherit;text-align:left;cursor:pointer;font:600 11px var(--font,system-ui);background:0 0;border:0;align-items:center;gap:7px;padding:0 10px;display:flex}.bs-th:hover,.bs-th.sorted{color:var(--bs-accent)}.bs-th>span:nth-child(2){text-overflow:ellipsis;overflow:hidden}.bs-col-settings{color:var(--bs-faint);opacity:0;margin-left:auto}.bs-th:hover .bs-col-settings{opacity:1}.bs-field-glyph{color:#777e8b;background:var(--bs-wash);width:17px;height:17px;font:700 9px var(--font,system-ui);border-radius:4px;flex:none;place-items:center;display:inline-grid}.bs-field-glyph.date{color:#b76c4b}.bs-field-glyph.select{color:#6a58bd}.bs-field-glyph.person{color:#497ca1}.bs-field-glyph.url{color:#59826a}.bs-add-column{width:38px}.bs-add-column button{border:1px dashed var(--bs-line);width:27px;height:27px;color:var(--bs-muted);cursor:pointer;background:0 0;border-radius:6px;font-size:18px}.bs-add-column button:hover{border-color:var(--bs-accent);color:var(--bs-accent)}.bs-cell-text{text-overflow:ellipsis;white-space:nowrap;max-width:260px;display:block;overflow:hidden}.bs-cell-text.empty{color:var(--bs-faint)}.bs-select-pill{color:#6654a9;text-overflow:ellipsis;white-space:nowrap;background:#705cb914;border:1px solid #705cb91f;border-radius:999px;max-width:180px;padding:3px 8px;font-size:10px;display:inline-flex;overflow:hidden}.bs-date-cell{color:var(--bs-muted);font-variant-numeric:tabular-nums;font-size:11px}.bs-check-cell{border:1px solid var(--bs-line);color:#fff;border-radius:4px;place-items:center;width:16px;height:16px;font-size:11px;display:inline-grid}.bs-check-cell.checked{background:#4b9a70;border-color:#4b9a70}.bs-person-cell{align-items:center;gap:6px;font-size:11px;display:inline-flex}.bs-person-cell i{color:#425b83;background:#e7edf7;border-radius:50%;place-items:center;width:20px;height:20px;font-size:9px;font-style:normal;font-weight:700;display:inline-grid}.bs-empty{min-height:220px;color:var(--bs-muted);text-align:center;flex-direction:column;justify-content:center;align-items:center;gap:8px;display:flex}.bs-empty>span{border:1px solid var(--bs-line);width:42px;height:42px;color:var(--bs-accent);background:color-mix(in srgb, var(--bs-accent) 7%, var(--bs-panel));border-radius:13px;place-items:center;font-size:20px;display:grid}.bs-empty strong{color:var(--bs-ink);font-size:14px}.bs-empty p{margin:-4px 0 5px;font-size:11px}.bs-button{border:1px solid var(--bs-line);min-height:32px;color:var(--bs-ink);background:var(--bs-panel);font:600 11px var(--font,system-ui);border-radius:7px;padding:0 11px}.bs-button.primary{border-color:var(--bs-accent);color:#fff;background:var(--bs-accent)}.bs-table-add td{background:var(--bs-panel)}.bs-table-add button{color:var(--bs-muted);text-align:left;font:11px var(--font,system-ui);cursor:pointer;background:0 0;border:0}.bs-table-add button:hover{color:var(--bs-accent)}.bs-table-footer{min-height:38px;color:var(--bs-faint);justify-content:space-between;align-items:center;gap:12px;padding:6px 4px;font-size:10px;display:flex}.bs-table-footer button,.bs-show-more{border:1px solid var(--bs-line);color:var(--bs-muted);background:var(--bs-panel);font:10px var(--font,system-ui);cursor:pointer;border-radius:6px;padding:5px 8px}.bs-table-footer button:hover,.bs-show-more:hover{border-color:var(--bs-accent);color:var(--bs-accent)}.bs-board-wrap{flex:1;min-height:0;padding:0 28px 32px;overflow:auto}.bs-board-meta{min-height:35px;color:var(--bs-faint);align-items:center;gap:16px;font-size:10px;display:flex}.bs-board-meta>span:last-child{font:10px var(--mono,ui-monospace);margin-left:auto}.bs-board-legend{align-items:center;gap:6px;display:inline-flex}.bs-board-legend i{background:#8e78df;border-radius:50%;width:6px;height:6px}.bs-board-legend b{color:var(--bs-muted);font-weight:600}.bs-group-picker,.bs-calendar-field{color:var(--bs-muted);align-items:center;gap:7px;font-size:10px;display:inline-flex}.bs-group-picker select,.bs-calendar-field select{border:1px solid var(--bs-line);max-width:160px;color:var(--bs-ink);background:var(--bs-panel);font:10px var(--font,system-ui);border-radius:6px;padding:4px 24px 4px 8px}.bs-board{align-items:flex-start;gap:13px;min-height:260px;padding:5px 0;display:flex;overflow:auto}.bs-board-column{border:1px solid var(--bs-line);background:color-mix(in srgb, var(--bs-wash) 70%, var(--bs-panel));border-radius:10px;flex:0 0 250px;min-height:220px}.bs-board-column-head{border-bottom:1px solid var(--bs-line);background:var(--bs-panel);border-radius:10px 10px 0 0;align-items:center;gap:8px;min-height:46px;padding:0 10px;display:flex}.bs-board-column-head.dropping{box-shadow:inset 0 0 0 2px var(--bs-accent)}.bs-board-column-head strong{color:var(--bs-ink);text-overflow:ellipsis;white-space:nowrap;flex:1;font-size:11px;overflow:hidden}.bs-board-column-head>span:nth-last-child(2){min-width:20px;color:var(--bs-muted);background:var(--bs-wash);text-align:center;font:10px var(--mono,ui-monospace);border-radius:10px;padding:2px 6px}.bs-board-column-head button{width:24px;height:24px;color:var(--bs-muted);cursor:pointer;background:0 0;border:0;border-radius:5px;font-size:17px}.bs-board-column-head button:hover{color:var(--bs-accent);background:var(--bs-wash)}.bs-column-dot{background:#8873dc;border-radius:50%;width:8px;height:8px}.bs-column-dot.color-1{background:#52a28e}.bs-column-dot.color-2{background:#d0954d}.bs-column-dot.color-3{background:#ca7281}.bs-column-dot.color-4{background:#5d94c0}.bs-column-dot.color-5{background:#8e7b99}.bs-board-cards{flex-direction:column;gap:8px;min-height:170px;padding:9px;display:flex}.bs-record-card{border:1px solid var(--bs-line);background:var(--bs-panel);cursor:pointer;border-radius:8px;padding:11px 12px 9px;transition:box-shadow .16s,transform .16s,border-color .16s;box-shadow:0 1px 2px #191c2609}.bs-record-card:hover{border-color:color-mix(in srgb, var(--bs-accent) 35%, var(--bs-line));transform:translateY(-1px);box-shadow:0 5px 13px #191c2614}.bs-record-card[draggable=true]:active{opacity:.7;cursor:grabbing}.bs-record-card-top,.bs-card-footer{justify-content:space-between;align-items:center;display:flex}.bs-record-id{color:var(--bs-faint);font:9px var(--mono,ui-monospace);letter-spacing:.04em}.bs-card-menu{color:var(--bs-faint);letter-spacing:2px}.bs-record-card h3{color:var(--bs-ink);margin:6px 0 9px;font-size:12px;font-weight:650;line-height:1.35}.bs-card-property{color:var(--bs-muted);align-items:center;gap:7px;padding:3px 0;font-size:10px;display:flex}.bs-card-property .bs-field-glyph{width:15px;height:15px;font-size:8px}.bs-card-property span:last-child{text-overflow:ellipsis;white-space:nowrap;overflow:hidden}.bs-card-footer{border-top:1px solid color-mix(in srgb, var(--bs-line) 70%, transparent);color:var(--bs-faint);margin-top:8px;padding-top:7px;font-size:9px}.bs-card-arrow{color:var(--bs-faint)}.bs-board-add{color:var(--bs-faint);text-align:left;font:10px var(--font,system-ui);cursor:pointer;background:0 0;border:0;border-radius:5px;padding:5px}.bs-board-add:hover{color:var(--bs-accent);background:var(--bs-panel)}.bs-show-more{border-style:dashed;width:100%}.bs-board-new-column{border:1px dashed var(--bs-line);min-width:180px;min-height:40px;color:var(--bs-muted);font:11px var(--font,system-ui);cursor:pointer;background:0 0;border-radius:8px;align-self:flex-start}.bs-board-new-column:hover{border-color:var(--bs-accent);color:var(--bs-accent)}.bs-calendar-wrap{flex:1;min-height:0;padding:0 28px 32px;overflow:auto}.bs-calendar-toolbar{justify-content:space-between;align-items:center;gap:14px;min-height:43px;display:flex}.bs-calendar-nav{align-items:center;gap:5px;display:flex}.bs-calendar-nav button{border:1px solid var(--bs-line);min-width:28px;height:28px;color:var(--bs-muted);background:var(--bs-panel);cursor:pointer;border-radius:6px}.bs-calendar-nav button:hover{color:var(--bs-accent);border-color:var(--bs-accent)}.bs-calendar-nav .bs-today{padding:0 9px;font-size:10px}.bs-calendar-nav h2{color:var(--bs-ink);margin:0 0 0 8px;font-size:15px;font-weight:650}.bs-calendar-grid{border:1px solid var(--bs-line);border-radius:9px;min-width:620px;margin-top:9px;overflow:hidden}.bs-calendar-weekdays{background:var(--bs-wash);grid-template-columns:repeat(7,1fr);display:grid}.bs-calendar-weekdays span{border-right:1px solid var(--bs-line);color:var(--bs-muted);letter-spacing:.05em;text-transform:uppercase;padding:9px 11px;font-size:9px;font-weight:700}.bs-calendar-days{grid-template-columns:repeat(7,minmax(80px,1fr));display:grid}.bs-day{border-top:1px solid var(--bs-line);border-right:1px solid var(--bs-line);background:var(--bs-panel);min-height:105px;padding:5px 6px}.bs-day:nth-child(7n){border-right:0}.bs-day.outside{background:color-mix(in srgb, var(--bs-wash) 60%, var(--bs-panel))}.bs-day.outside .bs-day-number{color:var(--bs-faint)}.bs-day.today .bs-day-number{color:#fff;background:var(--bs-accent)}.bs-day-head{justify-content:space-between;align-items:center;height:22px;display:flex}.bs-day-number{min-width:20px;height:20px;color:var(--bs-muted);font-variant-numeric:tabular-nums;border-radius:50%;place-items:center;font-size:10px;display:inline-grid}.bs-day-head button{width:20px;height:20px;color:var(--bs-faint);opacity:0;cursor:pointer;background:0 0;border:0;border-radius:5px;font-size:14px}.bs-day:hover .bs-day-head button{opacity:1}.bs-day-head button:hover{color:var(--bs-accent);background:var(--bs-wash)}.bs-day-events{flex-direction:column;gap:3px;margin-top:3px;display:flex}.bs-day-event{color:#5f528e;background:color-mix(in srgb, var(--bs-accent) 9%, var(--bs-panel));text-align:left;text-overflow:ellipsis;white-space:nowrap;width:100%;font:9px var(--font,system-ui);cursor:pointer;border:0;border-radius:4px;align-items:center;gap:5px;padding:4px 5px;display:flex;overflow:hidden}.bs-day-event:hover{background:color-mix(in srgb, var(--bs-accent) 15%, var(--bs-panel))}.bs-day-event>span{background:var(--bs-accent);border-radius:50%;flex:none;width:5px;height:5px}.bs-more-events{color:var(--bs-muted);padding:1px 5px;font-size:9px}.bs-calendar-empty{text-align:center;flex-direction:column;justify-content:center;align-items:center;min-height:330px;display:flex}.bs-calendar-empty>span{color:#bf947b;font-size:28px}.bs-calendar-empty h3{margin:10px 0 2px;font-size:14px}.bs-calendar-empty p{color:var(--bs-muted);margin:0 0 14px;font-size:11px}.bs-form-page{flex:1;min-height:0;padding:4px 28px 32px;overflow:auto}.bs-form-cover{color:#ffffffbf;letter-spacing:.14em;background:radial-gradient(at 80% 10%,#ffffff40,#0000 36%),linear-gradient(120deg,#6954bc,#927fce 58%,#d3ccec);border-radius:11px;align-items:flex-end;min-height:116px;padding:16px 20px;font-size:9px;font-weight:800;display:flex;position:relative;overflow:hidden}.bs-form-cover:after{content:\"\";border:1px solid #ffffff38;border-radius:45%;width:240px;height:240px;position:absolute;top:-80px;right:52px;transform:rotate(34deg)}.bs-form-mark{color:#ffffff73;font-size:42px;font-weight:200;position:absolute;top:18px;right:25px}.bs-form-page-body{grid-template-columns:minmax(180px,.75fr) minmax(320px,1.25fr);gap:30px;max-width:900px;margin:25px auto 0;display:grid}.bs-eyebrow{color:var(--bs-faint);letter-spacing:.12em;margin:0 0 6px;font-size:9px;font-weight:800}.bs-form-page-body h2{letter-spacing:-.035em;margin:0;font-size:23px}.bs-form-description{color:var(--bs-muted);font-size:11px;line-height:1.6}.bs-record-form,.bs-field-form{flex-direction:column;gap:17px;display:flex}.bs-form-fields{grid-template-columns:repeat(2,minmax(0,1fr));gap:15px 13px;display:grid}.bs-field-control{min-width:0;color:var(--bs-muted);flex-direction:column;gap:6px;font-size:10px;font-weight:650;display:flex}.bs-field-control.wide{grid-column:1/-1}.bs-field-control>span>b{color:#bc514e;margin-left:4px}.bs-field-control>span small{color:var(--bs-faint);margin-left:5px;font-weight:400}.bs-field-control input,.bs-field-control select,.bs-field-control textarea{border:1px solid var(--bs-line);width:100%;min-height:35px;color:var(--bs-ink);background:var(--bs-panel);font:11px var(--font,system-ui);border-radius:7px;padding:8px 10px}.bs-field-control input:hover,.bs-field-control select:hover,.bs-field-control textarea:hover{border-color:color-mix(in srgb, var(--bs-faint) 50%, var(--bs-line))}.bs-field-control input:focus,.bs-field-control select:focus,.bs-field-control textarea:focus{border-color:var(--bs-accent);box-shadow:0 0 0 3px color-mix(in srgb, var(--bs-accent) 10%, transparent);outline:0}.bs-field-control textarea{resize:vertical;line-height:1.5}.bs-checkbox-control{border:1px solid var(--bs-line);min-height:35px;color:var(--bs-muted);background:var(--bs-panel);border-radius:7px;align-items:center;gap:8px;padding:0 10px;display:flex}.bs-checkbox-control input{width:15px;height:15px;min-height:auto;accent-color:var(--bs-accent)}.bs-form-actions{border-top:1px solid var(--bs-line);align-items:center;gap:10px;padding-top:12px;display:flex}.bs-form-actions>span:first-child{color:var(--bs-faint);flex:1;font-size:9px}.bs-form-actions button,.bs-header-actions button{border:1px solid var(--bs-line);min-height:33px;color:var(--bs-ink);background:var(--bs-panel);font:600 10px var(--font,system-ui);border-radius:7px;padding:0 11px}.bs-form-actions button:hover,.bs-header-actions button:hover{background:var(--bs-wash)}.bs-form-actions button[data-variant=primary],.bs-form-actions button.ui-button-primary{border-color:var(--bs-accent);color:#fff;background:var(--bs-accent)}.bs-field-form{padding-top:2px}.bs-field-form .bs-form-actions{margin-top:3px}.bs-required-toggle{border:1px solid var(--bs-line);background:var(--bs-wash);cursor:pointer;border-radius:8px;align-items:center;gap:10px;padding:11px 12px;display:flex}.bs-required-toggle input{width:15px;height:15px;accent-color:var(--bs-accent)}.bs-required-toggle span{flex-direction:column;gap:2px;display:flex}.bs-required-toggle strong{color:var(--bs-ink);font-size:10px}.bs-required-toggle small{color:var(--bs-muted);font-size:9px}.bs-danger-text{cursor:pointer;margin-right:auto;color:#b54643!important;background:0 0!important;border:0!important}.bs-grow{flex:1}.bs-overlay{z-index:1000;-webkit-backdrop-filter:blur(3px);backdrop-filter:blur(3px);background:#1b1e2552;place-items:center;padding:20px;animation:.15s ease-out bs-fade;display:grid;position:fixed;inset:0}.bs-dialog{border:1px solid color-mix(in srgb, var(--bs-line) 70%, transparent);background:var(--bs-panel);border-radius:13px;width:min(560px,100%);max-height:min(760px,92vh);padding:23px 25px 20px;animation:.18s ease-out bs-rise;overflow:auto;box-shadow:0 24px 80px #0f121e38}.bs-dialog-head{justify-content:space-between;align-items:flex-start;gap:12px;margin-bottom:21px;display:flex}.bs-dialog-head h2{color:var(--bs-ink);letter-spacing:-.03em;margin:0;font-size:19px}.bs-dialog-error{border:1px solid color-mix(in srgb, #c74743 26%, var(--bs-line));color:#a03d37;background:color-mix(in srgb, #c74743 7%, var(--bs-panel));border-radius:7px;margin:-8px 0 16px;padding:8px 10px;font-size:11px}.bs-close{border:1px solid var(--bs-line);width:29px;height:29px;color:var(--bs-muted);background:var(--bs-panel);cursor:pointer;border-radius:7px;flex:none;place-items:center;font-size:18px;display:grid}.bs-close:hover{color:var(--bs-ink);background:var(--bs-wash)}.bs-delete-record{color:#b54643;cursor:pointer;font:10px var(--font,system-ui);background:0 0;border:0;margin-top:12px;padding:5px 0}.bs-loading{color:var(--bs-muted);flex:1;justify-content:center;align-items:center;gap:10px;font-size:12px;display:flex}.bs-loader{border:2px solid var(--bs-line);border-top-color:var(--bs-accent);border-radius:50%;width:17px;height:17px;animation:.75s linear infinite bs-spin}@keyframes bs-spin{to{transform:rotate(360deg)}}@keyframes bs-fade{0%{opacity:0}to{opacity:1}}@keyframes bs-rise{0%{opacity:.7;transform:translateY(6px)scale(.99)}to{opacity:1;transform:none}}@media (max-width:880px){.bs-sidebar{width:190px}.bs-header{padding-inline:16px}.bs-view-head{flex-direction:column;align-items:flex-start;padding-inline:18px}.bs-view-toolbar{justify-content:flex-start;width:100%}.bs-table-wrap,.bs-board-wrap,.bs-calendar-wrap,.bs-form-page{padding-inline:18px}.bs-form-page-body{grid-template-columns:1fr;gap:20px}}@media (max-width:620px){.bs-header{gap:10px;min-height:68px;padding:10px 12px}.bs-brand{gap:5px;font-size:8px}.bs-brand-icon{border-radius:8px;width:29px;height:29px}.bs-header-actions{gap:8px}.bs-saved{font-size:0}.bs-saved .bs-save-dot{width:8px;height:8px}.bs-header-actions button{min-height:30px;padding-inline:8px;font-size:9px}.bs-sidebar{gap:8px;width:58px;padding:12px 6px;overflow:auto}.bs-sidebar-label{justify-content:center;padding:0;font-size:0}.bs-sidebar-label span{display:none}.bs-view{justify-content:center;padding:6px}.bs-view>span:nth-child(2),.bs-view-count,.bs-add-view button:not(:first-of-type),.bs-add-view .bs-sidebar-label,.bs-sidebar-foot{display:none}.bs-add-view{align-items:center}.bs-add-view button{padding:6px;font-size:0}.bs-add-view button span{font-size:16px}.bs-view-head{gap:12px;padding:15px 12px 12px}.bs-view-heading h1{font-size:16px}.bs-view-icon.large{width:34px;height:34px}.bs-view-toolbar{gap:6px}.bs-search{flex:1;min-width:120px}.bs-search kbd{display:none}.bs-table-wrap,.bs-board-wrap,.bs-calendar-wrap,.bs-form-page{padding-inline:12px}.bs-form-fields{grid-template-columns:1fr}.bs-field-control.wide{grid-column:auto}.bs-dialog{padding:18px 16px 16px}}");
var Me = {
	id: "bases",
	apps: { "bases.base": we }
};
export { Me as default };
